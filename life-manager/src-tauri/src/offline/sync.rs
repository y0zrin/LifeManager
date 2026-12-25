//! 送信待ちの変更を、つながったときに順に GitHub へ送る。
//! 変更は、今の GitHub の内容と比べてから送る（オフラインのあいだに GitHub 側でも変わっていたら、まとめられるものはまとめ、
//! まとめられないものは上書きしないで知らせる）
use super::config;
use super::merge::{merge_set, merge_text, merge_value, normalize_newlines, same_set, Merge};
use super::store::{self, Changes, Conflict, Op};
use crate::github::client::{is_network_error, GitHubClient};
use crate::journal::generator;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use crate::host::Host;

/// 同時に 2 回送らないようにする
static SYNC_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Default, Serialize)]
pub struct SyncResult {
    /// 送れた件数
    pub sent: usize,
    /// まだ残っている件数
    pub pending: usize,
    /// つながらなかった（あとでもう一度送る）
    pub offline: bool,
    /// 送るのを止めた理由（トークンが無効など。直るまで送信待ちは残す）
    pub stopped: Option<String>,
    /// 仮の番号 → GitHub の番号
    pub mapping: HashMap<String, i64>,
}

/// 送れたときに、手元の写しに入れるものなど
#[derive(Default)]
struct Done {
    created: Option<(i64, i64)>,
    /// マイルストーンを作れた（仮の番号 → 本当の番号。#272）
    created_milestone: Option<(i64, i64)>,
    /// 作った・変えたマイルストーン（手元の写しに入れる）
    milestone: Option<Value>,
    /// 子にした・外した（親の番号・子の id・つないだか。#273）
    sub_issue: Option<(i64, i64, bool)>,
    issue: Option<Value>,
    comment: Option<(i64, Value)>,
    /// 編集したコメント（Issue の番号と、編集したあとのコメント。#567）
    edited_comment: Option<(i64, Value)>,
    conflicts: Vec<Conflict>,
    /// 手元の写しに入れるもの（キー → 内容）
    reads: Vec<(String, String)>,
    /// GitHub を実際に書き換えたときの Issue の番号（お知らせに使う）
    notify: Option<i64>,
}

enum Outcome {
    Done(Done),
    /// つながらない（送信待ちはそのまま）
    Offline,
    /// GitHub が受け付けない状態（トークンが無効・GitHub の不調など）。送信待ちはそのまま残して止める
    Stop(String),
    /// この変更は送れない（Issue が消されたなど）。送信待ちから外し、使う人に知らせる
    Failed(String),
}

