//! 手元の写し（最後に GitHub から読んだ内容）と、送信待ちの列。リポジトリごとに、アプリのデータフォルダの JSON に保存する。
//! 画面に返す Issue は「最後に読んだ内容」に「送信待ちの変更」を重ねたもの（まだ送っていない変更には "_pending": true を付ける）
use super::config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;
use crate::host::Host;

/// ファイルの読み書きを 1 つずつにする
static STORE_LOCK: Mutex<()> = Mutex::new(());

/// 送信待ちの変更で書き換える項目（None は変えない）。milestone の 0 は「外す」、負の数は仮の番号のマイルストーン（#272）
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Changes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignees: Option<Vec<String>>,
    /// 閉じるときの理由（completed / not_planned / duplicate）。state を変えるときだけ使われる
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_reason: Option<String>,
    /// 重複として閉じるときの、元の Issue の id（番号ではない）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_issue_id: Option<u64>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        *self == Changes::default()
    }
}

/// 送れたあとに出す通知（Discord・OS）。message の「{issue}」は、送ったあとの Issue の番号（#12）にして、Issue へのリンクを付ける
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Notice {
    pub message: String,
    pub channels: Vec<String>,
    /// Discord に送るカードの中身（#586）。1.2 までに並べた通知にはないので、message を文のまま送る
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<crate::notify::card::NoticeCard>,
}

/// 送信待ちの 1 件。Issue の番号は、まだ GitHub に作っていない Issue なら仮の番号（-1, -2, …）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Op {
    CreateIssue {
        temp: i64,
        title: String,
        body: String,
        labels: Vec<String>,
        milestone: Option<i64>,
        assignees: Option<Vec<String>>,
        at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notice: Option<Notice>,
    },
    UpdateIssue {
        number: i64,
        changes: Changes,
        /// 変更する前の値。None なら GitHub の今の値と比べずに送る（「自分の変更で上書き」）
        base: Option<Changes>,
        at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notice: Option<Notice>,
    },
    CreateComment {
        number: i64,
        body: String,
        at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notice: Option<Notice>,
    },
    /// 自分のコメントを編集する（#567）。id は GitHub のコメントの番号（まだ送っていないコメントは編集できない）
    UpdateComment {
        number: i64,
        id: i64,
        body: String,
        /// 編集を始めたときの文。None なら GitHub の今の文と比べずに送る（「自分の変更で上書き」）
        base: Option<String>,
        at: String,
    },
    /// 設定ファイル（config/*.yaml）の一部を書き換える。kind は config::KINDS のどれか
    SaveConfig {
        #[serde(rename = "config")]
        kind: String,
        /// 新しい内容（画面とやりとりする JSON）
        json: String,
        /// 変える前の内容（最初に変えたときに見ていたもの）。None なら比べずに書く
        base: Option<String>,
        at: String,
    },
    /// 日誌のノートを書き換える。person があれば、その人のファイル（journal/日付/ログイン名.md。4-43 #340）。
    /// なければ、1.1 より前の形（journal/日付.md の「## ノート」）
    SaveJournalNotes {
        date: String,
        notes: String,
        base: Option<String>,
        at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        person: Option<String>,
    },
    /// 日誌を作る（4-45 #345 より前の版が、つながらなかった日の分を並べたもの。
    /// チーム全体の日誌はもう作らないので、送るときは何もせずに済ませる。前の写しを読めるように形は残す）
    GenerateJournal { date: String, at: String },
    /// マイルストーンを作る。仮の番号（-1, -2, …）は Issue の仮の番号とは別に数える（#272）
    CreateMilestone {
        temp: i64,
        title: String,
        description: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        due_on: Option<String>,
        at: String,
    },
    /// マイルストーンを変える・閉じる・開き直す（None は変えない。due_on の "" は期限を外す）
    UpdateMilestone {
        number: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        due_on: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<String>,
        at: String,
    },
    /// 子にする（#273）。親も子も Issue の番号（まだ GitHub にない Issue は仮の番号）。子の GitHub の id は送るときに引く。
    /// replace_parent なら、ほかの親から付け替える
    AddSubIssue { parent: i64, child: i64, replace_parent: bool, at: String },
    /// 子から外す（#273）
    RemoveSubIssue { parent: i64, child: i64, at: String },
}

impl Op {
    /// どの Issue への操作か（Issue の操作でなければ 0。親子の操作は子）
    pub fn number(&self) -> i64 {
        match self {
            Op::CreateIssue { temp, .. } => *temp,
            Op::UpdateIssue { number, .. } | Op::CreateComment { number, .. } | Op::UpdateComment { number, .. } => *number,
            Op::AddSubIssue { child, .. } | Op::RemoveSubIssue { child, .. } => *child,
            _ => 0,
        }
    }

    /// この Issue を使う操作か（親子の操作は、親も子も）
    pub fn refers_to(&self, n: i64) -> bool {
        match self {
            Op::AddSubIssue { parent, child, .. } | Op::RemoveSubIssue { parent, child, .. } => *parent == n || *child == n,
            _ => self.number() == n,
        }
    }

    pub fn notice(&self) -> Option<&Notice> {
        match self {
            Op::CreateIssue { notice, .. } | Op::UpdateIssue { notice, .. } | Op::CreateComment { notice, .. } => {
                notice.as_ref()
            }
            _ => None,
        }
    }
}

/// 送るときに GitHub 側の変更とぶつかった・送れなかったもの。使う人に見せて決めてもらう
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub id: u64,
    pub number: i64,
    pub title: String,
    /// "title" / "body" / "state" / "milestone" / "config" / "journal" / "comment" / "error"
    pub field: String,
    pub local: String,
    pub remote: String,
    /// 変える前の値（3 つを見比べられるように）
    #[serde(default)]
    pub base: String,
    pub message: String,
    /// config のときは設定の種類（routines など）、journal のときは日付
    #[serde(default)]
    pub kind: String,
    /// 「自分の変更で上書き」を選んだときに送り直す操作
    #[serde(default)]
    pub retry: Option<Op>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RepoStore {
    /// 最後に GitHub から読んだ内容（キー → JSON の文字列）
    #[serde(default)]
    pub reads: HashMap<String, String>,
    #[serde(default)]
    pub outbox: Vec<Op>,
    /// 最後に使った仮の番号（1, 2, … 実際の番号は -1, -2, …）
    #[serde(default)]
    pub next_temp: i64,
    #[serde(default)]
    pub conflicts: Vec<Conflict>,
    #[serde(default)]
    pub next_conflict: u64,
    /// GitHub に作れた Issue の、仮の番号 → 本当の番号（あとから仮の番号で届いた変更を直すため）
    #[serde(default)]
    pub created: HashMap<i64, i64>,
    /// 最後に使ったマイルストーンの仮の番号（#272）
    #[serde(default)]
    pub next_temp_milestone: i64,
    /// GitHub に作れたマイルストーンの、仮の番号 → 本当の番号
    #[serde(default)]
    pub created_milestones: HashMap<i64, i64>,
    /// 写しを読んだ時刻（キー → ISO 8601）。つながらないときに「いつ読んだものか」を出す（変更の履歴など。#274）
    #[serde(default)]
    pub read_at: HashMap<String, String>,
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// 写しの置き場。アプリはデータフォルダの offline のファイル、コマンドはプロセスの中だけ（終わると消える）
enum Place {
    File(PathBuf),
    Memory(String),
}

/// コマンドの写し（同じコマンドの中で、読んだあとに書くときの比べる元になる）
static MEMORY: Mutex<BTreeMap<String, RepoStore>> = Mutex::new(BTreeMap::new());

/// プロセスの中だけの写しに、送信待ちがあるか
pub fn has_memory_outbox() -> bool {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner()).values().any(|s| !s.outbox.is_empty())
}

fn place(app: &Host, name: String) -> Result<Place, String> {
    let Some(data) = app.data_dir()? else { return Ok(Place::Memory(name)) };
    let dir = data.join("offline");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(Place::File(dir.join(name)))
}

fn store_path(app: &Host, owner: &str, repo: &str) -> Result<Place, String> {
    let safe = |s: &str| -> String {
        s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
    };
    place(app, format!("{}__{}.json", safe(owner), safe(repo)))
}

/// リポジトリによらない写し（ログインしている人）
fn global_path(app: &Host) -> Result<Place, String> {
    place(app, "_global.json".to_string())
}

fn load(place: &Place) -> RepoStore {
    let path = match place {
        Place::File(path) => path,
        Place::Memory(name) => return MEMORY.lock().unwrap_or_else(|e| e.into_inner()).get(name).cloned().unwrap_or_default(),
    };
    let Ok(text) = std::fs::read_to_string(path) else { return RepoStore::default() };
    match serde_json::from_str(&text) {
        Ok(store) => store,
        Err(e) => {
            // 読めないファイルは消さずに残しておく（送信待ちがなくならないように）
            eprintln!("オフラインの写しを読めませんでした（{}）: {}", path.display(), e);
            let _ = std::fs::copy(path, path.with_extension(format!("broken-{}.json", chrono::Utc::now().timestamp())));
            RepoStore::default()
        }
    }
}

fn save(place: &Place, store: &RepoStore) -> Result<(), String> {
    let path = match place {
        Place::File(path) => path,
        Place::Memory(name) => {
            MEMORY.lock().unwrap_or_else(|e| e.into_inner()).insert(name.clone(), store.clone());
            return Ok(());
        }
    };
    let json = serde_json::to_string(store).map_err(|e| e.to_string())?;
    // 書いている途中で止まっても壊れないよう、別の名前で書いてから置き換える
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// 読むだけ
pub fn read_store(app: &Host, owner: &str, repo: &str) -> RepoStore {
    let _lock = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    store_path(app, owner, repo).map(|p| load(&p)).unwrap_or_default()
}

/// 読んで、書き換えて、保存する
pub fn with_store<R>(app: &Host, owner: &str, repo: &str, f: impl FnOnce(&mut RepoStore) -> R) -> Result<R, String> {
    let _lock = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = store_path(app, owner, repo)?;
    let mut store = load(&path);
    let result = f(&mut store);
    save(&path, &store)?;
    Ok(result)
}

/// 読めた内容を写す（前と同じなら書かない。大きな一覧を何度も書かないように）
pub fn remember(app: &Host, owner: &str, repo: &str, key: &str, value: &str) {
    if read_store(app, owner, repo).reads.get(key).map(|v| v.as_str()) == Some(value) {
        return;
    }
    let _ = with_store(app, owner, repo, |s| {
        s.reads.insert(key.to_string(), value.to_string());
    });
}

/// 読めた内容と、読んだ時刻を写す（#274）。中身が同じで、前に読んだのが 5 分以内なら書かない（大きな写しを何度も書かないように）
pub fn remember_at(app: &Host, owner: &str, repo: &str, key: &str, value: &str) {
    let now = chrono::Utc::now();
    if !needs_note(&read_store(app, owner, repo), key, value, now) {
        return;
    }
    let at = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let _ = with_store(app, owner, repo, |s| note_read(s, key, value, &at));
}

/// 写しを書き直すか（中身が変わった・読んだ時刻がない・前に読んでから 5 分より経った）
fn needs_note(store: &RepoStore, key: &str, value: &str, now: chrono::DateTime<chrono::Utc>) -> bool {
    if store.reads.get(key).map(|v| v.as_str()) != Some(value) {
        return true;
    }
    match store.read_at.get(key).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()) {
        Some(t) => now.signed_duration_since(t) > chrono::Duration::minutes(5),
        None => true,
    }
}

pub fn note_read(store: &mut RepoStore, key: &str, value: &str, at: &str) {
    store.reads.insert(key.to_string(), value.to_string());
    store.read_at.insert(key.to_string(), at.to_string());
}

/// 前に読んだ内容と、読んだ時刻（時刻を残していなかった前の写しは ""）
pub fn cached_read(store: &RepoStore, key: &str) -> Option<(String, String)> {
    let value = store.reads.get(key)?.clone();
    Some((value, store.read_at.get(key).cloned().unwrap_or_default()))
}

pub fn read_global(app: &Host, key: &str) -> Option<String> {
    let _lock = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load(&global_path(app).ok()?).reads.remove(key)
}

