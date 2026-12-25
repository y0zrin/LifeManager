//! オフラインのあいだも Issue・設定・日誌を見たり変えたりできるようにする。
//! GitHub から読めた内容は手元に写しておき、つながらないときはそれを見せる。
//! 変更は、つながらないとき（または前の変更がまだ送信待ちのとき）は送信待ちに並べ、つながったら順に送る
pub mod config;
pub mod merge;
pub mod store;
pub mod sync;

use crate::github::client::{is_network_error, GitHubClient};
use crate::github::recent;
use crate::github::templates::{self, IssueTemplate};
use crate::journal::generator;
use serde::Serialize;
use serde_json::Value;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use store::{Changes, Conflict, Notice, Op, PendingItem};
use crate::host::Host;

/// 送信待ちに並べたときに、画面に出す言葉に添える
pub const PENDING_NOTE: &str = "（未送信。つながったら GitHub に送ります）";

/// 最後の通信ができなかったか（画面の「オフライン」の表示と、すぐに送りはじめるかの判断に使う）
static OFFLINE: AtomicBool = AtomicBool::new(false);

pub fn is_offline() -> bool {
    OFFLINE.load(Ordering::Relaxed)
}

/// つながった・つながらなかったを覚える。変わったら画面に知らせる
pub fn set_offline(app: &Host, offline: bool) {
    if OFFLINE.swap(offline, Ordering::Relaxed) != offline {
        app.emit("network-changed", serde_json::json!({ "offline": offline }));
    }
}

/// 通信の結果から、つながっているかを覚える（GitHub が断ったときも、つながってはいる）
pub fn note_result<T>(app: &Host, result: &Result<T, String>) {
    set_offline(app, matches!(result, Err(e) if is_network_error(e)));
}

/// Issue の番号の書き方（まだ GitHub に作っていない Issue は「仮1」）
pub fn issue_ref(number: i64) -> String {
    if number < 0 {
        format!("仮{}", -number)
    } else {
        format!("#{}", number)
    }
}

/// 通知の文。「{issue}」を番号にし、GitHub に作られた Issue ならリンクを付ける（ローカルのプロジェクトは付けない）
pub fn notice_text(notice: &Notice, owner: &str, repo: &str, number: i64) -> String {
    let text = notice.message.replace("{issue}", &issue_ref(number));
    match issue_link(owner, repo, number) {
        Some(link) if notice.message.contains("{issue}") => format!("{}\n{}", text, link),
        _ => text,
    }
}

/// GitHub に作られた Issue へのリンク（仮の番号と、ローカルのプロジェクトにはない）
pub(crate) fn issue_link(owner: &str, repo: &str, number: i64) -> Option<String> {
    return (number > 0 && !crate::local::is_local(owner)).then(|| format!("https://github.com/{}/{}/issues/{}", owner, repo, number));
}

/// 通知を出す（Discord・OS）
pub async fn deliver_notice(app: &Host, owner: &str, repo: &str, notice: &Notice, number: i64) {
    let text = notice_text(notice, owner, repo, number);
    if notice.channels.iter().any(|c| c == "os") {
        crate::scheduler::routine::send_os_notification_public(app, "Life Manager", &text);
    }
    if notice.channels.iter().any(|c| c == "discord") {
        match &notice.card {
            Some(card) => crate::notify::discord::send_card(app, owner, repo, card, number, issue_link(owner, repo, number)),
            None => crate::notify::discord::send_text(app, owner, repo, &text),
        }
    }
}

/// 直接送れたときの通知（画面への返事を待たせないよう、裏で出す。ローカルのプロジェクトは書けたあと。#335）
pub fn spawn_notice(app: &Host, owner: &str, repo: &str, notice: Option<Notice>, number: i64) {
    let Some(notice) = notice else { return };
    let (app, owner, repo) = (app.clone(), owner.to_string(), repo.to_string());
    tauri::async_runtime::spawn(async move {
        deliver_notice(&app, &owner, &repo, &notice, number).await;
    });
}

/// GitHub から読む。読めたら手元に写し、つながらないときは最後に読んだ内容を返す
pub async fn read_through(
    app: &Host,
    owner: &str,
    repo: &str,
    key: &str,
    fetch: impl Future<Output = Result<String, String>>,
) -> Result<String, String> {
    let result = fetch.await;
    note_result(app, &result);
    match result {
        Ok(json) => {
            store::remember(app, owner, repo, key, &json);
            Ok(json)
        }
        Err(e) if is_network_error(&e) => store::read_store(app, owner, repo).reads.remove(key).ok_or(e),
        Err(e) => Err(e),
    }
}

/// read_through と同じ。写しから返したときは、読んだ時刻も返す（つながっていれば None。前の写しで時刻が分からなければ ""。#274）
pub async fn read_through_at(
    app: &Host,
    owner: &str,
    repo: &str,
    key: &str,
    fetch: impl Future<Output = Result<String, String>>,
) -> Result<(String, Option<String>), String> {
    let result = fetch.await;
    note_result(app, &result);
    if let Ok(json) = &result {
        store::remember_at(app, owner, repo, key, json);
    }
    return through_at(result, || store::cached_read(&store::read_store(app, owner, repo), key));
}

/// read_through_at の返し方（UT-38）。つながっていれば時刻なし。通信できなかったときだけ、前に読んだもの（cached）を読んだ時刻つきで返す
fn through_at(result: Result<String, String>, cached: impl FnOnce() -> Option<(String, String)>) -> Result<(String, Option<String>), String> {
    return match result {
        Ok(json) => Ok((json, None)),
        Err(e) if is_network_error(&e) => cached().map(|(json, at)| (json, Some(at))).ok_or(e),
        Err(e) => Err(e),
    };
}

/// 送信待ちに並べたあと: 画面に知らせ、つながっていそうならすぐ送りはじめる
fn queued(app: &Host, client: &GitHubClient, owner: &str, repo: &str) {
    store::notify_changed(app, owner, repo);
    // コマンドは送信待ちを送らない（並んだら失敗にする。unsent）
    if !is_offline() && !matches!(app.data_dir(), Ok(None)) {
        sync::spawn_flush(app.clone(), client.clone(), owner.to_string(), repo.to_string());
    }
}