fn status_of(error: &str) -> u16 {
    error.strip_prefix("HTTP ").and_then(|s| s.get(..3)).and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn classify(error: String) -> Outcome {
    if is_network_error(&error) {
        return Outcome::Offline;
    }
    match status_of(&error) {
        // 409: 読んでから書くまでのあいだにファイルが変わった。次に送るときに読み直す
        401 | 403 | 409 | 429 => Outcome::Stop(error),
        // 422 の「sha がない」も、読んだ版がずれていただけ（次に送るときに読み直す）
        422 if error.contains("sha") => Outcome::Stop(error),
        s if s >= 500 => Outcome::Stop(error),
        _ => Outcome::Failed(error),
    }
}

fn parse(json: &str) -> Value {
    serde_json::from_str(json).unwrap_or(Value::Null)
}

fn names(issue: &Value, key: &str, field: &str) -> Vec<String> {
    issue[key]
        .as_array()
        .map(|xs| xs.iter().filter_map(|x| x[field].as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default()
}

/// Issue の項目がぶつかったときの記録。「自分の変更で上書き」なら force を比べずに送る
fn conflict(number: i64, remote: &Value, field: &str, values: (String, String, String), force: Changes) -> Conflict {
    let (local, remote_value, base) = values;
    Conflict {
        id: 0,
        number,
        title: remote["title"].as_str().unwrap_or("").to_string(),
        field: field.to_string(),
        local,
        remote: remote_value,
        base,
        message: String::new(),
        kind: String::new(),
        retry: Some(Op::UpdateIssue { number, changes: force, base: None, at: store::now(), notice: None }),
    }
}

/// 今の GitHub の内容と比べて、送る変更と、ぶつかったものを決める
fn decide(number: i64, remote: &Value, changes: &Changes, base: Option<&Changes>) -> (Changes, Vec<Conflict>) {
    let Some(base) = base else {
        // 「自分の変更で上書き」は比べずに送る
        return (changes.clone(), Vec::new());
    };
    let mut send = Changes::default();
    let mut conflicts = Vec::new();
    let text = |key: &str| remote[key].as_str().unwrap_or("").to_string();

    for (field, local, base_value, remote_value) in [
        ("title", &changes.title, &base.title, text("title")),
        ("state", &changes.state, &base.state, text("state")),
    ] {
        let Some(local) = local else { continue };
        let base_value = base_value.clone().unwrap_or_default();
        match merge_value(&base_value, local, &remote_value) {
            Merge::Keep => {}
            Merge::Send(v) => {
                if field == "title" {
                    send.title = Some(v);
                } else {
                    send.state = Some(v);
                }
            }
            Merge::Conflict => {
                let force = if field == "title" {
                    Changes { title: Some(local.clone()), ..Default::default() }
                } else {
                    Changes {
                        state: Some(local.clone()),
                        state_reason: changes.state_reason.clone(),
                        duplicate_issue_id: changes.duplicate_issue_id,
                        ..Default::default()
                    }
                };
                conflicts.push(conflict(number, remote, field, (local.clone(), remote_value, base_value), force));
            }
        }
    }

    // 閉じる理由は、状態を送るときだけ一緒に送る
    if send.state.is_some() {
        send.state_reason = changes.state_reason.clone();
        send.duplicate_issue_id = changes.duplicate_issue_id;
    }

    if let Some(local) = &changes.body {
        let remote_body = text("body");
        let base_body = base.body.clone().unwrap_or_default();
        match merge_text(&base_body, local, &remote_body) {
            Some(merged) if merged != normalize_newlines(&remote_body) => send.body = Some(merged),
            Some(_) => {}
            None => conflicts.push(conflict(
                number,
                remote,
                "body",
                (local.clone(), remote_body, base_body),
                Changes { body: Some(local.clone()), ..Default::default() },
            )),
        }
    }

    if let Some(local) = changes.milestone {
        let remote_value = remote["milestone"]["number"].as_i64().unwrap_or(0);
        let base_value = base.milestone.unwrap_or(0);
        match merge_value(&base_value, &local, &remote_value) {
            Merge::Keep => {}
            Merge::Send(v) => send.milestone = Some(v),
            Merge::Conflict => conflicts.push(conflict(
                number,
                remote,
                "milestone",
                (local.to_string(), remote_value.to_string(), base_value.to_string()),
                Changes { milestone: Some(local), ..Default::default() },
            )),
        }
    }

    // ラベル・担当者は、足したもの・外したものだけを当てる（ぶつからない）
    if let Some(local) = &changes.labels {
        let remote_names = names(remote, "labels", "name");
        let merged = merge_set(base.labels.as_deref().unwrap_or(&[]), local, &remote_names);
        if !same_set(&merged, &remote_names) {
            send.labels = Some(merged);
        }
    }
    if let Some(local) = &changes.assignees {
        let remote_logins = names(remote, "assignees", "login");
        let merged = merge_set(base.assignees.as_deref().unwrap_or(&[]), local, &remote_logins);
        if !same_set(&merged, &remote_logins) {
            send.assignees = Some(merged);
        }
    }
    (send, conflicts)
}

/// コメントの編集を、今の GitHub の文と比べて、送る文（同じなら None）と、ぶつかったものを決める（#567）
fn decide_comment(number: i64, id: i64, remote: &Value, local: &str, base: Option<&str>) -> (Option<String>, Vec<Conflict>) {
    let Some(base) = base else {
        // 「自分の変更で上書き」は比べずに送る
        return (Some(local.to_string()), Vec::new());
    };
    let now = remote["body"].as_str().unwrap_or("");
    match merge_text(base, local, now) {
        Some(merged) if merged != normalize_newlines(now) => (Some(merged), Vec::new()),
        Some(_) => (None, Vec::new()),
        None => {
            let conflict = Conflict {
                id: 0,
                number,
                title: String::new(),
                field: "comment".into(),
                local: local.to_string(),
                remote: now.to_string(),
                base: base.to_string(),
                message: String::new(),
                kind: String::new(),
                retry: Some(Op::UpdateComment { number, id, body: local.to_string(), base: None, at: store::now() }),
            };
            (None, vec![conflict])
        }
    }
}

/// 設定ファイルの一部を書き換える。GitHub 側でも変えられていたら、リマインダー・保存した見方・ニックネームは両方の変更をまとめ、ほかは知らせる
async fn send_config(client: &GitHubClient, owner: &str, repo: &str, key: &str, json: &str, base: Option<&str>) -> Outcome {
    let kind = match config::kind(key) {
        Ok(kind) => kind,
        Err(e) => return Outcome::Failed(e),
    };
    let (content, sha) = match client.get_contents(owner, repo, kind.path).await {
        Ok((content, sha)) => (Some(content), Some(sha)),
        Err(e) if status_of(&e) == 404 => (None, None),
        Err(e) => return classify(e),
    };
    let remote_part = match config::read_part(kind, content.as_deref()) {
        Ok(part) => part,
        Err(e) => return Outcome::Failed(e),
    };
    let read_key = format!("config:{}", key);
    let mut json = json.to_string();
    if let Some(base) = base.filter(|base| !config::same_json(&remote_part, base)) {
        if ["reminders", "views", "nicknames"].contains(&key) {
            match config::merge(key, base, &json, &remote_part) {
                Some(merged) => json = merged,
                None => return Outcome::Failed(format!("{}の一覧を読めませんでした", kind.label)),
            }
        } else if !config::same_json(&remote_part, &json) {
            let conflict = Conflict {
                id: 0,
                number: 0,
                title: kind.label.to_string(),
                field: "config".into(),
                local: json.clone(),
                remote: remote_part.clone(),
                base: base.to_string(),
                message: String::new(),
                kind: key.to_string(),
                retry: Some(Op::SaveConfig { kind: key.to_string(), json: json.clone(), base: None, at: store::now() }),
            };
            return Outcome::Done(Done { conflicts: vec![conflict], reads: vec![(read_key, remote_part)], ..Default::default() });
        }
    }
    let yaml = match config::write_part(kind, content.as_deref(), &json) {
        Ok(yaml) => yaml,
        Err(e) => return Outcome::Failed(e),
    };
    // 書いたあとの内容（画面とやりとりする形）
    let written = config::read_part(kind, Some(&yaml)).unwrap_or(json);
    if config::same_json(&written, &remote_part) {
        return Outcome::Done(Done { reads: vec![(read_key, remote_part)], ..Default::default() });
    }
    match client.put_contents(owner, repo, kind.path, &yaml, kind.commit, sha).await {
        Ok(_) => Outcome::Done(Done { reads: vec![(read_key, written)], ..Default::default() }),
        Err(e) => classify(e),
    }
}

/// 日誌のノートを書き換える。GitHub 側でもノートが変えられていたら、行ごとにまとめ、まとめられなければ知らせる
async fn send_journal_notes(client: &GitHubClient, owner: &str, repo: &str, date: &str, notes: &str, base: Option<&str>) -> Outcome {
    let remote_md = match client.get_contents(owner, repo, &format!("journal/{}.md", date)).await {
        Ok((content, _)) => content,
        Err(e) if status_of(&e) == 404 => return Outcome::Failed(format!("{}の日誌が GitHub にありません", date)),
        Err(e) => return classify(e),
    };
    let read_key = format!("journal:{}", date);
    let remote_notes = generator::notes_of(&remote_md);
    let mut notes = notes.trim().to_string();
    if notes == remote_notes {
        return Outcome::Done(Done { reads: vec![(read_key, remote_md)], ..Default::default() });
    }
    if let Some(base) = base.filter(|base| base.trim() != remote_notes) {
        match merge_text(base.trim(), &notes, &remote_notes) {
            Some(merged) => notes = merged,
            None => {
                let conflict = Conflict {
                    id: 0,
                    number: 0,
                    title: format!("{} の日誌", date),
                    field: "journal".into(),
                    local: notes.clone(),
                    remote: remote_notes,
                    base: base.trim().to_string(),
                    message: String::new(),
                    kind: date.to_string(),
                    retry: Some(Op::SaveJournalNotes { date: date.to_string(), notes, base: None, at: store::now(), person: None }),
                };
                return Outcome::Done(Done { conflicts: vec![conflict], reads: vec![(read_key, remote_md)], ..Default::default() });
            }
        }
    }
    match generator::save_journal_notes(client, owner, repo, date, &notes).await {
        Ok(md) => Outcome::Done(Done { reads: vec![(read_key, md)], ..Default::default() }),
        Err(e) => classify(e),
    }
}

/// 人のノートを書き換える（4-43 #340）。GitHub 側でも変えられていたら、行ごとにまとめ、まとめられなければ知らせる
async fn send_person_notes(client: &GitHubClient, owner: &str, repo: &str, date: &str, person: &str, notes: &str, base: Option<&str>) -> Outcome {
    let path = match generator::person_notes_path(date, person) {
        Ok(path) => path,
        Err(e) => return Outcome::Failed(e),
    };
    let remote = match client.get_contents(owner, repo, &path).await {
        Ok((content, _)) => generator::tidy_notes(&content),
        Err(e) if status_of(&e) == 404 => String::new(),
        Err(e) => return classify(e),
    };
    let mut notes = generator::tidy_notes(notes);
    if notes == remote {
        return Outcome::Done(Done::default());
    }
    if let Some(base) = base.map(generator::tidy_notes).filter(|base| *base != remote) {
        match merge_text(&base, &notes, &remote) {
            Some(merged) => notes = merged,
            None => {
                let conflict = Conflict {
                    id: 0,
                    number: 0,
                    title: format!("{} の日誌のノート", date),
                    field: "journal".into(),
                    local: notes.clone(),
                    remote,
                    base,
                    message: String::new(),
                    kind: date.to_string(),
                    retry: Some(Op::SaveJournalNotes { date: date.to_string(), notes, base: None, at: store::now(), person: Some(person.to_string()) }),
                };
                return Outcome::Done(Done { conflicts: vec![conflict], ..Default::default() });
            }
        }
    }
    match generator::save_person_notes(client, owner, repo, date, person, &notes).await {
        Ok(_) => Outcome::Done(Done::default()),
        Err(e) => classify(e),
    }
}

/// 子にする・外すときの子の id（写しになければ GitHub から読む）。親か子が仮の番号のまま（作れなかった）なら送れない（#273）
async fn sub_issue_target(client: &GitHubClient, owner: &str, repo: &str, parent: i64, child: i64, known_id: Option<u64>) -> Result<u64, Outcome> {
    if parent < 0 || child < 0 {
        return Err(Outcome::Failed("GitHub に作れなかった Issue の親子です".into()));
    }
    if let Some(id) = known_id {
        return Ok(id);
    }
    match client.get_issue(owner, repo, child as u32).await {
        Ok(json) => parse(&json)["id"].as_u64().ok_or_else(|| Outcome::Failed(format!("{} の id が分かりません", super::issue_ref(child)))),
        Err(e) => Err(classify(e)),
    }
}

/// 送る。known_id は、子にする・外すときの子の id（写しから。なければ None）
async fn send(client: &GitHubClient, owner: &str, repo: &str, op: &Op, known_id: Option<u64>) -> Outcome {
    match op {
        Op::CreateIssue { temp, title, body, labels, milestone, assignees, .. } => {
            if milestone.is_some_and(|m| m < 0) {
                return Outcome::Failed("GitHub に作れなかったマイルストーンに入れる Issue です".into());
            }
            match client.create_issue(owner, repo, title, body, labels.clone(), milestone.map(|m| m as u32), assignees.clone()).await {
                Ok(json) => {
                    let issue = parse(&json);
                    let real = issue["number"].as_i64().unwrap_or(0);
                    Outcome::Done(Done { created: Some((*temp, real)), issue: Some(issue), notify: Some(real), ..Default::default() })
                }
                Err(e) => classify(e),
            }
        }
        Op::UpdateIssue { number, changes, base, .. } => {
            if *number < 0 {
                return Outcome::Failed("GitHub に作れなかった Issue への変更です".into());
            }
            let n = *number as u32;
            let remote = match client.get_issue(owner, repo, n).await {
                Ok(json) => parse(&json),
                Err(e) => return classify(e),
            };
            let (to_send, conflicts) = decide(*number, &remote, changes, base.as_ref());
            if to_send.is_empty() {
                return Outcome::Done(Done { issue: Some(remote), conflicts, ..Default::default() });
            }
            let Changes { title, body, state, labels, milestone, assignees, state_reason, duplicate_issue_id } = to_send;
            if milestone.is_some_and(|m| m < 0) {
                return Outcome::Failed("GitHub に作れなかったマイルストーンへの変更です".into());
            }
            let milestone = milestone.map(|m| m as u32);
            match client.update_issue(owner, repo, n, title, body, state, labels, milestone, assignees, state_reason, duplicate_issue_id).await {
                Ok(json) => Outcome::Done(Done { issue: Some(parse(&json)), conflicts, notify: Some(*number), ..Default::default() }),
                Err(e) => classify(e),
            }
        }
        Op::CreateComment { number, body, .. } => {
            if *number < 0 {
                return Outcome::Failed("GitHub に作れなかった Issue へのコメントです".into());
            }
            match client.create_comment(owner, repo, *number as u32, body).await {
                Ok(json) => Outcome::Done(Done { comment: Some((*number, parse(&json))), notify: Some(*number), ..Default::default() }),
                Err(e) => classify(e),
            }
        }
        Op::UpdateComment { number, id, body, base, .. } => {
            let remote = match client.get_comment(owner, repo, *id as u64).await {
                Ok(json) => parse(&json),
                Err(e) => return classify(e),
            };
            let (body, conflicts) = decide_comment(*number, *id, &remote, body, base.as_deref());
            let Some(body) = body else {
                return Outcome::Done(Done { edited_comment: Some((*number, remote)), conflicts, ..Default::default() });
            };
            match client.update_comment(owner, repo, *id as u64, &body).await {
                Ok(json) => Outcome::Done(Done { edited_comment: Some((*number, parse(&json))), ..Default::default() }),
                Err(e) => classify(e),
            }
        }
        Op::SaveConfig { kind, json, base, .. } => send_config(client, owner, repo, kind, json, base.as_deref()).await,
        Op::SaveJournalNotes { date, notes, base, person: Some(person), .. } => {
            send_person_notes(client, owner, repo, date, person, notes, base.as_deref()).await
        }
        Op::SaveJournalNotes { date, notes, base, person: None, .. } => {
            send_journal_notes(client, owner, repo, date, notes, base.as_deref()).await
        }
        // 4-45 #345 より前の版が並べた「日誌を作る」。チーム全体の日誌はもう作らないので、何もせずに済ませる
        Op::GenerateJournal { .. } => Outcome::Done(Done::default()),
        Op::CreateMilestone { temp, title, description, due_on, .. } => {
            match client.create_milestone(owner, repo, title, description, due_on.clone().filter(|d| !d.is_empty())).await {
                Ok(json) => {
                    let milestone = parse(&json);
                    let real = milestone["number"].as_i64().unwrap_or(0);
                    Outcome::Done(Done { created_milestone: Some((*temp, real)), milestone: Some(milestone), ..Default::default() })
                }
                Err(e) => classify(e),
            }
        }
        Op::UpdateMilestone { number, title, description, due_on, state, .. } => {
            if *number < 0 {
                return Outcome::Failed("GitHub に作れなかったマイルストーンへの変更です".into());
            }
            match client
                .update_milestone(owner, repo, *number as u32, title.clone(), description.clone(), due_on.clone(), state.clone())
                .await
            {
                Ok(json) => Outcome::Done(Done { milestone: Some(parse(&json)), ..Default::default() }),
                Err(e) => classify(e),
            }
        }
        Op::AddSubIssue { parent, child, replace_parent, .. } => {
            let id = match sub_issue_target(client, owner, repo, *parent, *child, known_id).await {
                Ok(id) => id,
                Err(outcome) => return outcome,
            };
            match client.add_sub_issue(owner, repo, *parent as u32, id, *replace_parent).await {
                Ok(_) => Outcome::Done(Done { sub_issue: Some((*parent, id as i64, true)), ..Default::default() }),
                Err(e) => classify(e),
            }
        }
        Op::RemoveSubIssue { parent, child, .. } => {
            let id = match sub_issue_target(client, owner, repo, *parent, *child, known_id).await {
                Ok(id) => id,
                Err(outcome) => return outcome,
            };
            match client.remove_sub_issue(owner, repo, *parent as u32, id).await {
                Ok(_) => Outcome::Done(Done { sub_issue: Some((*parent, id as i64, false)), ..Default::default() }),
                Err(e) => classify(e),
            }
        }
    }
}

fn describe(op: &Op) -> (String, String) {
    match op {
        Op::CreateIssue { title, .. } => (title.clone(), "Issue の作成".into()),
        Op::UpdateIssue { .. } => (String::new(), "Issue の変更".into()),
        Op::CreateComment { body, .. } => (String::new(), format!("コメント「{}」", body.chars().take(30).collect::<String>())),
        Op::UpdateComment { body, .. } => (String::new(), format!("コメントの編集「{}」", body.chars().take(30).collect::<String>())),
        Op::SaveConfig { kind, .. } => {
            let label = config::kind(kind).map(|k| k.label).unwrap_or("設定");
            (label.to_string(), format!("{}の保存", label))
        }
        Op::SaveJournalNotes { date, .. } => (format!("{} の日誌", date), "日誌のノートの保存".into()),
        Op::GenerateJournal { date, .. } => (format!("{} の日誌", date), "日誌の作成".into()),
        Op::CreateMilestone { title, .. } => (title.clone(), "マイルストーンの作成".into()),
        Op::UpdateMilestone { title, .. } => (title.clone().unwrap_or_default(), "マイルストーンの変更".into()),
        Op::AddSubIssue { parent, child, .. } => {
            (String::new(), format!("{} を {} の子にする操作", super::issue_ref(*child), super::issue_ref(*parent)))
        }
        Op::RemoveSubIssue { parent, child, .. } => {
            (String::new(), format!("{} を {} の子から外す操作", super::issue_ref(*child), super::issue_ref(*parent)))
        }
    }
}

fn failure(number: i64, title: String, message: String) -> Conflict {
    Conflict {
        id: 0,
        number,
        title,
        field: "error".into(),
        local: String::new(),
        remote: String::new(),
        base: String::new(),
        message,
        kind: String::new(),
        retry: None,
    }
}

/// 裏で送る（ほかの送信の途中なら、それが終わってから）
pub fn spawn_flush(app: Host, client: GitHubClient, owner: String, repo: String) {
    tauri::async_runtime::spawn(async move {
        let _ = flush(&app, &client, &owner, &repo).await;
    });
}

/// 送信待ちを前から順に送る。つながらない・GitHub が受け付けないときは、そこで止めて残りは待たせる
pub async fn flush(app: &Host, client: &GitHubClient, owner: &str, repo: &str) -> Result<SyncResult, String> {
    let _guard = SYNC_LOCK.lock().await;
    let mut result = SyncResult::default();
    loop {
        let snapshot = store::read_store(app, owner, repo);
        let Some(op) = snapshot.outbox.first().cloned() else { break };
        let known_id = match &op {
            Op::AddSubIssue { child, .. } | Op::RemoveSubIssue { child, .. } => store::issue_id(&snapshot, *child),
            _ => None,
        };
        let outcome = send(client, owner, repo, &op, known_id).await;
        super::set_offline(app, matches!(outcome, Outcome::Offline));
        match outcome {
            Outcome::Offline => {
                result.offline = true;
                break;
            }
            Outcome::Stop(message) => {
                result.stopped = Some(message);
                break;
            }
            Outcome::Done(Done { created, created_milestone, milestone, sub_issue, issue, comment, edited_comment, conflicts, reads, notify }) => {
                store::with_store(app, owner, repo, |s| {
                    // 送った 1 件を外す。送っているあいだに保存し直されていたら、新しい方を残す（#574）
                    let replaced = !store::take_sent(s, &op);
                    if replaced && conflicts.is_empty() {
                        store::rebase_on_sent(s, &op);
                    }
                    if let Some((temp, real)) = created {
                        store::remap(s, temp, real);
                        result.mapping.insert(temp.to_string(), real);
                    }
                    if let Some((temp, real)) = created_milestone {
                        store::remap_milestone(s, temp, real);
                    }
                    if let Some(m) = &milestone {
                        store::note_milestone(s, m);
                    }
                    if let Some((parent, id, linked)) = sub_issue {
                        store::note_sub_issue(s, parent, id, linked);
                    }
                    if let Some(issue) = &issue {
                        store::note_issue(s, issue);
                    }
                    if let Some((number, comment)) = &comment {
                        store::note_comment(s, *number, comment);
                    }
                    if let Some((number, comment)) = &edited_comment {
                        store::note_comment_edited(s, *number, comment);
                    }
                    for (key, value) in reads {
                        s.reads.insert(key, value);
                    }
                    // 保存し直されていたら、ぶつかったかは新しい方を送るときに見る
                    for c in conflicts.into_iter().filter(|_| !replaced) {
                        store::push_conflict(s, c);
                    }
                })?;
                result.sent += 1;
                if let Some((temp, real)) = created {
                    store::notify_created(app, owner, repo, temp, real);
                }
                // GitHub を書き換えられたら、お知らせを出す（送れたあとの番号で）
                if let (Some(number), Some(notice)) = (notify, op.notice()) {
                    super::deliver_notice(app, owner, repo, notice, number).await;
                }
            }
            Outcome::Failed(message) => {
                store::with_store(app, owner, repo, |s| {
                    // 送っているあいだに保存し直されていたら、新しい方を送ってみる（#574）
                    if !store::take_sent(s, &op) {
                        return;
                    }
                    let failed = op.clone();
                    let (title, what) = describe(&failed);
                    store::push_conflict(s, failure(failed.number(), title, format!("{}を送れませんでした: {}", what, message)));
                    // 作れなかった Issue への変更・コメント・親子も送れないので、一緒に外して知らせる
                    if let Op::CreateIssue { temp, .. } = failed {
                        let orphans: Vec<Op> = s.outbox.iter().filter(|o| o.refers_to(temp)).cloned().collect();
                        s.outbox.retain(|o| !o.refers_to(temp));
                        for orphan in orphans {
                            let (title, what) = describe(&orphan);
                            store::push_conflict(s, failure(temp, title, format!("{}を送れませんでした（Issue を作れなかったため）", what)));
                        }
                    }
                })?;
            }
        }
        store::notify_changed(app, owner, repo);
    }
    result.pending = store::read_store(app, owner, repo).outbox.len();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unchanged_fields_on_github_are_overwritten_and_changed_ones_are_kept_for_the_user() {
        let remote = json!({
            "title": "牛乳を買う（ほかの人が直した）",
            "state": "open",
            "body": "- [ ] 牛乳",
            "labels": [{ "name": "状態:未整理" }, { "name": "優先:高" }],
            "assignees": [],
            "milestone": null,
        });
        let base = Changes {
            title: Some("牛乳を買う".into()),
            state: Some("open".into()),
            labels: Some(vec!["状態:未整理".into()]),
            ..Default::default()
        };
        let changes = Changes {
            title: Some("牛乳を 2 本買う".into()),
            state: Some("closed".into()),
            labels: Some(vec!["状態:進行中".into()]),
            ..Default::default()
        };
        let (send, conflicts) = decide(5, &remote, &changes, Some(&base));
        assert_eq!(send.state.as_deref(), Some("closed"));
        assert!(same_set(send.labels.as_deref().unwrap(), &["優先:高".to_string(), "状態:進行中".to_string()]));
        assert_eq!(send.title, None);
        assert_eq!(conflicts.len(), 1);
        assert_eq!((conflicts[0].field.as_str(), conflicts[0].base.as_str()), ("title", "牛乳を買う"));
        // 「自分の変更で上書き」を選んだら、手元のタイトルを比べずに送る
        match &conflicts[0].retry {
            Some(Op::UpdateIssue { number: 5, changes, base: None, .. }) => assert_eq!(changes.title.as_deref(), Some("牛乳を 2 本買う")),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn bodies_edited_in_different_places_are_merged_before_sending() {
        let remote = json!({ "title": "t", "state": "open", "body": "目的\r\nメモ: 金曜まで", "labels": [], "assignees": [] });
        let base = Changes { body: Some("目的\r\nメモ".into()), ..Default::default() };
        let changes = Changes { body: Some("目的: 発表\nメモ".into()), ..Default::default() };
        let (send, conflicts) = decide(5, &remote, &changes, Some(&base));
        assert!(conflicts.is_empty());
        assert_eq!(send.body.as_deref(), Some("目的: 発表\nメモ: 金曜まで"));
    }

    // #567: コメントの編集。GitHub 側で変わっていなければそのまま送り、別の行の変更はまとめ、同じ行ならどちらを残すか聞く
    #[test]
    fn comment_edits_are_compared_with_github_before_sending() {
        let remote = |body: &str| json!({ "id": 7, "body": body });
        let (send, conflicts) = decide_comment(5, 7, &remote("届きまs"), "届きます", Some("届きまs"));
        assert_eq!((send.as_deref(), conflicts.len()), (Some("届きます"), 0));
        // 別の行
        let (send, conflicts) = decide_comment(5, 7, &remote("一\r\n二\r\n三！"), "一！\n二\n三", Some("一\n二\n三"));
        assert_eq!((send.as_deref(), conflicts.len()), (Some("一！\n二\n三！"), 0));
        // もう同じ文なら送らない
        assert!(matches!(decide_comment(5, 7, &remote("届きます"), "届きます", Some("届きまs")), (None, c) if c.is_empty()));
        // 同じ行
        let (send, conflicts) = decide_comment(5, 7, &remote("届きません"), "届きます", Some("届きまs"));
        assert_eq!((send, conflicts[0].field.as_str(), conflicts[0].remote.as_str()), (None, "comment", "届きません"));
        assert!(matches!(&conflicts[0].retry, Some(Op::UpdateComment { number: 5, id: 7, body, base: None, .. }) if body == "届きます"));
        // 「自分の変更で上書き」は比べない
        assert_eq!(decide_comment(5, 7, &remote("届きません"), "届きます", None).0.as_deref(), Some("届きます"));
    }

    #[test]
    fn the_close_reason_is_sent_with_the_state() {
        let issue = |state: &str| json!({ "title": "t", "state": state, "body": "", "labels": [], "assignees": [] });
        let base = Changes { state: Some("open".into()), ..Default::default() };
        let changes = Changes {
            state: Some("closed".into()),
            state_reason: Some("duplicate".into()),
            duplicate_issue_id: Some(99),
            ..Default::default()
        };
        let (send, _) = decide(5, &issue("open"), &changes, Some(&base));
        assert_eq!((send.state.as_deref(), send.state_reason.as_deref(), send.duplicate_issue_id), (Some("closed"), Some("duplicate"), Some(99)));
        // GitHub の側がもう閉じていれば、理由だけを送ることはしない
        let (send, _) = decide(5, &issue("closed"), &changes, Some(&base));
        assert!(send.is_empty());
    }

    // UT-37 の一部: 親か子が仮の番号のまま（作れなかった）なら、GitHub に聞かずに Failed で知らせる
    #[test]
    fn sub_issue_links_to_unsent_issues_fail() {
        let client = GitHubClient::new("t".to_string());
        let at = store::now();
        for op in [
            Op::AddSubIssue { parent: -1, child: 5, replace_parent: false, at: at.clone() },
            Op::RemoveSubIssue { parent: 5, child: -2, at: at.clone() },
        ] {
            let outcome = tauri::async_runtime::block_on(send(&client, "o", "r", &op, None));
            assert!(matches!(outcome, Outcome::Failed(ref m) if m.contains("親子")), "{:?}", op);
        }
    }

    // UT-37 の一部: 写しに子の id があれば、GitHub に聞かずにその id を使う（このクライアントは通信できなくてもよい）
    #[test]
    fn sub_issue_uses_the_id_from_the_copy() {
        let client = GitHubClient::new("t".to_string());
        let id = tauri::async_runtime::block_on(sub_issue_target(&client, "o", "r", 10, 12, Some(120)));
        assert!(matches!(id, Ok(120)));
    }

    #[test]
    fn only_network_errors_wait_and_auth_errors_stop() {
        assert!(matches!(classify("通信できませんでした: error sending request".into()), Outcome::Offline));
        assert!(matches!(classify("HTTP 401 Unauthorized: {}".into()), Outcome::Stop(_)));
        assert!(matches!(classify("HTTP 409 Conflict: {}".into()), Outcome::Stop(_)));
        assert!(matches!(classify("HTTP 404 Not Found: {}".into()), Outcome::Failed(_)));
    }
}