pub fn write_global(app: &Host, key: &str, value: &str) -> Result<(), String> {
    let _lock = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = global_path(app)?;
    let mut store = load(&path);
    if store.reads.get(key).map(|v| v.as_str()) == Some(value) {
        return Ok(());
    }
    store.reads.insert(key.to_string(), value.to_string());
    save(&path, &store)
}

/// 画面に「送信待ちが変わった」と知らせる
pub fn notify_changed(app: &Host, owner: &str, repo: &str) {
    app.emit("offline-changed", json!({ "owner": owner, "repo": repo }));
}

/// 仮の番号の Issue が GitHub に作られたと知らせる（開いている詳細の番号を直すため）
pub fn notify_created(app: &Host, owner: &str, repo: &str, temp: i64, real: i64) {
    app.emit("offline-changed", json!({ "owner": owner, "repo": repo, "created": { "temp": temp, "real": real } }));
}

// --- 手元の写しに重ねる ---

fn parse_list(store: &RepoStore, key: &str) -> Vec<Value> {
    store.reads.get(key).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default()
}

fn number_of(issue: &Value) -> Option<i64> {
    issue["number"].as_i64()
}

fn label_values(names: &[String], known: &[Value], current: &Value) -> Value {
    Value::Array(
        names
            .iter()
            .map(|name| {
                current
                    .as_array()
                    .and_then(|ls| ls.iter().find(|l| l["name"].as_str() == Some(name)).cloned())
                    .or_else(|| known.iter().find(|l| l["name"].as_str() == Some(name)).cloned())
                    .unwrap_or_else(|| json!({ "name": name, "color": "cccccc" }))
            })
            .collect(),
    )
}

fn milestone_value(number: i64, known: &[Value]) -> Value {
    if number == 0 {
        return Value::Null;
    }
    known
        .iter()
        .find(|m| m["number"].as_i64() == Some(number))
        .cloned()
        .unwrap_or_else(|| json!({ "number": number, "title": format!("#{}", number), "state": "open" }))
}

fn assignee_values(logins: &[String], current: &Value, people: &[Value]) -> Value {
    Value::Array(
        logins
            .iter()
            .map(|login| {
                current
                    .as_array()
                    .and_then(|as_| as_.iter().find(|a| a["login"].as_str() == Some(login)).cloned())
                    .or_else(|| people.iter().find(|p| p["login"].as_str() == Some(login)).cloned())
                    .unwrap_or_else(|| json!({ "login": login, "avatar_url": "" }))
            })
            .collect(),
    )
}

/// 重ねるときに使う、名前から中身を引くための一覧
struct Known {
    labels: Vec<Value>,
    milestones: Vec<Value>,
    people: Vec<Value>,
}

fn apply_changes(issue: &mut Value, changes: &Changes, known: &Known) {
    if let Some(t) = &changes.title {
        issue["title"] = json!(t);
    }
    if let Some(b) = &changes.body {
        issue["body"] = json!(b);
    }
    if let Some(s) = &changes.state {
        issue["state"] = json!(s);
    }
    if let Some(ls) = &changes.labels {
        issue["labels"] = label_values(ls, &known.labels, &issue["labels"]);
    }
    if let Some(m) = changes.milestone {
        issue["milestone"] = milestone_value(m, &known.milestones);
    }
    if let Some(a) = &changes.assignees {
        issue["assignees"] = assignee_values(a, &issue["assignees"], &known.people);
    }
}

fn apply_op(open: &mut Vec<Value>, closed: &mut Vec<Value>, op: &Op, known: &Known) {
    match op {
        Op::CreateIssue { temp, title, body, labels: names, milestone, assignees, at, .. } => {
            let issue = json!({
                "number": temp,
                "title": title,
                "body": body,
                "state": "open",
                "labels": label_values(names, &known.labels, &Value::Null),
                "milestone": milestone_value(milestone.unwrap_or(0), &known.milestones),
                "assignees": assignee_values(assignees.as_deref().unwrap_or(&[]), &Value::Null, &known.people),
                "comments": 0,
                "created_at": at,
                "updated_at": at,
                "_pending": true,
            });
            open.insert(0, issue);
        }
        Op::UpdateIssue { number, changes, at, .. } => {
            let (mut issue, was_open, index) = if let Some(i) = open.iter().position(|x| number_of(x) == Some(*number)) {
                (open.remove(i), true, i)
            } else if let Some(i) = closed.iter().position(|x| number_of(x) == Some(*number)) {
                (closed.remove(i), false, i)
            } else {
                return;
            };
            apply_changes(&mut issue, changes, known);
            issue["updated_at"] = json!(at);
            issue["_pending"] = json!(true);
            let is_open = issue["state"].as_str() != Some("closed");
            // 閉じた日時（タスク画面の分析で、閉じた数を週ごとに数える）
            if was_open && !is_open {
                issue["closed_at"] = json!(at);
            } else if !was_open && is_open {
                issue["closed_at"] = Value::Null;
            }
            match (was_open, is_open) {
                (true, true) => open.insert(index.min(open.len()), issue),
                (false, false) => closed.insert(index.min(closed.len()), issue),
                (_, true) => open.insert(0, issue),
                (_, false) => closed.insert(0, issue),
            }
        }
        Op::CreateComment { number, .. } => {
            if let Some(issue) = open.iter_mut().chain(closed.iter_mut()).find(|x| number_of(x) == Some(*number)) {
                issue["comments"] = json!(issue["comments"].as_u64().unwrap_or(0) + 1);
                issue["_pending"] = json!(true);
            }
        }
        Op::UpdateComment { number, .. } => {
            if let Some(issue) = open.iter_mut().chain(closed.iter_mut()).find(|x| number_of(x) == Some(*number)) {
                issue["_pending"] = json!(true);
            }
        }
        Op::AddSubIssue { parent, child, .. } => link_in_view(open, closed, *parent, *child, true),
        Op::RemoveSubIssue { parent, child, .. } => link_in_view(open, closed, *parent, *child, false),
        _ => {}
    }
}

/// 一覧の Issue の API の頭（`https://api.github.com/repos/o/r`）。どれかの Issue の repository_url から
fn repository_url(open: &[Value], closed: &[Value]) -> Option<String> {
    open.iter().chain(closed.iter()).find_map(|x| x["repository_url"].as_str().map(String::from))
}

/// 親の Issue の番号（parent_issue_url の最後。このリポジトリの Issue のときだけ。仮の番号の親は -1 など）
fn parent_number(issue: &Value, repo_url: Option<&str>) -> Option<i64> {
    let url = issue["parent_issue_url"].as_str()?;
    let (head, n) = url.rsplit_once("/issues/")?;
    if repo_url.is_some_and(|r| r != head) {
        return None;
    }
    n.parse().ok()
}

/// 送信待ちの「子にする」「子から外す」を一覧に重ねる（親の子の数と、子の親。#273）。子は番号で探す
fn link_in_view(open: &mut [Value], closed: &mut [Value], parent: i64, child: i64, linked: bool) {
    let repo_url = repository_url(open, closed);
    let Some(found) = open.iter().chain(closed.iter()).find(|x| number_of(x) == Some(child)) else { return };
    let done = (found["state"].as_str() == Some("closed")) as i64;
    let old = parent_number(found, repo_url.as_deref());
    let mut edit = |n: i64, f: &dyn Fn(&mut Value)| {
        for x in open.iter_mut().chain(closed.iter_mut()).filter(|x| number_of(x) == Some(n)) {
            f(x);
        }
    };
    if !linked {
        // この親の子のときだけ外す
        if old == Some(parent) {
            edit(parent, &|x| adjust_summary(x, -1, -done));
            edit(child, &|x| {
                x["parent_issue_url"] = Value::Null;
                x["_pending"] = json!(true);
            });
        }
        return;
    }
    if old == Some(parent) {
        return;
    }
    if let Some(o) = old {
        // ほかの親から付け替えた
        edit(o, &|x| adjust_summary(x, -1, -done));
    }
    edit(parent, &|x| adjust_summary(x, 1, done));
    let url = repo_url.map(|r| format!("{}/issues/{}", r, parent));
    edit(child, &|x| {
        x["parent_issue_url"] = url.clone().map_or(Value::Null, Value::String);
        x["_pending"] = json!(true);
    });
}

/// サブイシューの一覧（前に読んだもの base）に、送信待ちの付ける・外すを重ねる（#273）。
/// 子の中身も、送信待ちの変更を重ねたものにする（つながらないあいだに閉じた子は、閉じたと出る）
pub fn sub_issues_view(store: &RepoStore, parent: i64, base: Vec<Value>) -> Vec<Value> {
    let (open, closed) = issues_view(store);
    let issue = |n: i64| open.iter().chain(closed.iter()).find(|x| number_of(x) == Some(n)).cloned();
    let mut list: Vec<Value> = base.into_iter().map(|c| number_of(&c).and_then(issue).unwrap_or(c)).collect();
    for op in &store.outbox {
        match op {
            Op::AddSubIssue { parent: p, child, .. } if *p == parent => {
                if !list.iter().any(|x| number_of(x) == Some(*child)) {
                    if let Some(mut c) = issue(*child) {
                        c["_pending"] = json!(true);
                        list.push(c);
                    }
                }
            }
            // ほかの親へ付け替えた・この親から外した
            Op::AddSubIssue { child, .. } => list.retain(|x| number_of(x) != Some(*child)),
            Op::RemoveSubIssue { parent: p, child, .. } if *p == parent => list.retain(|x| number_of(x) != Some(*child)),
            _ => {}
        }
    }
    list
}

/// 一覧の中で、親がこの Issue のもの（サブイシューの一覧を前に読んでいないとき、つながらないあいだに使う。#273）
pub fn children_in_view(store: &RepoStore, parent: i64) -> Vec<Value> {
    let (open, closed) = issues_view(store);
    let repo_url = repository_url(&open, &closed);
    open.into_iter().chain(closed).filter(|x| parent_number(x, repo_url.as_deref()) == Some(parent)).collect()
}

/// Issue の GitHub の id（写しから。子にする・外すを送るとき。#273）
pub fn issue_id(store: &RepoStore, number: i64) -> Option<u64> {
    ["issues:open", "issues:closed"]
        .iter()
        .flat_map(|key| parse_list(store, key))
        .find(|x| number_of(x) == Some(number))
        .and_then(|x| x["id"].as_u64())
}

/// 最後に読んだ Issue に、送信待ちの変更を重ねたもの（開いている・閉じた）
pub fn issues_view(store: &RepoStore) -> (Vec<Value>, Vec<Value>) {
    let mut open = parse_list(store, "issues:open");
    let mut closed = parse_list(store, "issues:closed");
    let known = Known {
        labels: parse_list(store, "labels"),
        // 送信待ちで作ったマイルストーンも、名前を引けるように
        milestones: milestones_view(store),
        people: parse_list(store, "collaborators"),
    };
    for op in &store.outbox {
        apply_op(&mut open, &mut closed, op, &known);
    }
    (open, closed)
}

/// 最後に読んだ（開いている）マイルストーンに、送信待ちの作る・変える・閉じるを重ねたもの（#272）。
/// 閉じたものは一覧から外す（GitHub から読む一覧も、開いているものだけのため）
pub fn milestones_view(store: &RepoStore) -> Vec<Value> {
    milestone_views(store).0
}