/// コマンドで、つながらずに送信待ちへ並んだ変更があるか（コマンドは終わると送信待ちが消えるので、失敗にする）
pub fn unsent() -> bool {
    store::has_memory_outbox()
}

/// 直接送ってよいか（前の変更がまだ送信待ちなら、追い越さないよう後ろに並べる）
fn can_send_directly(app: &Host, owner: &str, repo: &str) -> bool {
    store::read_store(app, owner, repo).outbox.is_empty()
}

fn remember_issue(app: &Host, owner: &str, repo: &str, json: &str) {
    if let Ok(issue) = serde_json::from_str::<Value>(json) {
        let _ = store::with_store(app, owner, repo, |s| store::note_issue(s, &issue));
    }
}

// --- Issue ---

/// Issue の一覧（open / closed）。cached なら GitHub に聞かず、手元の写しに送信待ちを重ねたものを返す
pub async fn list_issues(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    state: &str,
    cached: bool,
) -> Result<String, String> {
    if state != "open" && state != "closed" {
        return client.list_issues(owner, repo, state).await;
    }
    let key = format!("issues:{}", state);
    let has_copy = store::read_store(app, owner, repo).reads.contains_key(&key);
    if !(cached && has_copy) {
        read_through(app, owner, repo, &key, client.list_issues(owner, repo, state)).await?;
    }
    let (open, closed) = store::issues_view(&store::read_store(app, owner, repo));
    Ok(Value::Array(if state == "closed" { closed } else { open }).to_string())
}

/// 仲間の変更を読み直す（#269）。写しのいちばん新しい updated_at より後に変わった Issue だけを読み、写しに入れて、
/// 送信待ちを重ねた一覧 `{ "open": [...], "closed": [...] }` を返す。写しがまだなければ全部読む。つながらないときは写しをそのまま返す
pub async fn refresh_issues(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<String, String> {
    match store::latest_updated(&store::read_store(app, owner, repo)) {
        Some(since) => {
            let result = client.list_issues_since(owner, repo, "all", &since).await;
            note_result(app, &result);
            match result {
                Ok(json) => {
                    let fresh: Vec<Value> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                    store::with_store(app, owner, repo, |s| store::note_refreshed(s, &fresh))?;
                }
                Err(e) if is_network_error(&e) => {}
                Err(e) => return Err(e),
            }
        }
        None => {
            for state in ["open", "closed"] {
                let key = format!("issues:{}", state);
                match read_through(app, owner, repo, &key, client.list_issues(owner, repo, state)).await {
                    Err(e) if !is_network_error(&e) => return Err(e),
                    _ => {}
                }
            }
        }
    }
    let (open, closed) = store::issues_view(&store::read_store(app, owner, repo));
    Ok(serde_json::json!({ "open": open, "closed": closed }).to_string())
}

pub async fn create_issue(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    title: String,
    body: String,
    labels: Vec<String>,
    milestone: Option<i64>,
    assignees: Option<Vec<String>>,
    notice: Option<Notice>,
) -> Result<String, String> {
    // 仮の番号のマイルストーン（まだ GitHub にない）に入れるときは、マイルストーンを送ってから（#272）
    let milestone = milestone.map(|m| store::real_milestone(&store::read_store(app, owner, repo), m));
    if can_send_directly(app, owner, repo) && !milestone.is_some_and(|m| m < 0) {
        let result = client.create_issue(owner, repo, &title, &body, labels.clone(), milestone.map(|m| m as u32), assignees.clone()).await;
        note_result(app, &result);
        match result {
            Ok(json) => {
                remember_issue(app, owner, repo, &json);
                let number = serde_json::from_str::<Value>(&json).ok().and_then(|v| v["number"].as_i64()).unwrap_or(0);
                spawn_notice(app, owner, repo, notice, number);
                return Ok(json);
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    let issue = store::with_store(app, owner, repo, |s| store::enqueue_create(s, title, body, labels, milestone, assignees, notice))?;
    queued(app, client, owner, repo);
    Ok(issue.to_string())
}

pub async fn update_issue(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    number: i64,
    changes: Changes,
    notice: Option<Notice>,
) -> Result<String, String> {
    let snapshot = store::read_store(app, owner, repo);
    let number = store::real_number(&snapshot, number);
    let mut changes = changes;
    changes.milestone = changes.milestone.map(|m| store::real_milestone(&snapshot, m));
    // 本文の中の、もう GitHub に作られた仮の番号（関連の印 #-1 など）は、本当の番号にしてから送る（6-20 #395）
    changes.body = changes.body.map(|b| store::rewrite_known_refs(&snapshot, &b));
    if number > 0 && can_send_directly(app, owner, repo) && !changes.milestone.is_some_and(|m| m < 0) {
        let c = changes.clone();
        let result = client
            .update_issue(owner, repo, number as u32, c.title, c.body, c.state, c.labels, c.milestone.map(|m| m as u32), c.assignees, c.state_reason, c.duplicate_issue_id)
            .await;
        note_result(app, &result);
        match result {
            Ok(json) => {
                remember_issue(app, owner, repo, &json);
                spawn_notice(app, owner, repo, notice, number);
                return Ok(json);
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    let issue = store::with_store(app, owner, repo, |s| store::enqueue_update(s, number, changes, notice))?;
    queued(app, client, owner, repo);
    Ok(issue.to_string())
}

// --- マイルストーン。つながらないときは送信待ちに並べる（#272） ---

/// 開いているマイルストーン（つながらないときは最後に読んだもの）に、送信待ちの作る・変える・閉じるを重ねたもの
pub async fn list_milestones(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<String, String> {
    match read_through(app, owner, repo, "milestones", client.list_milestones(owner, repo)).await {
        Err(e) if !is_network_error(&e) => return Err(e),
        _ => {}
    }
    Ok(Value::Array(store::milestones_view(&store::read_store(app, owner, repo))).to_string())
}

/// 閉じたマイルストーン。つながらないときは、前に読んだ分（6-23 #381）。
/// 送信待ちの「閉じる」「開き直す」も重ねる（切れている間に閉じたものも、段に CLEAR で出す。7-15 #439）
pub async fn list_closed_milestones(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<String, String> {
    match read_through(app, owner, repo, "closed_milestones", client.list_closed_milestones(owner, repo)).await {
        Err(e) if !is_network_error(&e) => return Err(e),
        _ => {}
    }
    Ok(Value::Array(store::milestone_views(&store::read_store(app, owner, repo)).1).to_string())
}

pub async fn create_milestone(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    title: String,
    description: String,
    due_on: Option<String>,
) -> Result<String, String> {
    if can_send_directly(app, owner, repo) {
        let result = client.create_milestone(owner, repo, &title, &description, due_on.clone()).await;
        note_result(app, &result);
        match result {
            Ok(json) => {
                if let Ok(m) = serde_json::from_str::<Value>(&json) {
                    let _ = store::with_store(app, owner, repo, |s| store::note_milestone(s, &m));
                }
                return Ok(json);
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    let milestone = store::with_store(app, owner, repo, |s| store::enqueue_create_milestone(s, title, description, due_on))?;
    queued(app, client, owner, repo);
    Ok(milestone.to_string())
}

/// マイルストーンを変える・閉じる・開き直す。number は仮の番号（まだ GitHub にない）でもよい
pub async fn update_milestone(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    number: i64,
    title: Option<String>,
    description: Option<String>,
    due_on: Option<String>,
    state: Option<String>,
) -> Result<String, String> {
    let number = store::real_milestone(&store::read_store(app, owner, repo), number);
    if number > 0 && can_send_directly(app, owner, repo) {
        let result = client
            .update_milestone(owner, repo, number as u32, title.clone(), description.clone(), due_on.clone(), state.clone())
            .await;
        note_result(app, &result);
        match result {
            Ok(json) => {
                if let Ok(m) = serde_json::from_str::<Value>(&json) {
                    let _ = store::with_store(app, owner, repo, |s| store::note_milestone(s, &m));
                }
                return Ok(json);
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    let milestone = store::with_store(app, owner, repo, |s| store::enqueue_update_milestone(s, number, title, description, due_on, state))?;
    queued(app, client, owner, repo);
    Ok(milestone.to_string())
}

// --- コメント ---

pub async fn list_comments(app: &Host, client: &GitHubClient, owner: &str, repo: &str, number: i64) -> Result<String, String> {
    let number = store::real_number(&store::read_store(app, owner, repo), number);
    if number > 0 {
        let key = format!("comments:{}", number);
        match read_through(app, owner, repo, &key, client.list_comments(owner, repo, number as u32)).await {
            // つながらず、まだ一度も読んでいないときは、送信待ちのコメントだけを見せる
            Err(e) if !is_network_error(&e) => return Err(e),
            _ => {}
        }
    }
    let user = current_user(app, Some(owner), Some(repo));
    Ok(Value::Array(store::comments_view(&store::read_store(app, owner, repo), number, &user)).to_string())
}

pub async fn create_comment(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    number: i64,
    body: String,
    notice: Option<Notice>,
) -> Result<String, String> {
    let number = store::real_number(&store::read_store(app, owner, repo), number);
    if number > 0 && can_send_directly(app, owner, repo) {
        let result = client.create_comment(owner, repo, number as u32, &body).await;
        note_result(app, &result);
        match result {
            Ok(json) => {
                if let Ok(comment) = serde_json::from_str::<Value>(&json) {
                    let _ = store::with_store(app, owner, repo, |s| store::note_comment(s, number, &comment));
                }
                spawn_notice(app, owner, repo, notice, number);
                return Ok(json);
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    let user = current_user(app, Some(owner), Some(repo));
    let comment = store::with_store(app, owner, repo, |s| store::enqueue_comment(s, number, body, &user, notice))?;
    queued(app, client, owner, repo);
    Ok(comment.to_string())
}

/// 自分のコメントを編集する（#567）。base は編集を始めたときの文（つながったあとに送るとき、GitHub の今の文と比べる）
pub async fn update_comment(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    number: i64,
    id: i64,
    body: String,
    base: Option<String>,
) -> Result<String, String> {
    if id <= 0 {
        return Err("まだ送っていないコメントは編集できません".to_string());
    }
    let snapshot = store::read_store(app, owner, repo);
    let number = store::real_number(&snapshot, number);
    let body = store::rewrite_known_refs(&snapshot, &body);
    if can_send_directly(app, owner, repo) {
        let result = client.update_comment(owner, repo, id as u64, &body).await;
        note_result(app, &result);
        match result {
            Ok(json) => {
                if let Ok(comment) = serde_json::from_str::<Value>(&json) {
                    let _ = store::with_store(app, owner, repo, |s| store::note_comment_edited(s, number, &comment));
                }
                return Ok(json);
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    let user = current_user(app, Some(owner), Some(repo));
    let comment = store::with_store(app, owner, repo, |s| store::enqueue_comment_edit(s, number, id, body, base, &user))?;
    queued(app, client, owner, repo);
    Ok(comment.to_string())
}

// --- Issue テンプレート（.github/ISSUE_TEMPLATE） ---

const TEMPLATES_KEY: &str = "issue-templates";

/// 置いた直後のテンプレート（GitHub がしばらく古い一覧を返しても、消えたように見せないため）
static RECENT_TEMPLATES: std::sync::Mutex<Vec<(String, std::time::Instant, IssueTemplate)>> = std::sync::Mutex::new(Vec::new());
const RECENT_TEMPLATES_WINDOW: std::time::Duration = std::time::Duration::from_secs(180);

/// GitHub から読んだ一覧に、置いた直後でまだ出てこないテンプレートを足す
fn with_recent_templates(owner: &str, repo: &str, mut list: Vec<IssueTemplate>) -> Vec<IssueTemplate> {
    let key = format!("{}/{}", owner, repo);
    let mut recent = RECENT_TEMPLATES.lock().unwrap_or_else(|e| e.into_inner());
    recent.retain(|(_, at, _)| at.elapsed() < RECENT_TEMPLATES_WINDOW);
    for (k, _, t) in recent.iter() {
        if *k == key && !list.iter().any(|x| x.file == t.file) {
            list.push(t.clone());
        }
    }
    list.sort_by(|a, b| a.file.cmp(&b.file));
    list
}

/// リポジトリのテンプレート。つながらないときは、最後に読んだもの
pub async fn list_issue_templates(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<Vec<IssueTemplate>, String> {
    let result = templates::list(client, owner, repo).await;
    note_result(app, &result);
    match result {
        Ok(list) => {
            let list = with_recent_templates(owner, repo, list);
            store::remember(app, owner, repo, TEMPLATES_KEY, &serde_json::to_string(&list).unwrap_or_default());
            Ok(list)
        }
        Err(e) if is_network_error(&e) => store::read_store(app, owner, repo)
            .reads
            .get(TEMPLATES_KEY)
            .and_then(|s| serde_json::from_str(s).ok())
            .ok_or(e),
        Err(e) => Err(e),
    }
}

/// テンプレートを置く（1 つのコミット）。置いたものを手元の写しにも足す（直後は GitHub が古い一覧を返すことがあるため）
pub async fn add_issue_templates(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    added: Vec<IssueTemplate>,
    message: &str,
) -> Result<Vec<IssueTemplate>, String> {
    let result = templates::add(client, owner, repo, &added, message).await;
    note_result(app, &result);
    result?;
    {
        let mut recent = RECENT_TEMPLATES.lock().unwrap_or_else(|e| e.into_inner());
        let now = std::time::Instant::now();
        recent.extend(added.iter().map(|t| (format!("{}/{}", owner, repo), now, t.clone())));
    }
    let mut list: Vec<IssueTemplate> = store::read_store(app, owner, repo)
        .reads
        .get(TEMPLATES_KEY)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    list.retain(|t| !added.iter().any(|a| a.file == t.file));
    list.extend(added);
    list.sort_by(|a, b| a.file.cmp(&b.file));
    store::remember(app, owner, repo, TEMPLATES_KEY, &serde_json::to_string(&list).unwrap_or_default());
    Ok(list)
}

// --- 変更の履歴（タイムライン）。つながらないときは前に読んだもの（#274） ---

/// 画面に返す形 `{ "events": [...], "cached_at": null | "読んだ時刻" }`（cached_at は、前に読んだものを返したときだけ）
pub fn timeline_payload(events_json: &str, cached_at: Option<String>) -> String {
    let events: Value = serde_json::from_str(events_json).unwrap_or_else(|_| Value::Array(Vec::new()));
    serde_json::json!({ "events": events, "cached_at": cached_at }).to_string()
}

/// 返す形（オブジェクト）に、前に読んだ時刻 `cached_at` を足す（つながっていれば null。ヒストリー・チームの仕事。#275）
pub fn with_cached_at(json: &str, cached_at: Option<String>) -> Result<Value, String> {
    let mut value: Value = serde_json::from_str(json).map_err(|e| format!("JSONパースエラー: {}", e))?;
    if let Some(object) = value.as_object_mut() {
        object.insert("cached_at".into(), serde_json::json!(cached_at));
    }
    return Ok(value);
}

pub async fn list_timeline(app: &Host, client: &GitHubClient, owner: &str, repo: &str, number: u32) -> Result<String, String> {
    let key = format!("timeline:{}", number);
    return timeline_result(read_through_at(app, owner, repo, &key, client.list_timeline(owner, repo, number)).await);
}

/// list_timeline の返し方（UT-39）
fn timeline_result(read: Result<(String, Option<String>), String>) -> Result<String, String> {
    return match read {
        Ok((json, cached_at)) => Ok(timeline_payload(&json, cached_at)),
        // 前に読んだことがなければ、今までどおり
        Err(e) if is_network_error(&e) => Err("つながっていないので、変更の履歴は出せません（コメントは出せます）".into()),
        Err(e) => Err(e),
    };
}

// --- サブイシュー（親子）。つながらないときは送信待ちに並べる（#273） ---

/// 子の一覧。つながらないときは前に読んだもの（読んだことがなければ、Issue の一覧の中で親がこの Issue のもの）。
/// どちらにも、送信待ちの付ける・外すを重ねる。まだ GitHub にない親（仮の番号）は、送信待ちだけから作る
pub async fn list_sub_issues(app: &Host, client: &GitHubClient, owner: &str, repo: &str, number: i64) -> Result<String, String> {
    let number = store::real_number(&store::read_store(app, owner, repo), number);
    let base: Vec<Value> = if number > 0 {
        let key = format!("sub_issues:{}", number);
        match read_through(app, owner, repo, &key, client.list_sub_issues(owner, repo, number as u32)).await {
            Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
            Err(e) if is_network_error(&e) => store::children_in_view(&store::read_store(app, owner, repo), number),
            Err(e) => return Err(e),
        }
    } else {
        Vec::new()
    };
    Ok(Value::Array(store::sub_issues_view(&store::read_store(app, owner, repo), number, base)).to_string())
}

/// 子にする（ほかの親の子なら、replace_parent で付け替える）
pub async fn add_sub_issue(app: &Host, client: &GitHubClient, owner: &str, repo: &str, parent: i64, child: i64, replace_parent: bool) -> Result<String, String> {
    link_sub_issue(app, client, owner, repo, parent, child, true, replace_parent).await
}

/// 子から外す（Issue は消えない）
pub async fn remove_sub_issue(app: &Host, client: &GitHubClient, owner: &str, repo: &str, parent: i64, child: i64) -> Result<String, String> {
    link_sub_issue(app, client, owner, repo, parent, child, false, false).await
}

/// つながっていて、親も子も GitHub にあり、前の変更が送信待ちでなければ直接送る（子の id は写しから。なければ GitHub から読む）。
/// 送れたら手元の写しの「子の数」と「親」も合わせる。そうでなければ送信待ちに並べる
#[allow(clippy::too_many_arguments)]
async fn link_sub_issue(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    parent: i64,
    child: i64,
    linked: bool,
    replace_parent: bool,
) -> Result<String, String> {
    let snapshot = store::read_store(app, owner, repo);
    let (parent, child) = (store::real_number(&snapshot, parent), store::real_number(&snapshot, child));
    if parent > 0 && child > 0 && can_send_directly(app, owner, repo) {
        let id = match store::issue_id(&snapshot, child) {
            Some(id) => Ok(id),
            None => client.get_issue(owner, repo, child as u32).await.and_then(|json| {
                serde_json::from_str::<Value>(&json).ok().and_then(|v| v["id"].as_u64()).ok_or_else(|| format!("{} の id が分かりません", issue_ref(child)))
            }),
        };
        let result = match id {
            Ok(id) if linked => client.add_sub_issue(owner, repo, parent as u32, id, replace_parent).await.map(|json| (id, json)),
            Ok(id) => client.remove_sub_issue(owner, repo, parent as u32, id).await.map(|json| (id, json)),
            Err(e) => Err(e),
        };
        note_result(app, &result);
        match result {
            Ok((id, json)) => {
                let _ = store::with_store(app, owner, repo, |s| store::note_sub_issue(s, parent, id as i64, linked));
                return Ok(json);
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    let view = store::with_store(app, owner, repo, |s| store::enqueue_sub_issue(s, parent, child, linked, replace_parent))?;
    queued(app, client, owner, repo);
    Ok(view.to_string())
}

// --- 設定（config/*.yaml） ---

/// 設定を読む（つながらないときは最後に読んだ内容。ファイルがないときは空。送信待ちの書き換えがあれば、それを見せる）
pub async fn read_config(app: &Host, client: &GitHubClient, owner: &str, repo: &str, key: &str) -> Result<String, String> {
    let kind = config::kind(key)?;
    let read_key = format!("config:{}", key);
    let fetched = client.get_contents(owner, repo, kind.path).await;
    note_result(app, &fetched);
    let read = match fetched {
        Ok((content, _sha)) => config::read_part(kind, Some(&content)).map(|json| {
            store::remember(app, owner, repo, &read_key, &json);
            json
        }),
        Err(e) if is_network_error(&e) => {
            Ok(store::read_store(app, owner, repo).reads.remove(&read_key).unwrap_or_else(|| kind.empty.to_string()))
        }
        Err(_) => Ok(kind.empty.to_string()),
    };
    match store::pending_config(&store::read_store(app, owner, repo), key) {
        Some(json) => Ok(json),
        None => read,
    }
}

/// 設定を GitHub から読む。ファイルがなければ空、読めなければエラー（空だと思って書き直すと、今の設定が消えるため）
pub async fn read_config_strict(client: &GitHubClient, owner: &str, repo: &str, key: &str) -> Result<String, String> {
    let kind = config::kind(key)?;
    match client.get_contents(owner, repo, kind.path).await {
        Ok((content, _sha)) => config::read_part(kind, Some(&content)),
        Err(e) if e.starts_with("HTTP 404") => Ok(kind.empty.to_string()),
        Err(e) => Err(e),
    }
}

/// GitHub の設定ファイルの一部を書き換える（ほかの部分は今のファイルのものを残す）。書いたあとの内容を返す。
/// base があれば、そのあとでコマンドやほかの人が変えた分も残す（config::keep_others）
async fn write_config(client: &GitHubClient, owner: &str, repo: &str, kind: &config::Kind, json: &str, base: Option<&str>) -> Result<String, String> {
    let (content, sha) = match client.get_contents(owner, repo, kind.path).await {
        Ok((content, sha)) => (Some(content), Some(sha)),
        Err(e) if e.starts_with("HTTP 404") => (None, None),
        Err(e) => return Err(e),
    };
    let json = config::keep_others(kind, content.as_deref(), base, json)?;
    let yaml = config::write_part(kind, content.as_deref(), &json)?;
    client.put_contents(owner, repo, kind.path, &yaml, kind.commit, sha).await?;
    config::read_part(kind, Some(&yaml))
}

/// 読んでから書くまでのあいだに GitHub の版がずれて断られたら（書いた直後は古い版が返ることがある）、少し待って一度だけやり直す（#64）
async fn retry_if_stale<T, F, Fut>(mut attempt: F) -> Result<T, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, String>>,
{
    match attempt().await {
        Err(e) if recent::is_stale_write(&e) => {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            attempt().await
        }
        result => result,
    }
}
/// 設定を書き換える。つながらないとき・同じ設定の書き換えが送信待ちのときは、送信待ちに並べる。返すのは画面に出す言葉
pub async fn save_config(app: &Host, client: &GitHubClient, owner: &str, repo: &str, key: &str, json: String, base: Option<String>) -> Result<String, String> {
    let kind = config::kind(key)?;
    // 形を確かめておく（壊れた内容を並べないように）
    config::write_part(kind, None, &json)?;
    let waiting = store::pending_config(&store::read_store(app, owner, repo), key).is_some();
    // まだ GitHub に作っていない Issue のリマインダーは、その Issue を送ったあとに書く
    let temporary = key == "reminders" && config::has_temporary_reminders(&json);
    if !waiting && !temporary {
        let result = retry_if_stale(|| write_config(client, owner, repo, kind, &json, base.as_deref())).await;
        note_result(app, &result);
        match result {
            Ok(written) => {
                store::remember(app, owner, repo, &format!("config:{}", key), &written);
                return Ok(format!("{}を保存しました", kind.label));
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    store::with_store(app, owner, repo, |s| store::enqueue_config(s, key, json, base))?;
    queued(app, client, owner, repo);
    Ok(format!("{}を保存しました{}", kind.label, PENDING_NOTE))
}

/// 自分のニックネーム（key = nicknames。#267）か Discord のユーザー ID（discord_ids。#589）を登録する。空なら外す。
/// ログインしている人の分だけを変え、ほかの人の分は今のものを残す
pub async fn save_mine(app: &Host, client: &GitHubClient, owner: &str, repo: &str, key: &str, value: &str) -> Result<String, String> {
    let login = login_of(app, client, owner, repo).await?;
    let now = match store::pending_config(&store::read_store(app, owner, repo), key) {
        Some(json) => json,
        None => match read_config_strict(client, owner, repo, key).await {
            Ok(json) => json,
            Err(e) if is_network_error(&e) => read_config(app, client, owner, repo, key).await?,
            Err(e) => return Err(e),
        },
    };
    let json = config::with_mine(key, &now, &login, value)?;
    save_config(app, client, owner, repo, key, json, Some(now)).await
}

// --- 日誌 ---

#[derive(Debug, Serialize)]
pub struct JournalResult {
    /// 保存したノート（そろえたもの。4-43 #340）
    pub content: String,
    /// 送信待ちに並べた
    pub pending: bool,
}

/// 日誌のファイルの名前（YYYY-MM-DD.md）から日付。ほかの名前なら None
pub fn journal_date_of(name: &str) -> Option<String> {
    let date = name.strip_suffix(".md")?;
    let ok = date.len() == 10 && date.char_indices().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
    ok.then(|| date.to_string())
}

/// 日誌を書いた日と人の写しの鍵（4-45 #345）
const DAYS_KEY: &str = "journal-days";

/// 日誌を書いた日と人（journal/日付/ログイン名.md。日誌のカレンダーの 📓。4-45 #345）。
/// つながらないときは、最後に読んだ一覧と、この端末で読んだノート。どちらにも、送信待ちのノートを重ねる
pub async fn list_journal_days(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<Vec<generator::JournalDay>, String> {
    let fetched = generator::list_journal_days(client, owner, repo).await;
    note_result(app, &fetched);
    let store = store::read_store(app, owner, repo);
    let mut days: std::collections::BTreeSet<generator::JournalDay> = match fetched {
        Ok(days) => {
            store::remember(app, owner, repo, DAYS_KEY, &serde_json::to_string(&days).unwrap_or_default());
            days.into_iter().collect()
        }
        Err(e) if is_network_error(&e) => {
            let mut days: std::collections::BTreeSet<generator::JournalDay> =
                store.reads.get(DAYS_KEY).and_then(|json| serde_json::from_str::<Vec<generator::JournalDay>>(json).ok()).unwrap_or_default().into_iter().collect();
            for date in store.reads.keys().filter_map(|k| k.strip_prefix("journal-notes:")) {
                for n in cached_notes(&store, date).unwrap_or_default() {
                    days.insert(generator::JournalDay { date: date.to_string(), person: n.person });
                }
            }
            days
        }
        Err(e) => return Err(e),
    };
    for (date, person, notes) in store::pending_notes_days(&store) {
        let day = generator::JournalDay { date, person };
        if generator::tidy_notes(&notes).is_empty() {
            days.remove(&day);
        } else {
            days.insert(day);
        }
    }
    Ok(days.into_iter().collect())
}

/// 人のノートの写しの鍵（4-43 #340）
fn notes_key(date: &str) -> String {
    format!("journal-notes:{}", date)
}

/// この端末に写した、その日の人のノート
fn cached_notes(store: &store::RepoStore, date: &str) -> Option<Vec<generator::PersonNotes>> {
    store.reads.get(&notes_key(date)).and_then(|json| serde_json::from_str(json).ok())
}

/// 人のノートを、一覧の中で置き換える（空なら外す。ログイン名の順）
fn put_person(list: &mut Vec<generator::PersonNotes>, person: &str, body: &str) {
    list.retain(|n| n.person != person);
    if !body.is_empty() {
        list.push(generator::PersonNotes { person: person.to_string(), body: body.to_string() });
        list.sort_by(|a, b| a.person.cmp(&b.person));
    }
}

/// その日の、人のノート（journal/日付/ログイン名.md。4-43 #340）。つながらないときは最後に読んだもの。送信待ちのノートを重ねる
pub async fn get_journal_notes(app: &Host, client: &GitHubClient, owner: &str, repo: &str, date: &str) -> Result<Vec<generator::PersonNotes>, String> {
    let fetched = generator::list_person_notes(client, owner, repo, date).await;
    note_result(app, &fetched);
    let store = store::read_store(app, owner, repo);
    let mut list = match fetched {
        Ok(list) => {
            store::remember(app, owner, repo, &notes_key(date), &serde_json::to_string(&list).unwrap_or_default());
            list
        }
        Err(e) if is_network_error(&e) => cached_notes(&store, date).unwrap_or_default(),
        Err(e) => return Err(e),
    };
    for (person, notes) in store::pending_people_notes(&store, date) {
        put_person(&mut list, &person, &generator::tidy_notes(&notes));
    }
    Ok(list)
}

/// ログインしている人のログイン名（覚えたものがあれば、それ。なければ GitHub に聞く）
pub(crate) async fn login_of(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<String, String> {
    let login = |user: &Value| user["login"].as_str().unwrap_or("").to_string();
    let known = login(&current_user(app, Some(owner), Some(repo)));
    if !known.is_empty() {
        return Ok(known);
    }
    let json = get_current_user(app, client, Some(owner), Some(repo)).await?;
    let fetched = login(&serde_json::from_str(&json).unwrap_or(Value::Null));
    if fetched.is_empty() {
        return Err("ログインしている人が分からないため、保存できません".into());
    }
    Ok(fetched)
}

/// 自分のノートを保存する（journal/日付/ログイン名.md だけ。4-43 #340）。つながらないときは送信待ちに並べる。
/// 返す content は、保存したノート（そろえたもの）
pub async fn save_journal_notes(
    app: &Host,
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    date: &str,
    notes: String,
) -> Result<JournalResult, String> {
    let login = login_of(app, client, owner, repo).await?;
    let person = login.as_str();
    generator::person_notes_path(date, person)?;
    let waiting = store::pending_person_notes(&store::read_store(app, owner, repo), date, person).is_some();
    if !waiting {
        let result = retry_if_stale(|| generator::save_person_notes(client, owner, repo, date, person, &notes)).await;
        note_result(app, &result);
        match result {
            Ok(body) => {
                let mut list = cached_notes(&store::read_store(app, owner, repo), date).unwrap_or_default();
                put_person(&mut list, person, &body);
                store::remember(app, owner, repo, &notes_key(date), &serde_json::to_string(&list).unwrap_or_default());
                return Ok(JournalResult { content: body, pending: false });
            }
            Err(e) if !is_network_error(&e) => return Err(e),
            Err(_) => {}
        }
    }
    // 送るときに GitHub 側の変更とまとめるため、今見えている自分のノートを base にする（写しがなければ空）
    let base = cached_notes(&store::read_store(app, owner, repo), date)
        .and_then(|list| list.into_iter().find(|n| n.person == person).map(|n| n.body))
        .unwrap_or_default();
    let body = generator::tidy_notes(&notes);
    store::with_store(app, owner, repo, |s| store::enqueue_journal_notes(s, date, Some(person), body.clone(), Some(base)))?;
    queued(app, client, owner, repo);
    Ok(JournalResult { content: body, pending: true })
}

// --- ログインしている人 ---

fn current_user(app: &Host, owner: Option<&str>, repo: Option<&str>) -> Value {
    let from_repo = match (owner, repo) {
        (Some(o), Some(r)) => store::read_store(app, o, r).reads.remove("user"),
        _ => None,
    };
    from_repo
        .or_else(|| store::read_global(app, "user"))
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or(Value::Null)
}

fn remember_user(app: &Host, owner: Option<&str>, repo: Option<&str>, json: &str) {
    let _ = store::write_global(app, "user", json);
    if let (Some(o), Some(r)) = (owner, repo) {
        store::remember(app, o, r, "user", json);
    }
}

/// リポジトリごとにトークンが違うことがあるので、リポジトリが分かるときはリポジトリごとにも覚える
pub async fn get_current_user(app: &Host, client: &GitHubClient, owner: Option<&str>, repo: Option<&str>) -> Result<String, String> {
    let result = client.get_authenticated_user().await;
    note_result(app, &result);
    match result {
        Ok(json) => {
            remember_user(app, owner, repo, &json);
            Ok(json)
        }
        Err(e) if is_network_error(&e) => match current_user(app, owner, repo) {
            Value::Null => Err(e),
            user => Ok(user.to_string()),
        },
        Err(e) => Err(e),
    }
}

// --- 送信待ちの様子・送る・ぶつかったものを決める ---

/// ぶつかったもの（本文・日誌のノート・コメントは、行ごとのまとめも付ける）
#[derive(Debug, Serialize)]
pub struct ConflictView {
    #[serde(flatten)]
    pub conflict: Conflict,
    pub hunks: Option<Vec<merge::Hunk>>,
}

#[derive(Debug, Serialize)]
pub struct OfflineStatus {
    /// 最後の通信ができなかった
    pub offline: bool,
    pub pending: Vec<PendingItem>,
    pub conflicts: Vec<ConflictView>,
}

pub fn status(app: &Host, owner: &str, repo: &str) -> OfflineStatus {
    let store = store::read_store(app, owner, repo);
    let conflicts = store
        .conflicts
        .iter()
        .map(|c| {
            let hunks = if matches!(c.field.as_str(), "body" | "journal" | "comment") {
                let n = merge::normalize_newlines;
                merge::merge_lines(&n(&c.base), &n(&c.local), &n(&c.remote))
            } else {
                None
            };
            ConflictView { conflict: c.clone(), hunks }
        })
        .collect();
    OfflineStatus { offline: is_offline(), pending: store::pending_items(&store), conflicts }
}

/// 今すぐ送る。送るものがなく、前につながらなかったときは、つながったか確かめる
pub async fn sync_now(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<sync::SyncResult, String> {
    if store::read_store(app, owner, repo).outbox.is_empty() {
        if is_offline() {
            let result = client.get_authenticated_user().await;
            note_result(app, &result);
            if let Ok(json) = &result {
                remember_user(app, Some(owner), Some(repo), json);
            }
        }
        return Ok(sync::SyncResult { offline: is_offline(), ..Default::default() });
    }
    sync::flush(app, client, owner, repo).await
}

/// 「直して送る」で送る操作（タイトル・本文・日誌のノートだけ）
fn custom_op(conflict: &Conflict, value: String) -> Option<Op> {
    let at = store::now();
    match conflict.field.as_str() {
        "title" | "body" => {
            let mut changes = Changes::default();
            if conflict.field == "title" {
                changes.title = Some(value);
            } else {
                changes.body = Some(value);
            }
            Some(Op::UpdateIssue { number: conflict.number, changes, base: None, at, notice: None })
        }
        // 本文（body）と分ける。まとめた文を、タスクの本文ではなく、そのコメントへ送る（#567）
        "comment" => match &conflict.retry {
            Some(Op::UpdateComment { number, id, .. }) => Some(Op::UpdateComment { number: *number, id: *id, body: value, base: None, at }),
            _ => None,
        },
        "journal" => {
            // 人のノート（4-43 #340）なら、同じ人のファイルへ
            let person = match &conflict.retry {
                Some(Op::SaveJournalNotes { person, .. }) => person.clone(),
                _ => None,
            };
            Some(Op::SaveJournalNotes { date: conflict.kind.clone(), notes: value, base: None, at, person })
        }
        _ => None,
    }
}

/// ぶつかったものを片付ける。choice: "remote"（GitHub の内容を残す）/ "local"（自分の変更で上書き）/ "custom"（直した value を送る）
pub fn resolve_conflict(
    app: &Host,
    client: Option<&GitHubClient>,
    owner: &str,
    repo: &str,
    id: u64,
    choice: &str,
    value: Option<String>,
) -> Result<(), String> {
    let requeued = store::with_store(app, owner, repo, |s| {
        let Some(index) = s.conflicts.iter().position(|c| c.id == id) else { return false };
        let conflict = s.conflicts.remove(index);
        let op = match (choice, value) {
            ("local", _) => conflict.retry.clone(),
            ("custom", Some(value)) => custom_op(&conflict, value),
            _ => None,
        };
        match op {
            Some(op) => {
                s.outbox.push(op);
                true
            }
            None => false,
        }
    })?;
    match (requeued, client) {
        (true, Some(client)) => queued(app, client, owner, repo),
        _ => store::notify_changed(app, owner, repo),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // #567: ぶつかったコメントを手で直したら、タスクの本文ではなく、そのコメントへ送る
    #[test]
    fn a_hand_merged_comment_goes_to_the_comment() {
        let conflict = |retry: Option<Op>| Conflict {
            id: 1,
            number: 5,
            title: String::new(),
            field: "comment".into(),
            local: "a".into(),
            remote: "b".into(),
            base: "c".into(),
            message: String::new(),
            kind: String::new(),
            retry,
        };
        let retry = Op::UpdateComment { number: 5, id: 7, body: "a".into(), base: None, at: String::new() };
        assert!(matches!(custom_op(&conflict(Some(retry)), "ab".into()), Some(Op::UpdateComment { number: 5, id: 7, body, base: None, .. }) if body == "ab"));
        assert!(custom_op(&conflict(None), "ab".into()).is_none());
    }

    // UT-39: 変更の履歴は { events, cached_at } の形。つながっているときの cached_at は null
    #[test]
    fn timeline_comes_with_when_it_was_read() {
        let fresh: Value = serde_json::from_str(&timeline_payload(r#"[{"event":"closed"}]"#, None)).unwrap();
        assert_eq!(fresh, serde_json::json!({ "events": [{ "event": "closed" }], "cached_at": null }));
        let cached: Value = serde_json::from_str(&timeline_payload("[]", Some("2026-10-07T05:20:00Z".into()))).unwrap();
        assert_eq!(cached["cached_at"], "2026-10-07T05:20:00Z");
        assert_eq!(cached["events"], serde_json::json!([]));
        // 前に読んだことがなく、つながらないときは、決まった文のエラー。GitHub が断ったエラーはそのまま
        let offline = format!("{}x", crate::github::client::NETWORK_ERROR);
        assert_eq!(timeline_result(Err(offline)), Err("つながっていないので、変更の履歴は出せません（コメントは出せます）".to_string()));
        assert_eq!(timeline_result(Err("HTTP 404 Not Found: {}".into())), Err("HTTP 404 Not Found: {}".to_string()));
        let shown: Value = serde_json::from_str(&timeline_result(Ok(("[]".into(), Some("t".into())))).unwrap()).unwrap();
        assert_eq!(shown["cached_at"], "t");
    }

    // UT-38: つながっていれば時刻なし。通信できなかったときだけ、前に読んだものを読んだ時刻つきで返す。前に読んでいなければ、元のエラー
    #[test]
    fn cached_reads_come_with_when_they_were_read() {
        let offline = || format!("{}x", crate::github::client::NETWORK_ERROR);
        let cached = || Some(("[1]".to_string(), "2026-10-07T05:00:00Z".to_string()));
        assert_eq!(through_at(Ok("[2]".into()), cached), Ok(("[2]".to_string(), None)));
        assert_eq!(through_at(Err(offline()), cached), Ok(("[1]".to_string(), Some("2026-10-07T05:00:00Z".to_string()))));
        assert_eq!(through_at(Err(offline()), || None), Err(offline()));
        assert_eq!(through_at(Err("HTTP 404 Not Found: {}".into()), cached), Err("HTTP 404 Not Found: {}".to_string()));
    }

    // UT-67: ヒストリー・チームの仕事は、返す形に cached_at を足す（つながっていれば null、前に読んだ分なら読んだ時刻）
    #[test]
    fn activity_comes_with_when_it_was_read() {
        let fresh = with_cached_at(r#"{"events":[],"pulls":null}"#, None).unwrap();
        assert_eq!(fresh, serde_json::json!({ "events": [], "pulls": null, "cached_at": null }));
        let cached = with_cached_at(r#"{"commits":12,"done":null}"#, Some("2026-12-15T01:20:00Z".into())).unwrap();
        assert_eq!(cached, serde_json::json!({ "commits": 12, "done": null, "cached_at": "2026-12-15T01:20:00Z" }));
        // 時刻の分からない前の写しは ""（画面は「前に読んだもの」と出す）
        assert_eq!(with_cached_at("{}", Some(String::new())).unwrap()["cached_at"], "");
        assert!(with_cached_at("not json", None).is_err());
    }

    #[test]
    fn notices_use_the_number_given_by_github() {
        let notice = Notice { message: "✅ {issue} 牛乳 を完了".into(), channels: vec!["discord".into()], card: None };
        assert_eq!(notice_text(&notice, "o", "r", 66), "✅ #66 牛乳 を完了\nhttps://github.com/o/r/issues/66");
        assert_eq!(notice_text(&notice, "o", "r", -1), "✅ 仮1 牛乳 を完了");
        let plain = Notice { message: "📋 ルーチンIssue作成: 日報".into(), channels: vec![], card: None };
        assert_eq!(notice_text(&plain, "o", "r", 66), "📋 ルーチンIssue作成: 日報");
        // ローカルのプロジェクトは GitHub にないので、リンクを付けない（#335）
        assert_eq!(notice_text(&notice, crate::local::LOCAL_OWNER, "r", 66), "✅ #66 牛乳 を完了");
    }

    #[test]
    fn journal_dates_come_only_from_dated_markdown_files() {
        assert_eq!(journal_date_of("2026-10-01.md"), Some("2026-10-01".to_string()));
        assert_eq!(journal_date_of("2026-1-01.md"), None);
        assert_eq!(journal_date_of("2026-10-01.txt"), None);
        assert_eq!(journal_date_of("README.md"), None);
        assert_eq!(journal_date_of("2026_10_01.md"), None);
        assert_eq!(journal_date_of("2026-10-0a.md"), None);
    }
}