/// 開いている・閉じたマイルストーン（最後に読んだもの）に、送信待ちを重ねたもの。
/// 「閉じる」「開き直す」は、2 つの一覧の間を動かす（閉じたものも、マイルストーンの画面の段に CLEAR で出すため。7-15 #439）
pub fn milestone_views(store: &RepoStore) -> (Vec<Value>, Vec<Value>) {
    let mut list = parse_list(store, "milestones");
    let mut closed = parse_list(store, "closed_milestones");
    for op in &store.outbox {
        match op {
            Op::CreateMilestone { temp, title, description, due_on, at } => list.push(json!({
                "number": temp,
                "title": title,
                "description": description,
                "due_on": due_on.clone().filter(|d| !d.is_empty()),
                "state": "open",
                "open_issues": 0,
                "closed_issues": 0,
                "created_at": at,
                "updated_at": at,
                "closed_at": null,
                "_pending": true,
            })),
            Op::UpdateMilestone { number, title, description, due_on, state, at } => {
                let in_open = list.iter().position(|m| m["number"].as_i64() == Some(*number));
                let in_closed = closed.iter().position(|m| m["number"].as_i64() == Some(*number));
                let m = match (in_open, in_closed) {
                    (Some(i), _) => &mut list[i],
                    (None, Some(i)) => &mut closed[i],
                    (None, None) => continue,
                };
                if let Some(t) = title {
                    m["title"] = json!(t);
                }
                if let Some(d) = description {
                    m["description"] = json!(d);
                }
                if let Some(d) = due_on {
                    m["due_on"] = if d.is_empty() { Value::Null } else { json!(d) };
                }
                m["updated_at"] = json!(at);
                m["_pending"] = json!(true);
                match (state.as_deref(), in_open, in_closed) {
                    (Some("closed"), Some(i), _) => {
                        let mut m = list.remove(i);
                        m["state"] = json!("closed");
                        m["closed_at"] = json!(at);
                        closed.push(m);
                    }
                    (Some("open"), None, Some(i)) => {
                        let mut m = closed.remove(i);
                        m["state"] = json!("open");
                        m["closed_at"] = Value::Null;
                        list.push(m);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    (list, closed)
}

/// Issue のコメントに、送信待ちのコメントと編集を重ねたもの
pub fn comments_view(store: &RepoStore, number: i64, user: &Value) -> Vec<Value> {
    let mut comments = parse_list(store, &format!("comments:{}", number));
    let login = user["login"].as_str().unwrap_or("");
    let avatar = user["avatar_url"].as_str().unwrap_or("");
    for (i, op) in store.outbox.iter().enumerate() {
        if let Op::UpdateComment { id, body, at, .. } = op {
            if let Some(c) = comments.iter_mut().find(|c| c["id"].as_i64() == Some(*id)) {
                c["body"] = json!(body);
                c["updated_at"] = json!(at);
                c["_pending"] = json!(true);
            }
        }
        if let Op::CreateComment { number: n, body, at, .. } = op {
            if *n == number {
                comments.push(json!({
                    "id": -(i as i64) - 1,
                    "body": body,
                    "user": { "login": login, "avatar_url": avatar },
                    "created_at": at,
                    "updated_at": at,
                    "_pending": true,
                }));
            }
        }
    }
    comments
}

/// 送信待ちの設定の書き換え（あれば、画面にはこれを見せる）
pub fn pending_config(store: &RepoStore, key: &str) -> Option<String> {
    store.outbox.iter().rev().find_map(|op| match op {
        Op::SaveConfig { kind, json, .. } if kind == key => Some(json.clone()),
        _ => None,
    })
}

/// まだ送っていない、その人のノート（4-43 #340）
pub fn pending_person_notes(store: &RepoStore, date: &str, person: &str) -> Option<String> {
    store.outbox.iter().rev().find_map(|op| match op {
        Op::SaveJournalNotes { date: d, notes, person: Some(p), .. } if d == date && p == person => Some(notes.clone()),
        _ => None,
    })
}

/// まだ送っていない、その日の人のノート（人ごとに新しいもの）
pub fn pending_people_notes(store: &RepoStore, date: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for op in store.outbox.iter().rev() {
        if let Op::SaveJournalNotes { date: d, notes, person: Some(p), .. } = op {
            if d == date && !found.iter().any(|(q, _)| q == p) {
                found.push((p.clone(), notes.clone()));
            }
        }
    }
    found
}

/// まだ送っていない人のノートの、日と人（日と人ごとに新しいもの。日誌のカレンダーの 📓。4-45 #345）
pub fn pending_notes_days(store: &RepoStore) -> Vec<(String, String, String)> {
    let mut found: Vec<(String, String, String)> = Vec::new();
    for op in store.outbox.iter().rev() {
        if let Op::SaveJournalNotes { date, notes, person: Some(p), .. } = op {
            if !found.iter().any(|(d, q, _)| d == date && q == p) {
                found.push((date.clone(), p.clone(), notes.clone()));
            }
        }
    }
    found
}

fn find_issue(store: &RepoStore, number: i64) -> Option<Value> {
    let (open, closed) = issues_view(store);
    open.into_iter().chain(closed).find(|i| number_of(i) == Some(number))
}

/// 送信待ちの 1 件を、画面に並べる形にしたもの
#[derive(Debug, Serialize)]
pub struct PendingItem {
    /// "issue" / "config" / "journal"
    pub kind: &'static str,
    pub number: i64,
    pub title: String,
    /// 何をするか（「作る」「閉じる」「ラベル・本文を変える」「コメントする」など）
    pub action: String,
    pub at: String,
}

fn describe_changes(changes: &Changes) -> String {
    let mut fields = Vec::new();
    for (changed, name) in [
        (changes.title.is_some(), "タイトル"),
        (changes.body.is_some(), "本文"),
        (changes.labels.is_some(), "ラベル"),
        (changes.milestone.is_some(), "マイルストーン"),
        (changes.assignees.is_some(), "担当者"),
    ] {
        if changed {
            fields.push(name);
        }
    }
    let mut actions = Vec::new();
    if !fields.is_empty() {
        actions.push(format!("{}を変える", fields.join("・")));
    }
    match changes.state.as_deref() {
        Some("closed") => actions.push("閉じる".to_string()),
        Some(_) => actions.push("開き直す".to_string()),
        None => {}
    }
    actions.join("、")
}

pub fn pending_items(store: &RepoStore) -> Vec<PendingItem> {
    let (open, closed) = issues_view(store);
    let title_of = |n: i64| -> String {
        open.iter()
            .chain(closed.iter())
            .find(|i| number_of(i) == Some(n))
            .and_then(|i| i["title"].as_str())
            .unwrap_or("")
            .to_string()
    };
    let item = |kind, number, title: String, action: &str, at: &String| PendingItem {
        kind,
        number,
        title,
        action: action.to_string(),
        at: at.clone(),
    };
    store
        .outbox
        .iter()
        .map(|op| match op {
            Op::CreateIssue { temp, title, at, .. } => item("issue", *temp, title.clone(), "作る", at),
            Op::UpdateIssue { number, changes, at, .. } => {
                item("issue", *number, title_of(*number), &describe_changes(changes), at)
            }
            Op::CreateComment { number, at, .. } => item("issue", *number, title_of(*number), "コメントする", at),
            Op::UpdateComment { number, at, .. } => item("issue", *number, title_of(*number), "コメントを編集する", at),
            Op::SaveConfig { kind, at, .. } => {
                let label = config::kind(kind).map(|k| k.label).unwrap_or("設定");
                item("config", 0, label.to_string(), "保存する", at)
            }
            Op::SaveJournalNotes { date, at, .. } => item("journal", 0, format!("{} の日誌", date), "ノートを保存する", at),
            Op::GenerateJournal { date, at } => item("journal", 0, format!("{} の日誌", date), "作る", at),
            Op::CreateMilestone { title, at, .. } => item("milestone", 0, title.clone(), "作る", at),
            Op::UpdateMilestone { number, title, state, at, .. } => {
                let name = title.clone().unwrap_or_else(|| milestone_title(store, *number));
                let action = match state.as_deref() {
                    Some("closed") => "閉じる",
                    Some(_) => "開き直す",
                    None => "変える",
                };
                item("milestone", 0, name, action, at)
            }
            Op::AddSubIssue { parent, child, at, .. } => {
                item("issue", *child, title_of(*child), &format!("{} の子にする", super::issue_ref(*parent)), at)
            }
            Op::RemoveSubIssue { parent, child, at } => {
                item("issue", *child, title_of(*child), &format!("{} の子から外す", super::issue_ref(*parent)), at)
            }
        })
        .collect()
}

/// マイルストーンの名前（写しと、送信待ちの作る・名前を変えるのうち、いちばん新しいもの。わからなければ番号）。
/// 写しは、開いているものと閉じたものの両方から引く（閉じていたものを開き直す行も名前で出す。7-16 #441）
fn milestone_title(store: &RepoStore, number: i64) -> String {
    let mut name = ["milestones", "closed_milestones"]
        .iter()
        .flat_map(|key| parse_list(store, key))
        .find(|m| m["number"].as_i64() == Some(number))
        .and_then(|m| m["title"].as_str().map(String::from));
    for op in &store.outbox {
        match op {
            Op::CreateMilestone { temp, title, .. } if *temp == number => name = Some(title.clone()),
            Op::UpdateMilestone { number: n, title: Some(title), .. } if *n == number => name = Some(title.clone()),
            _ => {}
        }
    }
    name.unwrap_or_else(|| format!("#{}", number))
}

/// 仮の番号のマイルストーンがもう GitHub に作られていれば、本当の番号にする（#272）
pub fn real_milestone(store: &RepoStore, number: i64) -> i64 {
    if number < 0 {
        store.created_milestones.get(&number).copied().unwrap_or(number)
    } else {
        number
    }
}

/// 仮の番号の Issue がもう GitHub に作られていれば、本当の番号にする
pub fn real_number(store: &RepoStore, number: i64) -> i64 {
    if number < 0 {
        store.created.get(&number).copied().unwrap_or(number)
    } else {
        number
    }
}

// --- 送信待ちに並べる ---

/// 変えようとしている項目の、今の値（あとで GitHub の値と比べるため）
fn base_of(issue: &Value, changes: &Changes) -> Changes {
    let names = |key: &str, field: &str| -> Vec<String> {
        issue[key]
            .as_array()
            .map(|xs| xs.iter().filter_map(|x| x[field].as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default()
    };
    Changes {
        title: changes.title.as_ref().map(|_| issue["title"].as_str().unwrap_or("").to_string()),
        body: changes.body.as_ref().map(|_| issue["body"].as_str().unwrap_or("").to_string()),
        state: changes.state.as_ref().map(|_| issue["state"].as_str().unwrap_or("open").to_string()),
        labels: changes.labels.as_ref().map(|_| names("labels", "name")),
        milestone: changes.milestone.map(|_| issue["milestone"]["number"].as_i64().unwrap_or(0)),
        assignees: changes.assignees.as_ref().map(|_| names("assignees", "login")),
        ..Default::default()
    }
}

/// Issue を作る（仮の番号を付ける）。画面に返す Issue を返す
pub fn enqueue_create(
    store: &mut RepoStore,
    title: String,
    body: String,
    labels: Vec<String>,
    milestone: Option<i64>,
    assignees: Option<Vec<String>>,
    notice: Option<Notice>,
) -> Value {
    store.next_temp += 1;
    let temp = -store.next_temp;
    store.outbox.push(Op::CreateIssue { temp, title, body, labels, milestone, assignees, at: now(), notice });
    find_issue(store, temp).unwrap_or(Value::Null)
}

/// Issue を変える。画面に返す Issue（変えたあと）を返す
pub fn enqueue_update(store: &mut RepoStore, number: i64, changes: Changes, notice: Option<Notice>) -> Value {
    let base = find_issue(store, number).map(|issue| base_of(&issue, &changes));
    store.outbox.push(Op::UpdateIssue { number, changes, base, at: now(), notice });
    find_issue(store, number).unwrap_or_else(|| json!({ "number": number, "_pending": true }))
}

/// コメントする。画面に返すコメントを返す
pub fn enqueue_comment(store: &mut RepoStore, number: i64, body: String, user: &Value, notice: Option<Notice>) -> Value {
    store.outbox.push(Op::CreateComment { number, body, at: now(), notice });
    comments_view(store, number, user).pop().unwrap_or(Value::Null)
}

/// コメントの編集を並べる（#567）。base は編集を始めたときの文（なければ、今見えている文）。画面に返すコメント（編集したあと）を返す。
/// 同じコメントの前の編集は外さない（外すと、送っている途中の 1 件が入れ替わる）。前から順に送れば、後の編集が残る
pub fn enqueue_comment_edit(store: &mut RepoStore, number: i64, id: i64, body: String, base: Option<String>, user: &Value) -> Value {
    let find = |s: &RepoStore| comments_view(s, number, user).into_iter().find(|c| c["id"].as_i64() == Some(id));
    let base = base.or_else(|| find(store).and_then(|c| c["body"].as_str().map(String::from)));
    store.outbox.push(Op::UpdateComment { number, id, body: body.clone(), base, at: now() });
    find(store).unwrap_or_else(|| json!({ "id": id, "body": body, "user": user, "_pending": true }))
}

/// 設定の書き換えを並べる。同じ設定の前の書き換えは外し（最後のものだけを送る）、変える前の内容は最初のものを使う。
/// 前のものを外して後ろに並べるのは、リマインダーが、先に並んでいる Issue の作成より後に送られるようにするため
pub fn enqueue_config(store: &mut RepoStore, key: &str, json: String, base: Option<String>) {
    let seen = base.clone();
    let mut json = json;
    let mut base = base.or_else(|| store.reads.get(&format!("config:{}", key)).cloned());
    store.outbox.retain(|op| match op {
        Op::SaveConfig { kind, base: earlier, json: waiting, .. } if kind == key => {
            // 並んでいる変更を知らずに変えたとき（コマンドとアプリの両方で変えた）は、その分も残す（7-40）
            if let Some(seen) = seen.as_deref().filter(|s| !config::same_json(s, waiting)) {
                json = config::merge(key, seen, &json, waiting).unwrap_or_else(|| json.clone());
            }
            base = earlier.clone();
            false
        }
        _ => true,
    });
    store.outbox.push(Op::SaveConfig { kind: key.to_string(), json, base, at: now() });
}

/// 日誌のノートの書き換えを並べる（同じ日・同じ人の前の書き換えは外す）。base_now は今見えているノート
pub fn enqueue_journal_notes(store: &mut RepoStore, date: &str, person: Option<&str>, notes: String, base_now: Option<String>) {
    let mut base = base_now;
    store.outbox.retain(|op| match op {
        Op::SaveJournalNotes { date: d, base: earlier, person: p, .. } if d == date && p.as_deref() == person => {
            base = earlier.clone();
            false
        }
        _ => true,
    });
    store.outbox.push(Op::SaveJournalNotes { date: date.to_string(), notes, base, at: now(), person: person.map(String::from) });
}

/// マイルストーンを作る（仮の番号を付ける。#272）。画面に返すマイルストーンを返す
pub fn enqueue_create_milestone(store: &mut RepoStore, title: String, description: String, due_on: Option<String>) -> Value {
    store.next_temp_milestone += 1;
    let temp = -store.next_temp_milestone;
    store.outbox.push(Op::CreateMilestone { temp, title, description, due_on, at: now() });
    milestones_view(store).into_iter().find(|m| m["number"].as_i64() == Some(temp)).unwrap_or(Value::Null)
}

/// マイルストーンを変える・閉じる・開き直す（#272）。画面に返すマイルストーン（閉じたなら閉じた形）を返す
pub fn enqueue_update_milestone(
    store: &mut RepoStore,
    number: i64,
    title: Option<String>,
    description: Option<String>,
    due_on: Option<String>,
    state: Option<String>,
) -> Value {
    let number = real_milestone(store, number);
    let before = milestones_view(store).into_iter().find(|m| m["number"].as_i64() == Some(number));
    let closing = state.as_deref() == Some("closed");
    store.outbox.push(Op::UpdateMilestone { number, title, description, due_on, state: state.clone(), at: now() });
    let after = milestones_view(store).into_iter().find(|m| m["number"].as_i64() == Some(number));
    match (after, before) {
        (Some(m), _) => m,
        (None, Some(mut m)) if closing => {
            m["state"] = json!("closed");
            m["closed_at"] = json!(now());
            m["_pending"] = json!(true);
            m
        }
        _ => json!({ "number": number, "state": state.unwrap_or_else(|| "open".into()), "_pending": true }),
    }
}

/// 子にする・子から外すを送信待ちに並べる（#273）。重ねたあとの子を返す（画面は _pending で「未送信」を出す）
pub fn enqueue_sub_issue(store: &mut RepoStore, parent: i64, child: i64, linked: bool, replace_parent: bool) -> Value {
    let at = now();
    store.outbox.push(if linked {
        Op::AddSubIssue { parent, child, replace_parent, at }
    } else {
        Op::RemoveSubIssue { parent, child, at }
    });
    let mut view = find_issue(store, child).unwrap_or_else(|| json!({ "number": child }));
    view["_pending"] = json!(true);
    view
}

// --- GitHub に送れたとき、手元の写しも新しくする ---

/// 作った・変えた Issue を、手元の写しに入れる（開いている・閉じたの入れ替えも）
pub fn note_issue(store: &mut RepoStore, issue: &Value) {
    let Some(number) = number_of(issue) else { return };
    let is_open = issue["state"].as_str() != Some("closed");
    for (key, keep) in [("issues:open", is_open), ("issues:closed", !is_open)] {
        // まだ一度も読んでいない一覧は作らない（読んだときに正しい内容が入る）
        let Some(raw) = store.reads.get(key) else { continue };
        let mut list: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
        let at = list.iter().position(|x| number_of(x) == Some(number));
        match (at, keep) {
            (Some(i), true) => list[i] = issue.clone(),
            (Some(i), false) => {
                list.remove(i);
            }
            (None, true) => list.insert(0, issue.clone()),
            (None, false) => {}
        }
        store.reads.insert(key.to_string(), serde_json::to_string(&list).unwrap_or_default());
    }
}

/// 読み直しで使う since: 写しの Issue（開いている・閉じた）のいちばん新しい updated_at（GitHub の時刻なので、この PC の時計のずれに左右されない）。
/// どちらかの一覧をまだ読んでいなければ None（全部読む。#269）
pub fn latest_updated(store: &RepoStore) -> Option<String> {
    if !store.reads.contains_key("issues:open") || !store.reads.contains_key("issues:closed") {
        return None;
    }
    ["issues:open", "issues:closed"]
        .iter()
        .flat_map(|key| parse_list(store, key))
        .filter_map(|issue| issue["updated_at"].as_str().map(String::from))
        .max()
}

/// 読み直した Issue（since より後に変わったもの）を、写しに入れる（開いている・閉じたの入れ替えも。#269）
pub fn note_refreshed(store: &mut RepoStore, issues: &[Value]) {
    for issue in issues {
        note_issue(store, issue);
    }
}

/// 送れたコメントを、手元の写しに入れる
pub fn note_comment(store: &mut RepoStore, number: i64, comment: &Value) {
    let key = format!("comments:{}", number);
    if let Some(raw) = store.reads.get(&key) {
        let mut list: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
        list.push(comment.clone());
        store.reads.insert(key, serde_json::to_string(&list).unwrap_or_default());
    }
    for key in ["issues:open", "issues:closed"] {
        let Some(raw) = store.reads.get(key) else { continue };
        let mut list: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
        if let Some(issue) = list.iter_mut().find(|x| number_of(x) == Some(number)) {
            issue["comments"] = json!(issue["comments"].as_u64().unwrap_or(0) + 1);
            store.reads.insert(key.to_string(), serde_json::to_string(&list).unwrap_or_default());
        }
    }
}

/// 編集したコメントを、手元の写しに入れる（件数は変えない。#567）
pub fn note_comment_edited(store: &mut RepoStore, number: i64, comment: &Value) {
    let key = format!("comments:{}", number);
    let Some(raw) = store.reads.get(&key) else { return };
    let mut list: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
    if let Some(c) = list.iter_mut().find(|c| c["id"].is_i64() && c["id"] == comment["id"]) {
        *c = comment.clone();
        store.reads.insert(key, serde_json::to_string(&list).unwrap_or_default());
    }
}

// --- サブイシュー（親子） ---

/// 手元の写しの Issue（開いている・閉じた）のうち、pred に合うものを書き換える
fn edit_issues(store: &mut RepoStore, pred: impl Fn(&Value) -> bool, mut f: impl FnMut(&mut Value)) {
    for key in ["issues:open", "issues:closed"] {
        let Some(raw) = store.reads.get(key) else { continue };
        let mut list: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
        let mut changed = false;
        for issue in list.iter_mut().filter(|x| pred(x)) {
            f(issue);
            changed = true;
        }
        if changed {
            store.reads.insert(key.to_string(), serde_json::to_string(&list).unwrap_or_default());
        }
    }
}

fn find_issue_where(store: &RepoStore, pred: impl Fn(&Value) -> bool) -> Option<Value> {
    ["issues:open", "issues:closed"].iter().flat_map(|key| parse_list(store, key)).find(|x| pred(x))
}

/// 子の数（total）と、そのうち閉じた数（completed）を増やす・減らす
fn adjust_summary(issue: &mut Value, total: i64, completed: i64) {
    let s = &issue["sub_issues_summary"];
    let t = (s["total"].as_i64().unwrap_or(0) + total).max(0);
    let c = (s["completed"].as_i64().unwrap_or(0) + completed).clamp(0, t);
    let percent = if t > 0 { (c * 100 + t / 2) / t } else { 0 };
    issue["sub_issues_summary"] = json!({ "total": t, "completed": c, "percent_completed": percent });
}

/// サブイシューをつないだ（linked）・外したことを、手元の写しに入れる（親の「子の数」と、子の「親」）。
/// 子は id で探す（GitHub の API が id で指すため）。次に GitHub から読めば、GitHub の内容に置き換わる
pub fn note_sub_issue(store: &mut RepoStore, parent: i64, child_id: i64, linked: bool) {
    let child = find_issue_where(store, |x| x["id"].as_i64() == Some(child_id));
    let done = child.as_ref().map_or(0, |c| (c["state"].as_str() == Some("closed")) as i64);
    let old_parent = child.as_ref().and_then(|c| c["parent_issue_url"].as_str().map(String::from));
    let is_child = |x: &Value| x["id"].as_i64() == Some(child_id);
    let is_parent = |x: &Value| number_of(x) == Some(parent);
    if !linked {
        edit_issues(store, is_parent, |x| adjust_summary(x, -1, -done));
        edit_issues(store, is_child, |x| x["parent_issue_url"] = Value::Null);
        return;
    }
    // 親の API の URL（子の parent_issue_url と同じ形）
    let parent_url = find_issue_where(store, is_parent)
        .and_then(|p| p["url"].as_str().map(String::from))
        .or_else(|| child.as_ref().and_then(|c| c["repository_url"].as_str()).map(|r| format!("{}/issues/{}", r, parent)));
    if old_parent.is_some() && old_parent == parent_url {
        return;
    }
    if let Some(old) = &old_parent {
        // ほかの親から付け替えた
        edit_issues(store, |x| x["url"].as_str() == Some(old.as_str()), |x| adjust_summary(x, -1, -done));
    }
    edit_issues(store, is_parent, |x| adjust_summary(x, 1, done));
    edit_issues(store, is_child, |x| x["parent_issue_url"] = parent_url.clone().map_or(Value::Null, Value::String));
}

/// 文章の中の、仮の番号への参照（#-1）を本当の番号（#66）に直す（#-10 のような別の番号は直さない）
pub fn rewrite_refs(text: &str, temp: i64, real: i64) -> String {
    let pattern = format!("#{}", temp);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(&pattern) {
        let after = &rest[i + pattern.len()..];
        out.push_str(&rest[..i]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str(&pattern);
        } else {
            out.push_str(&format!("#{}", real));
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// 文章の中の、もう GitHub に作られた仮の番号への参照を、本当の番号に直す（直接送る本文に使う。6-20 #395）
pub fn rewrite_known_refs(store: &RepoStore, text: &str) -> String {
    let mut out = text.to_string();
    for (temp, real) in &store.created {
        out = rewrite_refs(&out, *temp, *real);
    }
    out
}

/// リマインダーの一覧（JSON）の、仮の番号を本当の番号に直す
fn rewrite_reminders(json: &str, temp: i64, real: i64) -> String {
    let Ok(mut list) = serde_json::from_str::<Vec<Value>>(json) else { return json.to_string() };
    for reminder in list.iter_mut() {
        if reminder["issue_number"].as_i64() == Some(temp) {
            reminder["issue_number"] = json!(real);
        }
    }
    serde_json::to_string(&list).unwrap_or_else(|_| json.to_string())
}

/// 仮の番号の Issue が GitHub に作られたら、残りの送信待ちの番号と、本文・コメント・リマインダーの中の参照を本当の番号にする
pub fn remap(store: &mut RepoStore, temp: i64, real: i64) {
    store.created.insert(temp, real);
    for op in store.outbox.iter_mut() {
        match op {
            Op::CreateIssue { body, .. } => *body = rewrite_refs(body, temp, real),
            Op::UpdateIssue { number, changes, base, .. } => {
                if *number == temp {
                    *number = real;
                }
                if let Some(body) = changes.body.as_mut() {
                    *body = rewrite_refs(body, temp, real);
                }
                if let Some(body) = base.as_mut().and_then(|b| b.body.as_mut()) {
                    *body = rewrite_refs(body, temp, real);
                }
            }
            Op::CreateComment { number, body, .. } => {
                if *number == temp {
                    *number = real;
                }
                *body = rewrite_refs(body, temp, real);
            }
            Op::UpdateComment { body, .. } => *body = rewrite_refs(body, temp, real),
            Op::SaveConfig { kind, json, .. } if kind == "reminders" => *json = rewrite_reminders(json, temp, real),
            Op::AddSubIssue { parent, child, .. } | Op::RemoveSubIssue { parent, child, .. } => {
                if *parent == temp {
                    *parent = real;
                }
                if *child == temp {
                    *child = real;
                }
            }
            _ => {}
        }
    }
}

/// 仮の番号のマイルストーンが GitHub に作られたら、残りの送信待ちの番号を本当の番号にする（#272）
pub fn remap_milestone(store: &mut RepoStore, temp: i64, real: i64) {
    store.created_milestones.insert(temp, real);
    let fix = |m: &mut Option<i64>| {
        if *m == Some(temp) {
            *m = Some(real);
        }
    };
    for op in store.outbox.iter_mut() {
        match op {
            Op::CreateIssue { milestone, .. } => fix(milestone),
            Op::UpdateIssue { changes, base, .. } => {
                fix(&mut changes.milestone);
                if let Some(b) = base.as_mut() {
                    fix(&mut b.milestone);
                }
            }
            Op::UpdateMilestone { number, .. } if *number == temp => *number = real,
            _ => {}
        }
    }
}

/// 作った・変えたマイルストーンを、手元の写し（開いているものの一覧）に入れる。閉じたものは外す（#272）
pub fn note_milestone(store: &mut RepoStore, milestone: &Value) {
    let Some(number) = milestone["number"].as_i64() else { return };
    let open = milestone["state"].as_str() != Some("closed");
    // 開いている一覧と閉じた一覧の両方を直す（閉じた・開き直したものを、もう一方へ移す。7-15 #439）
    for (key, keep) in [("milestones", open), ("closed_milestones", !open)] {
        // まだ一度も読んでいない一覧は作らない（読んだときに正しい内容が入る）
        let Some(raw) = store.reads.get(key) else { continue };
        let mut list: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
        let at = list.iter().position(|m| m["number"].as_i64() == Some(number));
        match (at, keep) {
            (Some(i), true) => list[i] = milestone.clone(),
            (Some(i), false) => {
                list.remove(i);
            }
            (None, true) => list.push(milestone.clone()),
            (None, false) => {}
        }
        store.reads.insert(key.to_string(), serde_json::to_string(&list).unwrap_or_default());
    }
}

/// 送り終わった 1 件（sent）を送信待ちから外す。送っているあいだに、同じ設定・同じ日のノートが保存し直されていたら、
/// 送った 1 件はもう並んでいない（enqueue_config・enqueue_journal_notes が外す）ので、何も外さずに false を返す（#574）
pub fn take_sent(store: &mut RepoStore, sent: &Op) -> bool {
    let Some(i) = store.outbox.iter().position(|op| op == sent) else { return false };
    store.outbox.remove(i);
    true
}

/// 送っているあいだに保存し直されたものの、比べる元を、送れた内容にする（自分の前の保存と、ぶつかったことにしない。#574）
pub fn rebase_on_sent(store: &mut RepoStore, sent: &Op) {
    for op in store.outbox.iter_mut() {
        match (op, sent) {
            (Op::SaveConfig { kind, base, .. }, Op::SaveConfig { kind: k, json, .. }) if kind == k => *base = Some(json.clone()),
            (Op::SaveJournalNotes { date, person, base, .. }, Op::SaveJournalNotes { date: d, person: p, notes, .. }) if date == d && person == p => {
                *base = Some(notes.clone())
            }
            _ => {}
        }
    }
}

pub fn push_conflict(store: &mut RepoStore, mut conflict: Conflict) {
    store.next_conflict += 1;
    conflict.id = store.next_conflict;
    // コメントのように、題名を知らずに送ったものは、手元の写しから
    if conflict.title.is_empty() && conflict.number != 0 {
        conflict.title = find_issue(store, conflict.number).and_then(|i| i["title"].as_str().map(String::from)).unwrap_or_default();
    }
    store.conflicts.push(conflict);
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-94（6-20 #395）: もう作られた仮の番号への参照だけを直す（#-10 は -1 と取り違えない・まだのものはそのまま）
    #[test]
    fn known_temporary_references_are_rewritten() {
        let mut store = RepoStore::default();
        store.created.insert(-1, 41);
        let body = "本文\n<!-- related:#12,#-1,#-10,#-2 -->";
        assert_eq!(rewrite_known_refs(&store, body), "本文\n<!-- related:#12,#41,#-10,#-2 -->");
        assert_eq!(rewrite_known_refs(&RepoStore::default(), body), body);
    }

    // UT-38: 読んだ時刻（read_at）が入る。写しから返すときに、その時刻を返す
    #[test]
    fn reads_remember_when_they_were_read() {
        let mut store = RepoStore::default();
        let at = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&chrono::Utc);
        assert!(needs_note(&store, "timeline:5", "[]", at("2026-10-07T05:00:00Z")));
        note_read(&mut store, "timeline:5", "[]", "2026-10-07T05:00:00Z");
        assert_eq!(cached_read(&store, "timeline:5"), Some(("[]".to_string(), "2026-10-07T05:00:00Z".to_string())));
        // 中身が同じで 5 分以内なら書き直さない。中身が変わった・5 分より経ったら書き直す
        assert!(!needs_note(&store, "timeline:5", "[]", at("2026-10-07T05:04:00Z")));
        assert!(needs_note(&store, "timeline:5", "[1]", at("2026-10-07T05:04:00Z")));
        assert!(needs_note(&store, "timeline:5", "[]", at("2026-10-07T05:06:00Z")));
        // 時刻を残していなかった前の写しは ""
        store.reads.insert("timeline:6".into(), "[]".into());
        assert_eq!(cached_read(&store, "timeline:6").map(|(_, t)| t), Some(String::new()));
        assert_eq!(cached_read(&store, "timeline:7"), None);
    }

    // 4-43 #340: 人のノートの送信待ちは、日と人ごとに 1 つ（いちばん前の base を残す）。1.1 より前の形（人なし）とは分ける
    #[test]
    fn person_notes_are_queued_per_day_and_person() {
        let mut store = RepoStore::default();
        enqueue_journal_notes(&mut store, "2026-12-16", Some("taro"), "一回目".into(), Some("前".into()));
        enqueue_journal_notes(&mut store, "2026-12-16", Some("taro"), "二回目".into(), Some("一回目".into()));
        enqueue_journal_notes(&mut store, "2026-12-16", Some("hana"), "はな".into(), Some(String::new()));
        enqueue_journal_notes(&mut store, "2026-12-16", None, "古い形".into(), None);
        assert_eq!(store.outbox.len(), 3);
        assert!(matches!(&store.outbox[0], Op::SaveJournalNotes { notes, base: Some(b), person: Some(p), .. } if notes == "二回目" && b == "前" && p == "taro"));
        assert_eq!(pending_person_notes(&store, "2026-12-16", "taro").as_deref(), Some("二回目"));
        assert_eq!(pending_person_notes(&store, "2026-12-17", "taro"), None);
        // UT-75（4-45 #345）: 📓 の日に足すのは、人のノートだけ
        let mut days = pending_notes_days(&store);
        days.sort();
        assert_eq!(days.iter().map(|(d, p, n)| format!("{} {} {}", d, p, n)).collect::<Vec<_>>(), vec!["2026-12-16 hana はな", "2026-12-16 taro 二回目"]);
        // ぶつかったものを並べ直したときなど、同じ日と人が 2 つ並んでも新しいほうだけ。日が違えば別に出す
        for notes in ["古い", "新しい"] {
            store.outbox.push(Op::SaveJournalNotes { date: "2026-12-17".into(), notes: notes.into(), base: None, at: now(), person: Some("taro".into()) });
        }
        let mut days = pending_notes_days(&store);
        days.sort();
        assert_eq!(
            days.iter().map(|(d, p, n)| format!("{} {} {}", d, p, n)).collect::<Vec<_>>(),
            vec!["2026-12-16 hana はな", "2026-12-16 taro 二回目", "2026-12-17 taro 新しい"]
        );
        let mut people = pending_people_notes(&store, "2026-12-16");
        people.sort();
        assert_eq!(people, vec![("hana".to_string(), "はな".to_string()), ("taro".to_string(), "二回目".to_string())]);
        // 前の版で並べた送信待ち（person がない）も読める
        let old: Op = serde_json::from_value(json!({ "kind": "save_journal_notes", "date": "2026-12-15", "notes": "x", "base": null, "at": "t" })).unwrap();
        assert!(matches!(old, Op::SaveJournalNotes { person: None, .. }));
        assert!(!serde_json::to_string(&old).unwrap().contains("person"));
    }

    fn store_with(open: Value) -> RepoStore {
        let mut store = RepoStore::default();
        store.reads.insert("issues:open".into(), open.to_string());
        store.reads.insert("issues:closed".into(), "[]".into());
        store.reads.insert("labels".into(), json!([{ "name": "状態:進行中", "color": "0075ca" }]).to_string());
        store
    }

    #[test]
    fn pending_changes_are_shown_on_top_of_the_last_read() {
        let mut store = store_with(json!([{ "number": 5, "title": "牛乳", "state": "open", "labels": [], "comments": 0 }]));
        let created = enqueue_create(&mut store, "パン".into(), "".into(), vec!["状態:進行中".into()], None, None, None);
        assert_eq!(created["number"], json!(-1));
        assert_eq!(created["labels"][0]["color"], json!("0075ca"));
        enqueue_update(&mut store, 5, Changes { state: Some("closed".into()), ..Default::default() }, None);
        let (open, closed) = issues_view(&store);
        assert_eq!(open.iter().map(|i| i["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![-1]);
        assert_eq!(closed[0]["number"], json!(5));
        assert_eq!(closed[0]["_pending"], json!(true));
        assert!(closed[0]["closed_at"].is_string());
        // 変える前の状態を覚えておく（送るときに GitHub の状態と比べる）
        match &store.outbox[1] {
            Op::UpdateIssue { base: Some(base), .. } => assert_eq!(base.state.as_deref(), Some("open")),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn linking_sub_issues_updates_the_counts_and_the_parent() {
        let url = |n: i64| format!("https://api.github.com/repos/o/r/issues/{}", n);
        let issue = |n: i64, id: i64| json!({ "number": n, "id": id, "url": url(n), "state": "open", "labels": [], "parent_issue_url": null });
        let mut store = store_with(json!([issue(45, 450), issue(46, 460), issue(47, 470)]));
        store.reads.insert(
            "issues:closed".into(),
            json!([{ "number": 48, "id": 480, "url": url(48), "state": "closed", "labels": [], "parent_issue_url": null }]).to_string(),
        );
        let get = |s: &RepoStore, n: i64| find_issue_where(s, |x| number_of(x) == Some(n)).unwrap();
        let summary = |s: &RepoStore, n: i64| {
            let v = get(s, n);
            (v["sub_issues_summary"]["total"].as_i64().unwrap_or(0), v["sub_issues_summary"]["completed"].as_i64().unwrap_or(0))
        };

        // 開いている子と、閉じた子をつなぐ
        note_sub_issue(&mut store, 45, 460, true);
        note_sub_issue(&mut store, 45, 480, true);
        assert_eq!(summary(&store, 45), (2, 1));
        assert_eq!(get(&store, 46)["parent_issue_url"], json!(url(45)));
        assert_eq!(get(&store, 48)["parent_issue_url"], json!(url(45)));
        // 同じ親に二度つないでも、数は増えない
        note_sub_issue(&mut store, 45, 460, true);
        assert_eq!(summary(&store, 45), (2, 1));
        // ほかの親（#47）に付け替えると、前の親の数が減る
        note_sub_issue(&mut store, 47, 480, true);
        assert_eq!((summary(&store, 45), summary(&store, 47)), ((1, 0), (1, 1)));
        assert_eq!(get(&store, 48)["parent_issue_url"], json!(url(47)));
        // 外すと、親の数が減り、子の親がなくなる
        note_sub_issue(&mut store, 45, 460, false);
        assert_eq!(summary(&store, 45), (0, 0));
        assert_eq!(get(&store, 46)["parent_issue_url"], Value::Null);
    }

    #[test]
    fn temporary_numbers_are_replaced_after_creation() {
        let mut store = store_with(json!([]));
        enqueue_create(&mut store, "パン".into(), "".into(), vec![], None, None, None);
        enqueue_comment(&mut store, -1, "買った".into(), &json!({ "login": "y0zrin" }), None);
        store.outbox.remove(0);
        remap(&mut store, -1, 66);
        assert_eq!(store.outbox[0].number(), 66);
        // 作られたあとに仮の番号で届いた変更も、本当の番号に直せる（保存して読み直しても）
        let saved: RepoStore = serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
        assert_eq!(real_number(&saved, -1), 66);
    }

    #[test]
    fn references_in_bodies_and_reminders_follow_the_real_number() {
        let mut store = store_with(json!([]));
        enqueue_create(&mut store, "設計".into(), "".into(), vec![], None, None, None);
        enqueue_create(&mut store, "実装".into(), "#-1 のあと\n<!-- depends:#-1,#-10 -->".into(), vec![], None, None, None);
        enqueue_config(&mut store, "reminders", r#"[{"issue_number":-1,"title":"設計","datetime":"2026-10-01T09:00","channels":["os"]}]"#.into(), None);
        store.outbox.remove(0);
        remap(&mut store, -1, 66);
        match &store.outbox[0] {
            Op::CreateIssue { body, .. } => assert_eq!(body, "#66 のあと\n<!-- depends:#66,#-10 -->"),
            other => panic!("{:?}", other),
        }
        assert!(pending_config(&store, "reminders").unwrap().contains(r#""issue_number":66"#));
    }

    #[test]
    fn only_the_latest_setting_is_sent_and_it_goes_to_the_end() {
        let mut store = store_with(json!([]));
        store.reads.insert("config:routines".into(), "[]".into());
        enqueue_config(&mut store, "routines", r#"[{"name":"A"}]"#.into(), None);
        enqueue_create(&mut store, "パン".into(), "".into(), vec![], None, None, None);
        enqueue_config(&mut store, "routines", r#"[{"name":"B"}]"#.into(), None);
        assert_eq!(store.outbox.len(), 2);
        match &store.outbox[1] {
            // 変える前の内容は、最初に変えたときのもの
            Op::SaveConfig { json, base, .. } => {
                assert_eq!(json, r#"[{"name":"B"}]"#);
                assert_eq!(base.as_deref(), Some("[]"));
            }
            other => panic!("{:?}", other),
        }
    }

    // つながらない間に登録したニックネーム（#267）: 最後の 1 つだけを送り、その間にほかの人が登録した分は残る
    #[test]
    fn a_waiting_nickname_is_sent_last_and_keeps_the_others() {
        let mut store = store_with(json!([]));
        let empty = "{}".to_string();
        store.reads.insert("config:nicknames".into(), empty.clone());
        let first = config::with_mine("nicknames", &empty, "sato-taro", "たろう").unwrap();
        enqueue_config(&mut store, "nicknames", first.clone(), Some(empty.clone()));
        let second = config::with_mine("nicknames", &first, "sato-taro", "さとう").unwrap();
        enqueue_config(&mut store, "nicknames", second, Some(first));
        assert_eq!(pending_config(&store, "nicknames").unwrap(), r#"{"sato-taro":"さとう"}"#);
        assert_eq!(store.outbox.len(), 1);
        let Some(Op::SaveConfig { json, base, .. }) = store.outbox.pop() else { panic!() };
        assert_eq!(base.as_deref(), Some("{}"));
        let remote = r#"{"suzuki-hana":"はな"}"#;
        assert_eq!(config::merge("nicknames", &base.unwrap(), &json, remote).unwrap(), r#"{"sato-taro":"さとう","suzuki-hana":"はな"}"#);
    }

    // UT-162: 送信待ちに並んだ変更を知らずに、もう一方が変えても、どちらの分も残る（7-40）
    #[test]
    fn a_waiting_setting_keeps_what_the_other_side_changed() {
        let mut store = store_with(json!([]));
        store.reads.insert("config:routines".into(), r#"[{"name":"A"}]"#.into());
        let a = Some(r#"[{"name":"A"}]"#.to_string());
        enqueue_config(&mut store, "routines", r#"[{"name":"A"},{"name":"app"}]"#.into(), a.clone());
        enqueue_config(&mut store, "routines", r#"[{"name":"A"},{"name":"cli"}]"#.into(), a.clone());
        // 並んでいる一覧を見て変えたときは、そのまま（外したものは戻らない）
        assert_eq!(pending_config(&store, "routines").unwrap(), r#"[{"name":"A"},{"name":"app"},{"name":"cli"}]"#);
        let seen = pending_config(&store, "routines");
        enqueue_config(&mut store, "routines", r#"[{"name":"cli"}]"#.into(), seen);
        assert_eq!(pending_config(&store, "routines").unwrap(), r#"[{"name":"cli"}]"#);
        // 同じものを両方で書き換えたら、あとのほうの 1 つにする（7-43）
        enqueue_config(&mut store, "routines", r#"[{"name":"cli","n":1}]"#.into(), Some(r#"[{"name":"cli"}]"#.into()));
        enqueue_config(&mut store, "routines", r#"[{"name":"cli","n":2}]"#.into(), Some(r#"[{"name":"cli"}]"#.into()));
        assert_eq!(pending_config(&store, "routines").unwrap(), r#"[{"n":2,"name":"cli"}]"#);
        match store.outbox.last() {
            Some(Op::SaveConfig { base, .. }) => assert_eq!(base, &a),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn refreshing_uses_the_newest_github_time_and_moves_issues_between_lists() {
        // UT-31・UT-32（#269）
        let mut store = store_with(json!([
            { "number": 1, "title": "牛乳", "state": "open", "labels": [], "updated_at": "2026-10-07T01:00:00Z" },
            { "number": 2, "title": "パン", "state": "open", "labels": [], "updated_at": "2026-10-07T03:00:00Z" },
        ]));
        assert_eq!(latest_updated(&store).as_deref(), Some("2026-10-07T03:00:00Z"));
        // まだ読んでいない一覧があれば、全部読む
        assert_eq!(latest_updated(&RepoStore::default()), None);
        let mut half = RepoStore::default();
        half.reads.insert("issues:open".into(), json!([{ "number": 1, "state": "open", "updated_at": "2026-10-07T01:00:00Z" }]).to_string());
        assert_eq!(latest_updated(&half), None);
        // 閉じた一覧のほうが新しければ、そちらの時刻
        half.reads.insert("issues:closed".into(), json!([{ "number": 2, "state": "closed", "updated_at": "2026-10-07T09:00:00Z" }]).to_string());
        assert_eq!(latest_updated(&half).as_deref(), Some("2026-10-07T09:00:00Z"));

        // 自分の送信待ち（#2 のタイトル）
        enqueue_update(&mut store, 2, Changes { title: Some("食パン".into()), ..Default::default() }, None);
        // 仲間が #1 を閉じ、#3 を作った
        note_refreshed(
            &mut store,
            &[
                json!({ "number": 1, "title": "牛乳", "state": "closed", "labels": [{ "name": "状態:完了" }], "updated_at": "2026-10-07T04:00:00Z" }),
                json!({ "number": 3, "title": "卵", "state": "open", "labels": [], "updated_at": "2026-10-07T04:01:00Z" }),
            ],
        );
        let (open, closed) = issues_view(&store);
        let numbers = |list: &Vec<Value>| list.iter().map(|i| i["number"].as_i64().unwrap()).collect::<Vec<_>>();
        assert_eq!(numbers(&open), vec![3, 2]);
        assert_eq!(numbers(&closed), vec![1]);
        assert_eq!(closed[0]["labels"][0]["name"], json!("状態:完了"));
        // 送信待ちの変更は、読み直したあとも上に重なっている
        assert_eq!(open[1]["title"], json!("食パン"));
        assert_eq!(open[1]["_pending"], json!(true));
        assert_eq!(latest_updated(&store).as_deref(), Some("2026-10-07T04:01:00Z"));

        // 仲間が #1 を開き直した → 開いている一覧へ戻る。送信待ちの変更は重なったまま
        note_refreshed(&mut store, &[json!({ "number": 1, "title": "牛乳", "state": "open", "labels": [], "updated_at": "2026-10-07T05:00:00Z" })]);
        let (open, closed) = issues_view(&store);
        let mut shown = numbers(&open);
        shown.sort();
        assert_eq!(shown, vec![1, 2, 3]);
        assert!(closed.is_empty());
        assert_eq!(open.iter().find(|i| i["number"] == json!(2)).unwrap()["title"], json!("食パン"));
    }

    // #567: コメントの編集は、同じコメントに重ねる（件数は変えない）。2 回続けて編集しても、前の編集は外さずに順に並べる
    #[test]
    fn comment_edits_are_laid_over_the_comments_in_order() {
        let mut store = store_with(json!([{ "number": 5, "title": "牛乳", "state": "open", "labels": [], "comments": 2 }]));
        let me = json!({ "login": "y0zrin" });
        let big = 5_000_000_001_i64;
        store.reads.insert("comments:5".into(), json!([{ "id": big, "body": "届きまs", "user": me, "created_at": "a" }, { "id": 2, "body": "b", "user": { "login": "x" } }]).to_string());
        let shown = enqueue_comment_edit(&mut store, 5, big, "届きます".into(), Some("届きまs".into()), &me);
        assert_eq!((shown["body"].as_str(), shown["_pending"].as_bool(), shown["created_at"].as_str()), (Some("届きます"), Some(true), Some("a")));
        // 編集を始めたときの文が分からなければ、今見えている文（前の編集のあと）と比べる
        enqueue_comment_edit(&mut store, 5, big, "届きます！".into(), None, &me);
        assert_eq!(store.outbox.len(), 2);
        assert!(matches!(&store.outbox[1], Op::UpdateComment { base: Some(b), .. } if b == "届きます"));
        let view = comments_view(&store, 5, &me);
        assert_eq!((view.len(), view[0]["body"].as_str(), view[1]["_pending"].as_bool()), (2, Some("届きます！"), None));
        let (open, _) = issues_view(&store);
        assert_eq!((open[0]["comments"].as_u64(), open[0]["_pending"].as_bool()), (Some(2), Some(true)));
        assert_eq!(pending_items(&store)[0].action, "コメントを編集する");
        assert_eq!(store.outbox[0].number(), 5);

        // 送れたら、写しの同じコメントだけを入れ替える
        store.outbox.clear();
        note_comment_edited(&mut store, 5, &json!({ "id": big, "body": "届きます！", "user": me }));
        note_comment_edited(&mut store, 5, &json!({ "id": 99, "body": "ない" }));
        let view = comments_view(&store, 5, &me);
        assert_eq!((view.len(), view[0]["body"].as_str(), view[1]["body"].as_str()), (2, Some("届きます！"), Some("b")));
        assert_eq!(issues_view(&store).0[0]["comments"].as_u64(), Some(2));

        // 送信待ちの形で保存して、読み戻せる
        let op = Op::UpdateComment { number: 5, id: big, body: "a".into(), base: None, at: "t".into() };
        let back: Op = serde_json::from_str(&serde_json::to_string(&op).unwrap()).unwrap();
        assert!(matches!(back, Op::UpdateComment { id, base: None, .. } if id == big));
    }

    // #574: 送っているあいだに同じ設定・ノートを保存し直しても、後の保存とほかの変更が残り、比べる元は送れた内容になる
    #[test]
    fn saving_again_while_sending_keeps_the_newer_one() {
        let mut store = store_with(json!([{ "number": 5, "title": "牛乳", "state": "open", "labels": [], "comments": 0 }]));
        let me = json!({ "login": "y0zrin" });
        enqueue_journal_notes(&mut store, "2026-12-25", Some("y0zrin"), "朝".into(), Some("".into()));
        enqueue_config(&mut store, "routines", "[1]".into(), Some("[]".into()));
        enqueue_comment(&mut store, 5, "買った".into(), &me, None);

        // 入れ替わっていなければ、その 1 件だけを外す
        let sending = store.outbox[0].clone();
        let mut still = store.clone();
        assert!(take_sent(&mut still, &sending));
        assert_eq!(still.outbox.len(), 2);
        assert!(!take_sent(&mut still, &sending));

        // 送っているあいだに書き足した
        enqueue_journal_notes(&mut store, "2026-12-25", Some("y0zrin"), "朝と昼".into(), Some("朝".into()));
        enqueue_journal_notes(&mut store, "2026-12-24", Some("y0zrin"), "前の日".into(), Some("a".into()));
        assert!(!take_sent(&mut store, &sending));
        rebase_on_sent(&mut store, &sending);
        assert_eq!(store.outbox.len(), 4);
        let notes: Vec<(String, Option<String>)> = store
            .outbox
            .iter()
            .filter_map(|op| match op {
                Op::SaveJournalNotes { notes, base, .. } => Some((notes.clone(), base.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(notes, [("朝と昼".to_string(), Some("朝".to_string())), ("前の日".to_string(), Some("a".to_string()))]);

        // 設定も同じ
        let sending = store.outbox[0].clone();
        assert!(matches!(&sending, Op::SaveConfig { .. }));
        enqueue_config(&mut store, "routines", "[1,2]".into(), Some("[1]".into()));
        assert!(!take_sent(&mut store, &sending));
        rebase_on_sent(&mut store, &sending);
        assert!(matches!(store.outbox.last(), Some(Op::SaveConfig { json, base: Some(b), .. }) if json == "[1,2]" && b == "[1]"));
        assert!(store.outbox.iter().any(|op| matches!(op, Op::CreateComment { .. })));
    }

    // #574: どの種類の変更も、ファイルから読み直したものと同じ 1 件だと分かる（分からないと外せず、同じコメントを何度も送ってしまう）
    #[test]
    fn every_kind_is_taken_out_after_reading_the_file_again() {
        let mut store = store_with(json!([
            { "number": 5, "title": "牛乳", "state": "open", "labels": [], "comments": 1 },
            { "number": 6, "title": "卵", "state": "open", "labels": [], "comments": 0 }
        ]));
        let me = json!({ "login": "y0zrin" });
        let card = crate::notify::card::NoticeCard {
            event: "issue_created".into(),
            icon: "📝".into(),
            title: "牛乳".into(),
            text: "作成しました\n担当: はな".into(),
            who: "はな".into(),
            login: "suzuki-hana".into(),
            avatar: "https://avatars.githubusercontent.com/u/1".into(),
            url: "https://github.com/o/r/pull/1".into(),
            everyone: true,
            calls: vec![],
        };
        let notice = Some(Notice { message: "{issue} を作りました".into(), channels: vec!["os".into(), "discord".into()], card: Some(card) });
        let at = "2026-12-25T00:00:00Z".to_string();
        enqueue_comment(&mut store, 5, "買った".into(), &me, notice.clone());
        enqueue_config(&mut store, "routines", "[1]".into(), Some("[]".into()));
        enqueue_journal_notes(&mut store, "2026-12-25", Some("y0zrin"), "朝".into(), None);
        let all = Changes {
            title: Some("t".into()),
            body: Some("本文\r\n2 行目".into()),
            state: Some("closed".into()),
            labels: Some(vec!["優先:高".into(), "種別:バグ".into()]),
            milestone: Some(0),
            assignees: Some(vec!["a".into()]),
            state_reason: Some("duplicate".into()),
            duplicate_issue_id: Some(u64::MAX),
        };
        store.outbox.extend([
            Op::CreateIssue { temp: -1, title: "新".into(), body: "".into(), labels: vec!["優先:高".into()], milestone: Some(-1), assignees: Some(vec![]), at: at.clone(), notice: notice.clone() },
            Op::UpdateIssue { number: 5, changes: all.clone(), base: Some(all), at: at.clone(), notice },
            Op::UpdateComment { number: 5, id: 8052418530, body: "直した".into(), base: Some("直しt".into()), at: at.clone() },
            Op::GenerateJournal { date: "2026-12-25".into(), at: at.clone() },
            Op::CreateMilestone { temp: -1, title: "α".into(), description: "".into(), due_on: Some("2026-12-31T00:00:00Z".into()), at: at.clone() },
            Op::UpdateMilestone { number: 1, title: None, description: None, due_on: Some("".into()), state: Some("closed".into()), at: at.clone() },
            Op::AddSubIssue { parent: 5, child: 6, replace_parent: true, at: at.clone() },
            Op::RemoveSubIssue { parent: 5, child: 6, at },
        ]);
        assert_eq!(store.outbox.len(), 11);
        let file = serde_json::to_string(&store).unwrap();
        let sending: RepoStore = serde_json::from_str(&file).unwrap();
        let mut now: RepoStore = serde_json::from_str(&file).unwrap();
        for op in &sending.outbox {
            assert!(take_sent(&mut now, op), "{:?}", op);
        }
        assert!(now.outbox.is_empty());
    }

    // #586: 1.2 までに送信待ちに並べた通知（カードなし）も読める。知らない項目があっても読める
    #[test]
    fn notices_left_by_older_versions_are_read() {
        let old: Notice = serde_json::from_value(json!({ "message": "✅ {issue} 牛乳 を完了", "channels": ["discord"] })).unwrap();
        assert_eq!(old.card, None);
        assert_eq!(serde_json::to_value(&old).unwrap(), json!({ "message": "✅ {issue} 牛乳 を完了", "channels": ["discord"] }));
        let newer: Notice = serde_json::from_value(json!({ "message": "", "channels": [], "card": { "title": "牛乳", "later": 1 } })).unwrap();
        assert_eq!(newer.card.unwrap().title, "牛乳");
    }

    // #567: 題名を知らずに送ったもの（コメント）の知らせには、手元の写しの題名を付ける
    #[test]
    fn conflicts_without_a_title_take_it_from_the_copy() {
        let mut store = store_with(json!([{ "number": 5, "title": "牛乳", "state": "open", "labels": [] }]));
        let conflict = |number: i64, title: &str| Conflict {
            id: 0,
            number,
            title: title.into(),
            field: "comment".into(),
            local: String::new(),
            remote: String::new(),
            base: String::new(),
            message: String::new(),
            kind: String::new(),
            retry: None,
        };
        for c in [conflict(5, ""), conflict(5, "前の題"), conflict(9, ""), conflict(0, "")] {
            push_conflict(&mut store, c);
        }
        assert_eq!(store.conflicts.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["牛乳", "前の題", "", ""]);
    }

    #[test]
    fn pending_items_say_what_will_be_sent() {
        let mut store = store_with(json!([{ "number": 5, "title": "牛乳", "state": "open", "labels": [], "comments": 0 }]));
        enqueue_update(&mut store, 5, Changes { body: Some("- [x] 牛乳".into()), state: Some("closed".into()), ..Default::default() }, None);
        enqueue_comment(&mut store, 5, "買った".into(), &json!({ "login": "y0zrin" }), None);
        // 前の版で並べた「日誌を作る」も、送信待ちの一覧に出る
        store.outbox.push(Op::GenerateJournal { date: "2026-09-27".into(), at: now() });
        let items = pending_items(&store);
        assert_eq!(items[0].action, "本文を変える、閉じる");
        assert_eq!(items[1].title, "牛乳");
        assert_eq!((items[2].kind, items[2].title.as_str()), ("journal", "2026-09-27 の日誌"));
    }

    #[test]
    fn milestones_made_offline_are_shown_and_follow_the_real_number() {
        // UT-33・UT-34・UT-40（#272）
        let mut store = store_with(json!([{ "number": 5, "title": "牛乳", "state": "open", "labels": [], "milestone": null }]));
        store.reads.insert("milestones".into(), json!([{ "number": 3, "title": "スプリント3", "state": "open" }]).to_string());
        // 作る: Issue の仮の番号とは別に数える
        enqueue_create(&mut store, "パン".into(), "".into(), vec![], None, None, None);
        let made = enqueue_create_milestone(&mut store, "スプリント4".into(), "敵".into(), Some("2026-10-20T00:00:00Z".into()));
        assert_eq!(made["number"], json!(-1));
        assert_eq!(made["_pending"], json!(true));
        // 仮の番号のマイルストーンに Issue を入れると、名前が引ける
        enqueue_update(&mut store, 5, Changes { milestone: Some(-1), ..Default::default() }, None);
        let (open, _) = issues_view(&store);
        let milk = open.iter().find(|i| i["number"] == json!(5)).unwrap();
        assert_eq!(milk["milestone"]["title"], json!("スプリント4"));
        // 変える・閉じる
        enqueue_update_milestone(&mut store, 3, Some("スプリント3（延長）".into()), None, Some("".into()), None);
        let view = milestones_view(&store);
        assert_eq!(view.iter().map(|m| m["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![3, -1]);
        assert_eq!(view[0]["title"], json!("スプリント3（延長）"));
        assert_eq!(view[0]["due_on"], Value::Null);
        let closed = enqueue_update_milestone(&mut store, 3, None, None, None, Some("closed".into()));
        assert_eq!(closed["state"], json!("closed"));
        assert_eq!(milestones_view(&store).len(), 1);
        assert_eq!(milestones_view(&store)[0]["number"], json!(-1));
        // 送信待ちの一覧の文
        let items = pending_items(&store);
        let ms: Vec<(&str, &str)> = items.iter().filter(|i| i.kind == "milestone").map(|i| (i.title.as_str(), i.action.as_str())).collect();
        assert_eq!(ms, vec![("スプリント4", "作る"), ("スプリント3（延長）", "変える"), ("スプリント3（延長）", "閉じる")]);
        // 仮の番号のマイルストーンを使う送信待ち（作る Issue・マイルストーンを変える・前の値が仮の番号の変更）
        enqueue_create(&mut store, "卵".into(), String::new(), vec![], Some(-1), None, None);
        enqueue_update_milestone(&mut store, -1, None, Some("説明".into()), None, None);
        enqueue_update(&mut store, 5, Changes { milestone: Some(0), ..Default::default() }, None);
        // 作れたら、あとの送信待ちの番号が本当の番号になる
        remap_milestone(&mut store, -1, 4);
        match &store.outbox[2] {
            Op::UpdateIssue { changes, .. } => assert_eq!(changes.milestone, Some(4)),
            other => panic!("{:?}", other),
        }
        assert!(store.outbox.iter().any(|op| matches!(op, Op::CreateIssue { title, milestone: Some(4), .. } if title == "卵")));
        assert!(store.outbox.iter().any(|op| matches!(op, Op::UpdateMilestone { number: 4, description: Some(_), .. })));
        assert!(!store.outbox.iter().any(|op| matches!(op, Op::UpdateMilestone { number: -1, .. })));
        assert!(store.outbox.iter().any(|op| matches!(op, Op::UpdateIssue { number: 5, base: Some(b), .. } if b.milestone == Some(4))));
        assert_eq!(real_milestone(&store, -1), 4);
        assert_eq!(real_milestone(&store, 3), 3);

        // 2 つ目の仮の番号は -2
        let second = enqueue_create_milestone(&mut store, "スプリント5".into(), String::new(), None);
        assert_eq!(second["number"], json!(-2));
        // UT-40: 開き直すも送信待ちの一覧に出る
        enqueue_update_milestone(&mut store, 3, None, None, None, Some("open".into()));
        let last = pending_items(&store).into_iter().filter(|i| i.kind == "milestone").last().unwrap();
        assert_eq!(last.action, "開き直す");
    }

    #[test]
    fn closing_and_reopening_offline_move_milestones_between_the_lists() {
        // UT-106（7-15 #439）: 切れている間に閉じたものは閉じた一覧に、開き直したものは開いている一覧に出る
        let mut store = RepoStore::default();
        store.reads.insert("milestones".into(), json!([{ "number": 3, "title": "スプリント3", "state": "open", "closed_at": null }]).to_string());
        store.reads.insert("closed_milestones".into(), json!([{ "number": 1, "title": "プロト", "state": "closed", "closed_at": "2026-12-01T00:00:00Z" }]).to_string());
        // 作って、期限を直して、閉じる（ST-46 の流れ）
        let made = enqueue_create_milestone(&mut store, "切れている間".into(), String::new(), None);
        let temp = made["number"].as_i64().unwrap();
        let edited = enqueue_update_milestone(&mut store, temp, None, None, Some("2026-12-31T00:00:00Z".into()), None);
        assert_eq!(edited["due_on"], json!("2026-12-31T00:00:00Z"));
        let shut = enqueue_update_milestone(&mut store, temp, None, None, None, Some("closed".into()));
        assert_eq!(shut["state"], json!("closed"));
        assert_eq!(shut["due_on"], json!("2026-12-31T00:00:00Z"));
        enqueue_update_milestone(&mut store, 3, None, None, None, Some("closed".into()));
        let (open, closed) = milestone_views(&store);
        assert!(open.is_empty());
        let numbers: Vec<i64> = closed.iter().map(|m| m["number"].as_i64().unwrap()).collect();
        assert_eq!(numbers, vec![1, temp, 3]);
        assert!(closed[1..].iter().all(|m| m["state"] == json!("closed") && m["_pending"] == json!(true) && !m["closed_at"].is_null()));
        // 閉じた一覧にあるものを開き直す
        let back = enqueue_update_milestone(&mut store, 1, None, None, None, Some("open".into()));
        assert_eq!(back["state"], json!("open"));
        let (open, closed) = milestone_views(&store);
        assert_eq!(open.iter().map(|m| m["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![1]);
        assert_eq!(open[0]["closed_at"], Value::Null);
        assert_eq!(closed.iter().map(|m| m["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![temp, 3]);
        // 閉じたまま変えるだけなら、閉じた一覧の中で直る
        enqueue_update_milestone(&mut store, 3, Some("スプリント3（済）".into()), None, None, None);
        let (_, closed) = milestone_views(&store);
        assert_eq!(closed[1]["title"], json!("スプリント3（済）"));
        assert_eq!(closed[1]["state"], json!("closed"));
    }

    #[test]
    fn reopening_a_closed_milestone_is_listed_by_its_title() {
        // UT-107（7-16 #441）: 閉じたマイルストーンの写しにあるものを開き直すと、送信待ちの一覧に名前で出る。どこにもなければ番号
        let mut store = RepoStore::default();
        store.reads.insert("milestones".into(), json!([{ "number": 3, "title": "スプリント3", "state": "open" }]).to_string());
        store.reads.insert("closed_milestones".into(), json!([{ "number": 1, "title": "プロト", "state": "closed" }]).to_string());
        enqueue_update_milestone(&mut store, 1, None, None, None, Some("open".into()));
        enqueue_update_milestone(&mut store, 9, None, None, None, Some("open".into()));
        let items: Vec<(String, String)> = pending_items(&store).into_iter().filter(|i| i.kind == "milestone").map(|i| (i.title, i.action)).collect();
        assert_eq!(items, vec![("プロト".to_string(), "開き直す".to_string()), ("#9".to_string(), "開き直す".to_string())]);
    }

    #[test]
    fn sent_milestones_are_moved_between_the_read_lists() {
        // UT-106（7-15 #439）: 送れたとき、閉じたものは閉じた一覧へ、開き直したものは開いている一覧へ移す。読んでいない一覧は作らない
        let mut store = RepoStore::default();
        store.reads.insert("milestones".into(), json!([{ "number": 3, "state": "open" }]).to_string());
        store.reads.insert("closed_milestones".into(), json!([]).to_string());
        note_milestone(&mut store, &json!({ "number": 3, "state": "closed" }));
        assert_eq!(parse_list(&store, "milestones"), Vec::<Value>::new());
        assert_eq!(parse_list(&store, "closed_milestones"), vec![json!({ "number": 3, "state": "closed" })]);
        note_milestone(&mut store, &json!({ "number": 3, "state": "open" }));
        assert_eq!(parse_list(&store, "milestones"), vec![json!({ "number": 3, "state": "open" })]);
        assert_eq!(parse_list(&store, "closed_milestones"), Vec::<Value>::new());
        let mut fresh = RepoStore::default();
        fresh.reads.insert("milestones".into(), json!([]).to_string());
        note_milestone(&mut fresh, &json!({ "number": 4, "state": "closed" }));
        assert!(!fresh.reads.contains_key("closed_milestones"));
    }

    #[test]
    fn outboxes_saved_before_milestones_became_i64_still_load() {
        // UT-35（#272）: 前の版で保存した送信待ち（milestone が u32）も読める
        let old = r#"{"outbox":[{"kind":"update_issue","number":5,"changes":{"milestone":3},"base":{"milestone":0},"at":"2026-10-01T00:00:00Z"},{"kind":"create_issue","temp":-1,"title":"パン","body":"","labels":[],"milestone":2,"assignees":null,"at":"2026-10-01T00:00:00Z"}],"next_temp":1}"#;
        let store: RepoStore = serde_json::from_str(old).unwrap();
        match &store.outbox[0] {
            Op::UpdateIssue { changes, base: Some(base), .. } => assert_eq!((changes.milestone, base.milestone), (Some(3), Some(0))),
            other => panic!("{:?}", other),
        }
        assert!(matches!(&store.outbox[1], Op::CreateIssue { milestone: Some(2), .. }));
        assert_eq!(store.next_temp_milestone, 0);
    }

    fn issue(number: i64, id: i64, state: &str, parent: Option<i64>) -> Value {
        let repo = "https://api.github.com/repos/o/r";
        json!({
            "number": number, "id": id, "title": format!("課題{}", number), "state": state,
            "url": format!("{}/issues/{}", repo, number), "repository_url": repo,
            "parent_issue_url": parent.map(|p| format!("{}/issues/{}", repo, p)),
            "labels": [], "assignees": [],
        })
    }

    fn summary(store: &RepoStore, n: i64) -> (i64, i64) {
        let (open, closed) = issues_view(store);
        let v = open.into_iter().chain(closed).find(|i| number_of(i) == Some(n)).unwrap();
        (v["sub_issues_summary"]["total"].as_i64().unwrap_or(0), v["sub_issues_summary"]["completed"].as_i64().unwrap_or(0))
    }

    fn parent_of(store: &RepoStore, n: i64) -> Option<String> {
        let (open, closed) = issues_view(store);
        open.into_iter().chain(closed).find(|i| number_of(i) == Some(n)).and_then(|i| i["parent_issue_url"].as_str().map(String::from))
    }

    // UT-36: 付ける・外すが issues_view の親の数と子の親に重なる。仮の番号の子は、作られたら本当の番号になる
    #[test]
    fn pending_sub_issue_links_show_in_the_view() {
        let mut store = RepoStore::default();
        store.reads.insert("issues:open".into(), json!([issue(10, 100, "open", None), issue(11, 110, "open", None), issue(20, 200, "open", None)]).to_string());
        store.reads.insert("issues:closed".into(), json!([issue(12, 120, "closed", None)]).to_string());

        let child = enqueue_sub_issue(&mut store, 10, 12, true, false);
        assert_eq!(child["_pending"], json!(true));
        assert_eq!(child["parent_issue_url"], json!("https://api.github.com/repos/o/r/issues/10"));
        enqueue_sub_issue(&mut store, 10, 11, true, false);
        assert_eq!(summary(&store, 10), (2, 1));

        // 付け替える（20 へ）・外す
        enqueue_sub_issue(&mut store, 20, 11, true, true);
        assert_eq!((summary(&store, 10), summary(&store, 20)), ((1, 1), (1, 0)));
        assert_eq!(parent_of(&store, 11).as_deref(), Some("https://api.github.com/repos/o/r/issues/20"));
        enqueue_sub_issue(&mut store, 10, 12, false, false);
        assert_eq!(summary(&store, 10), (0, 0));
        assert_eq!(parent_of(&store, 12), None);
        // この親の子でないものは外さない
        enqueue_sub_issue(&mut store, 10, 20, false, false);
        assert_eq!(summary(&store, 10), (0, 0));

        // 仮の番号の子（まだ作っていない Issue）も付けられ、作られたら本当の番号になる
        let temp = enqueue_create(&mut store, "子".into(), String::new(), vec![], None, None, None)["number"].as_i64().unwrap();
        enqueue_sub_issue(&mut store, 20, temp, true, false);
        assert_eq!(summary(&store, 20), (2, 0));
        assert_eq!(parent_of(&store, temp).as_deref(), Some("https://api.github.com/repos/o/r/issues/20"));
        // 送るときは、作れた Issue を送信待ちから外してから番号を直す
        store.outbox.retain(|op| !matches!(op, Op::CreateIssue { .. }));
        remap(&mut store, temp, 31);
        assert!(store.outbox.iter().any(|op| matches!(op, Op::AddSubIssue { parent: 20, child: 31, .. })));
        assert!(store.outbox.iter().any(|op| op.refers_to(31)) && !store.outbox.iter().any(|op| op.refers_to(temp)));
    }

    #[test]
    fn sub_issue_list_overlays_pending_links() {
        let mut store = RepoStore::default();
        store.reads.insert("issues:open".into(), json!([issue(10, 100, "open", None), issue(11, 110, "open", Some(10)), issue(13, 130, "open", None)]).to_string());
        let base = vec![issue(11, 110, "open", Some(10))];
        enqueue_sub_issue(&mut store, 10, 13, true, false);
        enqueue_update(&mut store, 11, Changes { state: Some("closed".into()), ..Default::default() }, None);
        let list = sub_issues_view(&store, 10, base.clone());
        let shown: Vec<(i64, String)> = list.iter().map(|c| (c["number"].as_i64().unwrap(), c["state"].as_str().unwrap().to_string())).collect();
        assert_eq!(shown, vec![(11, "closed".to_string()), (13, "open".to_string())]);
        assert_eq!(list[1]["_pending"], json!(true));

        enqueue_sub_issue(&mut store, 10, 11, false, false);
        assert_eq!(sub_issues_view(&store, 10, base).iter().map(|c| c["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![13]);
        // 前に読んでいなければ、一覧の中で親がこの Issue のもの
        assert_eq!(children_in_view(&store, 10).iter().map(|c| c["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![13]);
    }

    // UT-37 の一部: 子の id は写しから引く
    #[test]
    fn issue_id_comes_from_the_copy() {
        let mut store = RepoStore::default();
        store.reads.insert("issues:closed".into(), json!([issue(12, 120, "closed", None)]).to_string());
        assert_eq!(issue_id(&store, 12), Some(120));
        assert_eq!(issue_id(&store, 13), None);
    }

    #[test]
    fn pending_items_describe_sub_issue_links() {
        let mut store = RepoStore::default();
        store.reads.insert("issues:open".into(), json!([issue(10, 100, "open", None), issue(11, 110, "open", None)]).to_string());
        enqueue_sub_issue(&mut store, 10, 11, true, false);
        enqueue_sub_issue(&mut store, -2, 11, false, false);
        let items = pending_items(&store);
        assert_eq!((items[0].number, items[0].title.as_str(), items[0].action.as_str()), (11, "課題11", "#10 の子にする"));
        assert_eq!(items[1].action, "仮2 の子から外す");
    }
}
