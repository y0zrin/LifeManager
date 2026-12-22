//! GitHub へ移す（L-11・4-9 #163。基本設計 4 章・詳細設計 2.10）。
//! ラベル → マイルストーン → タスク（コメントと日時もいっしょに）→ 番号を直す → 親子と閉じ方 → 日誌と設定、の順に送る。
//! 進みと番号の表は .lifemanager/github.yaml に書き、もう一度呼ぶと続きから進める（同じタスクを二重に作らない）。
//! リポジトリを用意して作品のフォルダを上げるところと、ログインは画面の側（「手元のフォルダを GitHub に上げる」の流れ）。
//! GitHub に書く文（本文の頭の日時・コミットの題）は日本語のまま送る（訳さない）。画面の文と分けるため、r"…" で書く
use super::meta::{self, Milestone};
use super::record::{self, Done};
use super::{comments, journal, now, tasks, Label, LocalProject};
use crate::github::client::GitHubClient;
use crate::journal::generator;
use crate::offline::config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

/// 進みと番号の表（データのフォルダの中）
pub const PROGRESS_FILE: &str = "github.yaml";

/// 段の名前（画面の進みの行と同じ順。ログインとリポジトリは画面の側）
pub const STEPS: [&str; 6] = ["labels", "milestones", "tasks", "numbers", "links", "files"];

/// タスクを 1 件送るごとに空ける時間（GitHub の上限に当たらないように。#90 の取り込みと同じ 2.5 秒）
const PAUSE_TASK: u64 = 2500;
/// ラベル・マイルストーン・コメントなど、ほかの書き込みのあとに空ける時間（1 分に 80 件より少なく）
const PAUSE_WRITE: u64 = 800;
/// 取り込みの様子を見に行く間と回数（1 秒ごとに 30 回まで）
const PAUSE_POLL: u64 = 1000;
const POLLS: usize = 30;

const MARKER_HEAD: &str = "<!-- lm:from-local:";

/// 移すものの数（確かめる段で見せる。UT-27）
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Plan {
    pub labels: usize,
    pub milestones: usize,
    pub tasks: usize,
    pub comments: usize,
    pub journals: usize,
}

pub fn plan(p: &LocalProject) -> Plan {
    let all = tasks::all(p);
    let comments = all.iter().map(|t| comments::all(p, t.number).len()).sum();
    return Plan {
        labels: meta::labels(p).len(),
        milestones: meta::milestones(p).len(),
        tasks: all.len(),
        comments,
        journals: journal_dates(p).len(),
    };
}

// --- 進み（github.yaml。UT-30） ---

/// 移す先・済んだ段・番号の表
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Progress {
    pub owner: String,
    pub repo: String,
    pub started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    /// 済んだ段（STEPS の名前）
    #[serde(default)]
    pub done: Vec<String>,
    /// マイルストーンの番号の表（ローカル → GitHub）
    #[serde(default)]
    pub milestones: BTreeMap<i64, i64>,
    /// タスクの番号の表（ローカル → GitHub）。コミットの題の (#番号) は書き換えられないので、読み替えるのにも使う
    #[serde(default)]
    pub tasks: BTreeMap<i64, i64>,
    /// 取り込みを頼んで、まだ GitHub の番号を受け取っていないタスク（ローカルの番号 → 取り込みの id）
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pending: BTreeMap<i64, i64>,
    /// 取り込み API を使えず、ふつうに作ったタスク（本文とコメントの頭に元の日時を書いた）
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub created: BTreeSet<i64>,
    /// ふつうに作ったあと、コメントと閉じるのがまだ済んでいないタスク
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial: Option<i64>,
    /// 移した先にもうあったので、送らなかった設定のファイル（移した先のものを残す）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<String>,
    /// どのプロジェクトから移したか（source_of。送ったタスクの印に入れる）
    #[serde(skip)]
    pub source: String,
}

impl Progress {
    pub fn has(&self, step: &str) -> bool {
        return self.done.iter().any(|s| s == step);
    }

    fn finish_step(&mut self, step: &str) {
        if !self.has(step) {
            self.done.push(step.to_string());
        }
    }

    pub fn target(&self) -> String {
        return format!("{}/{}", self.owner, self.repo);
    }

    fn same_target(&self, owner: &str, repo: &str) -> bool {
        return self.owner.eq_ignore_ascii_case(owner) && self.repo.eq_ignore_ascii_case(repo);
    }
}

/// 進みを読む。まだなければ None。読めないときは、番号の表がなくなって二重に送らないよう、移すのを止める
pub fn read_progress(p: &LocalProject) -> Result<Option<Progress>, String> {
    let Some(text) = p.read_text(PROGRESS_FILE)? else { return Ok(None) };
    if text.trim().is_empty() {
        return Ok(None);
    }
    return serde_yaml::from_str(&text)
        .map(Some)
        .map_err(|e| format!(".lifemanager/{} を読めませんでした（{}）。ファイルを直してから、もう一度移してください", PROGRESS_FILE, e));
}

pub fn save_progress(p: &LocalProject, progress: &Progress) -> Result<(), String> {
    return p.locked(|| p.write_yaml(PROGRESS_FILE, progress));
}

/// 移した Issue の番号の読み替え（成果物を探すとき）
#[derive(Debug, PartialEq)]
pub struct Renumbered {
    /// この Issue の、移す前の番号（新しい番号と同じなら入れない）
    pub olds: Vec<u32>,
    /// 移す前は、この番号がほかのタスクのものだった（at より前の (#番号) は、この Issue のことではない）
    pub reused: bool,
    /// 移しはじめた時刻
    pub at: String,
}

/// 作品のフォルダの github.yaml から、GitHub の Issue の番号を読み替える。コミットの題の (#12) は移す前の番号のままなので。
/// owner/repo へ移していない・番号が変わっていなければ None
pub fn renumbered(root: &std::path::Path, owner: &str, repo: &str, number: u32) -> Option<Renumbered> {
    let text = std::fs::read_to_string(root.join(super::DATA_DIR).join(PROGRESS_FILE)).ok()?;
    let progress = serde_yaml::from_str::<Progress>(&text).ok()?;
    if !progress.same_target(owner, repo) {
        return None;
    }
    let n = number as i64;
    let olds: Vec<u32> = progress.tasks.iter().filter(|(old, new)| **new == n && **old != n).filter_map(|(old, _)| u32::try_from(*old).ok()).collect();
    let reused = progress.tasks.get(&n).is_some_and(|new| *new != n);
    if olds.is_empty() && !reused {
        return None;
    }
    return Some(Renumbered { olds, reused, at: progress.started_at });
}

/// 移し終えた先（owner/repo）。まだなら None。移し終えたプロジェクトは読むだけ
pub fn migrated_to(p: &LocalProject) -> Option<String> {
    let progress = read_progress(p).ok().flatten()?;
    return progress.finished_at.as_ref().map(|_| progress.target());
}

/// 始める・続きから。移し終えていたら断る。ほかのリポジトリへ移している途中なら、そのリポジトリでしか続けない
fn start(p: &LocalProject, owner: &str, repo: &str) -> Result<Progress, String> {
    let mut progress = match read_progress(p)? {
        None => Progress { owner: owner.to_string(), repo: repo.to_string(), started_at: now(), ..Progress::default() },
        Some(progress) if progress.finished_at.is_some() => {
            return Err(format!("このプロジェクトは、もう {} へ移しました", progress.target()));
        }
        Some(progress) if !progress.same_target(owner, repo) => {
            return Err(format!("{} へ移している途中です。続けるときは、同じリポジトリを選んでください", progress.target()));
        }
        Some(progress) => progress,
    };
    progress.source = source_of(p)?;
    save_progress(p, &progress)?;
    return Ok(progress);
}

/// どのプロジェクトかを見分ける値。同じリポジトリへ 2 つのプロジェクトを移すと、番号だけの印では区別できない（7-38 #502）
fn source_of(p: &LocalProject) -> Result<String, String> {
    let m = p.manifest()?;
    return Ok(format!("{:016x}", crate::process_lock::hash(&format!("{}\n{}", m.name, m.created_at))));
}

// --- 番号を直す（UT-28）・送った印（UT-29） ---

/// 本文やコメントの `#N` を、番号の表で新しい番号にする。1 回の読み通しで直すので、1→5・5→9 のように表がつながっていても、#1 は #5 になる。
/// 表にない番号と、`#12` の中の `#1` は直さない。英数字や & のすぐ後ろの # は番号ではないので直さない（C#5・&#123; など）
pub fn rewrite_numbers(text: &str, map: &BTreeMap<i64, i64>) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'#' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        let word_before = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'&');
        if j > i + 1 && !word_before {
            if let Some(new) = text[i + 1..j].parse::<i64>().ok().and_then(|n| map.get(&n)) {
                out.push_str(&text[last..i]);
                out.push_str(&format!("#{}", new));
                last = j;
            }
        }
        i = j;
    }
    out.push_str(&text[last..]);
    return out;
}

/// 本文に番号（#の後ろに数字）があるか
fn has_number(text: &str) -> bool {
    return text.as_bytes().windows(2).any(|w| w[0] == b'#' && w[1].is_ascii_digit());
}

/// 送ったタスクの印（本文の最後に入れる）。source は、どのプロジェクトから移したか（source_of）
pub fn marker(number: i64, source: &str) -> String {
    return format!("<!-- lm:from-local:{}@{} -->", number, source);
}

fn marked(body: &str, source: &str) -> Option<i64> {
    return marker_in(body).filter(|(_, from)| *from == source).map(|(number, _)| number);
}

/// 本文の印の、ローカルの番号と、どのプロジェクトから移したか
fn marker_in(body: &str) -> Option<(i64, &str)> {
    let i = body.rfind(MARKER_HEAD)?;
    let rest = &body[i + MARKER_HEAD.len()..];
    let end = rest.find("-->")?;
    let (number, from) = rest[..end].trim().split_once('@')?;
    return number.parse::<i64>().ok().filter(|n| *n > 0).map(|n| (n, from));
}

/// GitHub の Issue（state=all）の本文の印から、もう送ったタスク（ローカルの番号 → GitHub の番号）を集める。
/// 同じ印が 2 つあれば、番号の小さいほう（先に作ったほう）。ほかのプロジェクトから移したタスクは数えない
pub fn already_sent(issues: &[RemoteIssue], source: &str) -> BTreeMap<i64, i64> {
    let mut sorted: Vec<&RemoteIssue> = issues.iter().collect();
    sorted.sort_by_key(|i| i.number);
    let mut sent = BTreeMap::new();
    for issue in sorted {
        if let Some(local) = marked(&issue.body, source) {
            sent.entry(local).or_insert(issue.number);
        }
    }
    return sent;
}

// --- GitHub とのやりとり（テストでは作り物に替える） ---

/// GitHub の Issue（移すのに使う分だけ）
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteIssue {
    pub number: i64,
    pub id: u64,
    pub body: String,
    pub state_reason: Option<String>,
}

/// 取り込みを頼んだ答え
#[derive(Debug, Clone, PartialEq)]
pub enum Import {
    /// 受け付けた（取り込みの id）。番号は、あとで様子を見て受け取る
    Started(i64),
    /// 取り込み API が使えない（ふつうの作り方で送る。理由は記録だけ）
    Unsupported(String),
}

/// 頼んだ取り込みの様子
#[derive(Debug, Clone, PartialEq)]
pub enum ImportState {
    Pending,
    Imported(i64),
    Failed(String),
}

pub trait Remote {
    fn label_names(&self) -> impl Future<Output = Result<Vec<String>, String>> + Send;
    fn create_label(&self, label: &Label) -> impl Future<Output = Result<(), String>> + Send;
    /// 閉じたものも含めたマイルストーン（番号・題名）
    fn milestones(&self) -> impl Future<Output = Result<Vec<(i64, String)>, String>> + Send;
    fn create_milestone(&self, milestone: &Milestone) -> impl Future<Output = Result<i64, String>> + Send;
    fn close_milestone(&self, number: i64) -> impl Future<Output = Result<(), String>> + Send;
    /// 閉じたものも含めた Issue（プルリクは除く）
    fn issues(&self) -> impl Future<Output = Result<Vec<RemoteIssue>, String>> + Send;
    fn import(&self, payload: &Json) -> impl Future<Output = Result<Import, String>> + Send;
    fn import_state(&self, id: i64) -> impl Future<Output = Result<ImportState, String>> + Send;
    /// ふつうに作る（title・body・labels・milestone・assignees）。番号を返す
    fn create_issue(&self, payload: &Json) -> impl Future<Output = Result<i64, String>> + Send;
    fn create_comment(&self, number: i64, body: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// 閉じる（閉じ方つき。重複なら、元の Issue の id も）。閉じてあれば閉じ方だけ変わる
    fn close(&self, number: i64, reason: &str, duplicate_of: Option<u64>) -> impl Future<Output = Result<(), String>> + Send;
    fn set_body(&self, number: i64, body: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// コメント（id・本文。古い順）
    fn comments(&self, number: i64) -> impl Future<Output = Result<Vec<(u64, String)>, String>> + Send;
    fn set_comment(&self, id: u64, body: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// 子の番号
    fn sub_issues(&self, parent: i64) -> impl Future<Output = Result<Vec<i64>, String>> + Send;
    fn add_sub_issue(&self, parent: i64, child_id: u64) -> impl Future<Output = Result<(), String>> + Send;
    /// ファイルの中身（ないときは None）
    fn read_file(&self, path: &str) -> impl Future<Output = Result<Option<String>, String>> + Send;
    fn commit_files(&self, files: &[(String, String)], message: &str) -> impl Future<Output = Result<(), String>> + Send;
    fn wait(&self, ms: u64) -> impl Future<Output = ()> + Send;
}

/// 進みの知らせ（段の名前・済んだ数・全部の数）
pub type Report<'a> = &'a (dyn Fn(&str, usize, usize) + Send + Sync);

// --- 送る中身 ---

/// 日時を GitHub の形（UTC の Z）にする
fn utc(at: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(at.trim()).ok()?;
    return Some(t.with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
}

/// 本文の頭に書く日時（2026-10-02T10:20:05+09:00 → 2026-10-02 10:20）
fn short_time(at: &str) -> String {
    return at.get(..16).unwrap_or(at).replace('T', " ");
}

/// 本文の頭に書く、元の作った人・書いた人の名前。GitHub では、作った人もコメントした人も移した人（login）になるので（6-24 #399）。
/// 移す人と同じ名前のとき、名前が分からないときは書かない
fn other_author<'a>(author: &'a str, login: &str) -> Option<&'a str> {
    let author = author.trim();
    if author.is_empty() || author.eq_ignore_ascii_case(login.trim()) {
        return None;
    }
    return Some(author);
}

/// ふつうに作ったときに本文の頭に書く、元の日時と作った人。番号は #N と書くと GitHub がほかの Issue へのリンクにするので、「N 番」と書く
fn origin_line(t: &tasks::Task, login: &str) -> String {
    let made = short_time(&t.created_at().unwrap_or_default());
    let author = t.author();
    let at_by = match other_author(&author, login) {
        Some(a) => format!(r"{} に {} が", made, a),
        None => format!(r"{} に", made),
    };
    return match t.closed_at().filter(|_| t.is_closed()) {
        Some(closed) => format!(r"> {}作り、{} に閉じたタスク（Life Manager のローカルの {} 番から移した）", at_by, short_time(&closed), t.number),
        None => format!(r"> {}作ったタスク（Life Manager のローカルの {} 番から移した）", at_by, t.number),
    };
}

/// 送る本文: 本文（#番号は表にある分だけ新しい番号に）と、最後に送った印。
/// ふつうに作るときは頭に元の日時と作った人。取り込みで移すときは、頭に作った人（日時は API で渡す）。名前の行は #番号の書き換えに通さない
fn issue_body(t: &tasks::Task, progress: &Progress, created: bool, login: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    if created {
        parts.push(origin_line(t, login));
    } else if let Some(a) = other_author(&t.author(), login) {
        parts.push(format!(r"> {} が作ったタスク", a));
    }
    let body = rewrite_numbers(t.body.trim(), &progress.tasks);
    if !body.is_empty() {
        parts.push(body);
    }
    parts.push(marker(t.number, &progress.source));
    return parts.join("\n\n");
}

/// 送るコメント。ふつうに作るときは頭に元の日時と書いた人。取り込みで移すときは、頭に書いた人（移す人と同じなら書かない。6-24 #399）
fn comment_body(c: &comments::Comment, map: &BTreeMap<i64, i64>, created: bool, login: &str) -> String {
    let body = rewrite_numbers(c.body.trim(), map);
    if !created {
        return match other_author(&c.author, login) {
            Some(a) => format!(r"> {} が書いたコメント", a) + "\n\n" + &body,
            None => body,
        };
    }
    return format!(r"> {} に {} が書いたコメント", short_time(&c.created_at), c.author) + "\n\n" + &body;
}

fn title_of(t: &tasks::Task) -> String {
    let title = t.title();
    return if title.trim().is_empty() { r"（題名なし）".to_string() } else { title };
}

/// 取り込み API に送る中身（作った日・閉じた日・コメントとその日時もいっしょに）
fn import_payload(p: &LocalProject, t: &tasks::Task, progress: &Progress, login: &str) -> Json {
    let mut issue = json!({ "title": title_of(t), "body": issue_body(t, progress, false, login), "closed": t.is_closed(), "labels": t.labels() });
    if let Some(at) = t.created_at().and_then(|s| utc(&s)) {
        issue["created_at"] = json!(at);
    }
    if let Some(at) = t.updated_at().and_then(|s| utc(&s)) {
        issue["updated_at"] = json!(at);
    }
    if t.is_closed() {
        if let Some(at) = t.closed_at().or_else(|| t.updated_at()).and_then(|s| utc(&s)) {
            issue["closed_at"] = json!(at);
        }
    }
    if !t.assignees().is_empty() && !login.is_empty() {
        issue["assignee"] = json!(login);
    }
    if let Some(m) = t.milestone().and_then(|m| progress.milestones.get(&m)) {
        issue["milestone"] = json!(m);
    }
    let comments: Vec<Json> = comments::all(p, t.number)
        .iter()
        .map(|c| {
            let mut comment = json!({ "body": comment_body(c, &progress.tasks, false, login) });
            if let Some(at) = utc(&c.created_at) {
                comment["created_at"] = json!(at);
            }
            return comment;
        })
        .collect();
    return json!({ "issue": issue, "comments": comments });
}

/// ふつうに作るときの中身
fn create_payload(t: &tasks::Task, progress: &Progress, login: &str) -> Json {
    let mut payload = json!({ "title": title_of(t), "body": issue_body(t, progress, true, login), "labels": t.labels() });
    if !t.assignees().is_empty() && !login.is_empty() {
        payload["assignees"] = json!([login]);
    }
    if let Some(m) = t.milestone().and_then(|m| progress.milestones.get(&m)) {
        payload["milestone"] = json!(m);
    }
    return payload;
}

/// 閉じ方（予定なし・重複はそのまま、ほかは完了）
fn close_reason(t: &tasks::Task) -> &'static str {
    return match t.state_reason().as_deref() {
        Some("not_planned") => "not_planned",
        Some("duplicate") => "duplicate",
        _ => "completed",
    };
}

fn same_text(a: &str, b: &str) -> bool {
    return a.replace("\r\n", "\n").trim() == b.replace("\r\n", "\n").trim();
}

// --- 段 ---

async fn send_labels<R: Remote>(p: &LocalProject, r: &R, report: Report<'_>) -> Result<(), String> {
    let have: BTreeSet<String> = r.label_names().await?.into_iter().map(|n| n.to_lowercase()).collect();
    let labels = meta::labels(p);
    for (i, label) in labels.iter().enumerate() {
        if !have.contains(&label.name.to_lowercase()) {
            r.create_label(label).await?;
            r.wait(PAUSE_WRITE).await;
        }
        report("labels", i + 1, labels.len());
    }
    return Ok(());
}

/// 説明の 1 行が開始日の行（「開始: 2026-10-01」。lib/sprint.ts の START_LINE と同じ形）なら、その日付
fn start_line_date(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix("開始")?;
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：'))?.trim();
    return chrono::NaiveDate::parse_from_str(rest, "%Y-%m-%d").ok().map(|_| rest);
}

/// GitHub に作るマイルストーンの説明。開始日の行がなければ、ローカルで作った日を「開始: 日付」として最後の行に書く（withStartDate と同じ形）。
/// GitHub では作った日が移した日になり、期間（始まり〜期限）がずれたり逆になったりするので（6-30 #411）
fn milestone_description(m: &Milestone) -> String {
    if m.description.lines().any(|l| start_line_date(l).is_some()) {
        return m.description.clone();
    }
    // created_at は、この PC の時刻（+09:00 など）で書いてあるので、頭の 10 字がこの PC の日付
    let Some(date) = m.created_at.get(..10).filter(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()) else {
        return m.description.clone();
    };
    let text = m.description.trim();
    return if text.is_empty() { format!("開始: {date}") } else { format!("{text}\n開始: {date}") };
}

async fn send_milestones<R: Remote>(p: &LocalProject, r: &R, progress: &mut Progress, report: Report<'_>) -> Result<(), String> {
    let have = r.milestones().await?;
    let mut list = meta::milestones(p);
    list.sort_by_key(|m| m.number);
    for (i, m) in list.iter().enumerate() {
        if !progress.milestones.contains_key(&m.number) {
            // 同じ題名のマイルストーンがもうあれば、それを使う（作ったあと、番号を書く前に止まったとき）
            let number = match have.iter().find(|(_, title)| title == &m.title) {
                Some((number, _)) => *number,
                None => {
                    let sent = Milestone { description: milestone_description(m), ..m.clone() };
                    let number = r.create_milestone(&sent).await?;
                    if m.state == "closed" {
                        r.close_milestone(number).await?;
                    }
                    r.wait(PAUSE_WRITE).await;
                    number
                }
            };
            progress.milestones.insert(m.number, number);
            save_progress(p, progress)?;
        }
        report("milestones", i + 1, list.len());
    }
    return Ok(());
}

fn still_importing() -> String {
    return "GitHub がまだ取り込んでいます。少し待ってから、もう一度「GitHub へ移す」を押してください".to_string();
}

/// 取り込みが済むまで待つ（1 秒ごとに 30 回まで）
async fn wait_import<R: Remote>(r: &R, id: i64) -> Result<ImportState, String> {
    for _ in 0..POLLS {
        r.wait(PAUSE_POLL).await;
        match r.import_state(id).await? {
            ImportState::Pending => continue,
            done => return Ok(done),
        }
    }
    return Ok(ImportState::Pending);
}

/// ふつうに作ったタスクの残り: まだ送っていないコメントを送り、閉じたタスクなら閉じる
async fn finish_created<R: Remote>(p: &LocalProject, r: &R, t: &tasks::Task, number: i64, progress: &Progress, login: &str) -> Result<(), String> {
    let sent = r.comments(number).await?.len();
    for c in comments::all(p, t.number).iter().skip(sent) {
        r.create_comment(number, &comment_body(c, &progress.tasks, true, login)).await?;
        r.wait(PAUSE_WRITE).await;
    }
    if t.is_closed() {
        r.close(number, close_reason(t), None).await?;
        r.wait(PAUSE_WRITE).await;
    }
    return Ok(());
}

async fn send_tasks<R: Remote>(p: &LocalProject, r: &R, progress: &mut Progress, login: &str, report: Report<'_>) -> Result<(), String> {
    // 頼んであった取り込みの番号を受け取る（頼んだあと、番号を受け取る前に止まったとき）
    let pending: Vec<(i64, i64)> = progress.pending.iter().map(|(local, id)| (*local, *id)).collect();
    for (local, id) in pending {
        match r.import_state(id).await? {
            ImportState::Imported(number) => {
                progress.tasks.insert(local, number);
            }
            ImportState::Failed(why) => eprintln!("前に頼んだ取り込み（ローカルの {} 番）は失敗していた。送り直す: {}", local, why),
            ImportState::Pending => match wait_import(r, id).await? {
                ImportState::Imported(number) => {
                    progress.tasks.insert(local, number);
                }
                ImportState::Failed(why) => eprintln!("前に頼んだ取り込み（ローカルの {} 番）は失敗した。送り直す: {}", local, why),
                ImportState::Pending => return Err(still_importing()),
            },
        }
        progress.pending.remove(&local);
        save_progress(p, progress)?;
    }
    // もう GitHub にあるタスク（本文の印）を表に足す（作ったあと、番号を書く前に止まったとき）
    for (local, number) in already_sent(&r.issues().await?, &progress.source) {
        progress.tasks.entry(local).or_insert(number);
    }
    save_progress(p, progress)?;
    // ふつうに作って、コメントと閉じるのが途中だったタスク
    if let Some(local) = progress.partial {
        if let (Some(t), Some(number)) = (tasks::read(p, local), progress.tasks.get(&local).copied()) {
            finish_created(p, r, &t, number, progress, login).await?;
        }
        progress.partial = None;
        save_progress(p, progress)?;
    }
    // 残りを番号の順に送る。前にふつうに作ったなら、取り込み API は使えないので、はじめからふつうに作る
    let all = tasks::all(p);
    let mut use_import = progress.created.is_empty();
    for (i, t) in all.iter().enumerate() {
        if progress.tasks.contains_key(&t.number) {
            report("tasks", i + 1, all.len());
            continue;
        }
        let mut sent = false;
        if use_import {
            match r.import(&import_payload(p, t, progress, login)).await? {
                Import::Started(id) => {
                    progress.pending.insert(t.number, id);
                    save_progress(p, progress)?;
                    match wait_import(r, id).await? {
                        ImportState::Imported(number) => {
                            progress.tasks.insert(t.number, number);
                            progress.pending.remove(&t.number);
                            save_progress(p, progress)?;
                            sent = true;
                        }
                        ImportState::Failed(why) => {
                            progress.pending.remove(&t.number);
                            save_progress(p, progress)?;
                            return Err(format!("{} 番のタスク「{}」を GitHub に送れませんでした: {}", t.number, t.title(), why));
                        }
                        ImportState::Pending => return Err(still_importing()),
                    }
                }
                Import::Unsupported(why) => {
                    eprintln!("取り込み API が使えないので、ふつうに作る: {}", why);
                    use_import = false;
                }
            }
        }
        if !sent {
            let number = r.create_issue(&create_payload(t, progress, login)).await?;
            progress.tasks.insert(t.number, number);
            progress.created.insert(t.number);
            progress.partial = Some(t.number);
            save_progress(p, progress)?;
            finish_created(p, r, t, number, progress, login).await?;
            progress.partial = None;
            save_progress(p, progress)?;
        }
        report("tasks", i + 1, all.len());
        r.wait(PAUSE_TASK).await;
    }
    return Ok(());
}

/// 全部そろってから、本文とコメントの #番号（depends・related の印も）を新しい番号に直す
async fn fix_numbers<R: Remote>(p: &LocalProject, r: &R, progress: &Progress, login: &str, report: Report<'_>) -> Result<(), String> {
    let remote: BTreeMap<i64, RemoteIssue> = r.issues().await?.into_iter().map(|i| (i.number, i)).collect();
    let all = tasks::all(p);
    for (i, t) in all.iter().enumerate() {
        if let Some(&number) = progress.tasks.get(&t.number) {
            let created = progress.created.contains(&t.number);
            let want = issue_body(t, progress, created, login);
            if remote.get(&number).map_or(false, |have| !same_text(&have.body, &want)) {
                r.set_body(number, &want).await?;
                r.wait(PAUSE_WRITE).await;
            }
            let local = comments::all(p, t.number);
            if local.iter().any(|c| has_number(&c.body)) {
                let have = r.comments(number).await?;
                for (c, (id, body)) in local.iter().zip(have.iter()) {
                    let want = comment_body(c, &progress.tasks, created, login);
                    if !same_text(body, &want) {
                        r.set_comment(*id, &want).await?;
                        r.wait(PAUSE_WRITE).await;
                    }
                }
            }
        }
        report("numbers", i + 1, all.len());
    }
    return Ok(());
}

/// サブイシューをつなぎ、予定なし・重複で閉じたものの閉じ方を直す
async fn fix_links<R: Remote>(p: &LocalProject, r: &R, progress: &Progress, report: Report<'_>) -> Result<(), String> {
    let remote: BTreeMap<i64, RemoteIssue> = r.issues().await?.into_iter().map(|i| (i.number, i)).collect();
    let id_of = |local: i64| progress.tasks.get(&local).and_then(|n| remote.get(n)).map(|i| i.id);
    let mut linked: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    let all = tasks::all(p);
    for (i, t) in all.iter().enumerate() {
        let number = progress.tasks.get(&t.number).copied();
        let parent = t.parent().and_then(|parent| progress.tasks.get(&parent).copied());
        if let (Some(number), Some(parent), Some(child_id)) = (number, parent, id_of(t.number)) {
            if !linked.contains_key(&parent) {
                linked.insert(parent, r.sub_issues(parent).await?.into_iter().collect());
            }
            if linked.get_mut(&parent).map_or(false, |children| children.insert(number)) {
                r.add_sub_issue(parent, child_id).await?;
                r.wait(PAUSE_WRITE).await;
            }
        }
        let reason = close_reason(t);
        if let (Some(number), true, false) = (number, t.is_closed(), reason == "completed") {
            let have = remote.get(&number).and_then(|i| i.state_reason.clone());
            if have.as_deref() != Some(reason) {
                let duplicate = if reason == "duplicate" { t.duplicate_of().and_then(|d| id_of(d)) } else { None };
                r.close(number, reason, duplicate).await?;
                r.wait(PAUSE_WRITE).await;
            }
        }
        report("links", i + 1, all.len());
    }
    return Ok(());
}

/// リマインダーの一覧（YAML）のタスクの番号を、新しい番号にする
fn rewrite_reminders(text: &str, map: &BTreeMap<i64, i64>) -> String {
    let Ok(kind) = config::kind("reminders") else { return text.to_string() };
    let Ok(json) = config::read_part(kind, Some(text)) else { return text.to_string() };
    let Ok(mut list) = serde_json::from_str::<Vec<Json>>(&json) else { return text.to_string() };
    for reminder in list.iter_mut() {
        if let Some(new) = reminder["issue_number"].as_i64().and_then(|n| map.get(&n)) {
            reminder["issue_number"] = json!(new);
        }
    }
    return config::write_part(kind, Some(text), &Json::Array(list).to_string()).unwrap_or_else(|_| text.to_string());
}

/// 人のノートを置く GitHub のファイル（4-43 #340）。使う人のノートは移す人（login）のファイルへ。
/// ほかの人は、名前がログイン名の形ならそのファイルへ。そうでなければ移す人のファイルに「### 名前」を付けて足す
fn person_files_for_github(p: &LocalProject, date: &str, login: &str, map: &BTreeMap<i64, i64>) -> Vec<(String, String)> {
    let Ok(notes) = journal::list_notes(p, date) else { return Vec::new() };
    let me = tasks::person(p);
    let mut by_login: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for n in notes {
        let to = if n.person == me || !generator::is_login(&n.person) { login.to_string() } else { n.person.clone() };
        by_login.entry(to).or_default().push((n.person, n.body));
    }
    let mut files = Vec::new();
    for (to, list) in by_login {
        let Ok(path) = generator::person_notes_path(date, &to) else { continue };
        let body = if list.len() == 1 {
            list[0].1.clone()
        } else {
            list.iter().map(|(who, text)| format!("### {}\n\n{}", who, text)).collect::<Vec<_>>().join("\n\n")
        };
        files.push((path, format!("{}\n", rewrite_numbers(&body, map))));
    }
    return files;
}

/// 日誌を書いた日（人のノートがある日。4-45 #345 から、チーム全体の日誌 journal/日付.md は移さない）
fn journal_dates(p: &LocalProject) -> Vec<String> {
    let mut dates: Vec<String> = journal::days(p).into_iter().map(|d| d.date).collect();
    dates.dedup();
    return dates;
}

/// リポジトリに置く日誌と設定のファイル（日誌は人ごとのノートのファイルだけ。#番号は新しい番号に）
pub fn files_for_github(p: &LocalProject, map: &BTreeMap<i64, i64>, login: &str) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for date in journal_dates(p) {
        files.extend(person_files_for_github(p, &date, login, map));
    }
    let mut paths: Vec<&str> = config::KINDS.iter().map(|k| k.path).collect();
    paths.dedup();
    for path in paths {
        let Some(text) = p.read_text(path).ok().flatten() else { continue };
        let text = if path == "config/reminders.yaml" { rewrite_reminders(&text, map) } else { text };
        files.push((path.to_string(), text));
    }
    return files;
}

/// 移した先に同じファイルがもうあるときの扱い
#[derive(Debug, PartialEq)]
enum Beside {
    Send(String),
    /// もう同じ中身がある（前に送ったあと、済んだと書く前に止まったとき）
    Same,
    /// 移した先のものを残す
    Keep,
}

/// 日誌は後ろに足す。設定はチームで 1 つなので、移した先のものを残す（7-38 #502）
fn beside(path: &str, ours: String, theirs: Option<String>) -> Beside {
    let Some(theirs) = theirs.filter(|t| !t.trim().is_empty()) else { return Beside::Send(ours) };
    if same_text(&theirs, &ours) {
        return Beside::Same;
    }
    if !path.starts_with("journal/") {
        return Beside::Keep;
    }
    return match crate::journal::notes::join(&theirs, &ours) {
        Some(text) => Beside::Send(format!("{}\n", text)),
        None => Beside::Same,
    };
}

/// 移す（続きからも）。済んだ進みを返す。一覧に足すのは呼ぶ側
pub async fn run<R: Remote>(p: &LocalProject, r: &R, owner: &str, repo: &str, login: &str, report: Report<'_>) -> Result<Progress, String> {
    let mut progress = start(p, owner, repo)?;
    if !progress.has("labels") {
        send_labels(p, r, report).await?;
        progress.finish_step("labels");
        save_progress(p, &progress)?;
    }
    if !progress.has("milestones") {
        send_milestones(p, r, &mut progress, report).await?;
        progress.finish_step("milestones");
        save_progress(p, &progress)?;
    }
    if !progress.has("tasks") {
        send_tasks(p, r, &mut progress, login, report).await?;
        progress.finish_step("tasks");
        save_progress(p, &progress)?;
    }
    if !progress.has("numbers") {
        fix_numbers(p, r, &progress, login, report).await?;
        progress.finish_step("numbers");
        save_progress(p, &progress)?;
    }
    if !progress.has("links") {
        fix_links(p, r, &progress, report).await?;
        progress.finish_step("links");
        save_progress(p, &progress)?;
    }
    if !progress.has("files") {
        let mut files = Vec::new();
        for (path, ours) in files_for_github(p, &progress.tasks, login) {
            match beside(&path, ours, r.read_file(&path).await?) {
                Beside::Send(text) => files.push((path, text)),
                Beside::Same => {}
                Beside::Keep => progress.kept.push(path),
            }
        }
        if !files.is_empty() {
            r.commit_files(&files, r"日誌と設定を Life Manager のローカルから移した").await?;
        }
        report("files", files.len(), files.len());
        progress.finish_step("files");
        save_progress(p, &progress)?;
    }
    progress.finished_at = Some(now());
    save_progress(p, &progress)?;
    let target = progress.target();
    p.locked(|| record::noted(p, &[Done::Migrated(&target)]));
    return Ok(progress);
}

// --- 本物の GitHub ---

/// GitHub のリポジトリ（アプリのいつものトークンで送る）
pub struct GitHubRemote<'a> {
    pub client: &'a GitHubClient,
    pub owner: &'a str,
    pub repo: &'a str,
}

fn parse(text: &str) -> Result<Json, String> {
    return serde_json::from_str(text).map_err(|e| format!("JSONパースエラー: {}", e));
}

fn number_in(json: &Json) -> Result<i64, String> {
    return json["number"].as_i64().ok_or_else(|| "GitHub の答えに番号がありませんでした".to_string());
}

/// 取り込み API が使えない答えか（ないとき 404・Accept が違うとき 415・GitHub でログインの鍵では使えないとき 403）。
/// 403 でも、送る速さの上限（rate limit）なら使えないのではないので、エラーにして、あとで続きから
pub fn import_unsupported(status: u16, body: &str) -> bool {
    return match status {
        404 | 415 => true,
        // レート制限（2 次の制限・前の abuse detection も）は、切り替えずに止めて、続きから
        403 => {
            let body = body.to_lowercase();
            !body.contains("rate limit") && !body.contains("abuse")
        }
        _ => false,
    };
}

/// 取り込みの様子の答え（status が imported なら issue_url の最後が番号）
pub fn import_state_of(json: &Json) -> ImportState {
    return match json["status"].as_str() {
        Some("imported") => match json["issue_url"].as_str().and_then(|u| u.rsplit('/').next()).and_then(|n| n.parse().ok()) {
            Some(number) => ImportState::Imported(number),
            None => ImportState::Failed("issue_url がありませんでした".to_string()),
        },
        Some("failed") => ImportState::Failed(json["errors"].to_string()),
        _ => ImportState::Pending,
    };
}

impl Remote for GitHubRemote<'_> {
    async fn label_names(&self) -> Result<Vec<String>, String> {
        let list = parse(&self.client.list_labels(self.owner, self.repo).await?)?;
        return Ok(list.as_array().map(|a| a.iter().filter_map(|l| l["name"].as_str().map(str::to_string)).collect()).unwrap_or_default());
    }

    async fn create_label(&self, label: &Label) -> Result<(), String> {
        let color = label.color.trim().trim_start_matches('#');
        let color = if color.is_empty() { meta::UNKNOWN_COLOR } else { color };
        return match self.client.create_label(self.owner, self.repo, &label.name, color, &label.description).await {
            Ok(_) => Ok(()),
            // もうある（大文字・小文字だけ違うなど）
            Err(e) if e.contains("already_exists") => Ok(()),
            Err(e) => Err(e),
        };
    }

    async fn milestones(&self) -> Result<Vec<(i64, String)>, String> {
        let list = parse(&self.client.list_all_milestones(self.owner, self.repo).await?)?;
        return Ok(list
            .as_array()
            .map(|a| a.iter().filter_map(|m| Some((m["number"].as_i64()?, m["title"].as_str()?.to_string()))).collect())
            .unwrap_or_default());
    }

    async fn create_milestone(&self, m: &Milestone) -> Result<i64, String> {
        let due_on = m.due_on.clone().filter(|d| !d.trim().is_empty());
        return number_in(&parse(&self.client.create_milestone(self.owner, self.repo, &m.title, &m.description, due_on).await?)?);
    }

    async fn close_milestone(&self, number: i64) -> Result<(), String> {
        self.client.update_milestone(self.owner, self.repo, number as u32, None, None, None, Some("closed".to_string())).await?;
        return Ok(());
    }

    async fn issues(&self) -> Result<Vec<RemoteIssue>, String> {
        let list = parse(&self.client.list_issues(self.owner, self.repo, "all").await?)?;
        return Ok(list
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|i| {
                        Some(RemoteIssue {
                            number: i["number"].as_i64()?,
                            id: i["id"].as_u64()?,
                            body: i["body"].as_str().unwrap_or_default().to_string(),
                            state_reason: i["state_reason"].as_str().map(str::to_string),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default());
    }

    async fn import(&self, payload: &Json) -> Result<Import, String> {
        let (status, body) = self.client.import_issue(self.owner, self.repo, payload).await?;
        if (200..300).contains(&status) {
            return parse(&body)?["id"].as_i64().map(Import::Started).ok_or_else(|| format!("取り込みの id がありませんでした: {}", body));
        }
        if import_unsupported(status, &body) {
            return Ok(Import::Unsupported(format!("HTTP {}: {}", status, body)));
        }
        return Err(format!("HTTP {}: {}", status, body));
    }

    async fn import_state(&self, id: i64) -> Result<ImportState, String> {
        return Ok(import_state_of(&parse(&self.client.import_status(self.owner, self.repo, id).await?)?));
    }

    async fn create_issue(&self, payload: &Json) -> Result<i64, String> {
        let labels: Vec<String> = payload["labels"].as_array().map(|a| a.iter().filter_map(|l| l.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let assignees: Option<Vec<String>> = payload["assignees"].as_array().map(|a| a.iter().filter_map(|l| l.as_str().map(str::to_string)).collect());
        let milestone = payload["milestone"].as_u64().map(|m| m as u32);
        let title = payload["title"].as_str().unwrap_or_default();
        let body = payload["body"].as_str().unwrap_or_default();
        return number_in(&parse(&self.client.create_issue(self.owner, self.repo, title, body, labels, milestone, assignees).await?)?);
    }

    async fn create_comment(&self, number: i64, body: &str) -> Result<(), String> {
        self.client.create_comment(self.owner, self.repo, number as u32, body).await?;
        return Ok(());
    }

    async fn close(&self, number: i64, reason: &str, duplicate_of: Option<u64>) -> Result<(), String> {
        self.client
            .update_issue(self.owner, self.repo, number as u32, None, None, Some("closed".to_string()), None, None, None, Some(reason.to_string()), duplicate_of)
            .await?;
        return Ok(());
    }

    async fn set_body(&self, number: i64, body: &str) -> Result<(), String> {
        self.client.update_issue(self.owner, self.repo, number as u32, None, Some(body.to_string()), None, None, None, None, None, None).await?;
        return Ok(());
    }

    async fn comments(&self, number: i64) -> Result<Vec<(u64, String)>, String> {
        let list = parse(&self.client.list_comments(self.owner, self.repo, number as u32).await?)?;
        return Ok(list
            .as_array()
            .map(|a| a.iter().filter_map(|c| Some((c["id"].as_u64()?, c["body"].as_str().unwrap_or_default().to_string()))).collect())
            .unwrap_or_default());
    }

    async fn set_comment(&self, id: u64, body: &str) -> Result<(), String> {
        self.client.update_comment(self.owner, self.repo, id, body).await?;
        return Ok(());
    }

    async fn sub_issues(&self, parent: i64) -> Result<Vec<i64>, String> {
        let list = parse(&self.client.list_sub_issues(self.owner, self.repo, parent as u32).await?)?;
        return Ok(list.as_array().map(|a| a.iter().filter_map(|i| i["number"].as_i64()).collect()).unwrap_or_default());
    }

    async fn add_sub_issue(&self, parent: i64, child_id: u64) -> Result<(), String> {
        self.client.add_sub_issue(self.owner, self.repo, parent as u32, child_id, false).await?;
        return Ok(());
    }

    async fn read_file(&self, path: &str) -> Result<Option<String>, String> {
        return match self.client.read_text(self.owner, self.repo, path).await {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.starts_with("HTTP 404") => Ok(None),
            Err(e) => Err(e),
        };
    }

    async fn commit_files(&self, files: &[(String, String)], message: &str) -> Result<(), String> {
        self.client.commit_files(self.owner, self.repo, files, message).await?;
        return Ok(());
    }

    async fn wait(&self, ms: u64) {
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;
    use std::sync::Mutex;

    // --- 作り物の GitHub ---

    #[derive(Debug, Clone, Default)]
    struct FakeIssue {
        number: i64,
        id: u64,
        title: String,
        body: String,
        closed: bool,
        state_reason: Option<String>,
        duplicate_id: Option<u64>,
        labels: Vec<String>,
        milestone: Option<i64>,
        assignees: Vec<String>,
        created_at: Option<String>,
        closed_at: Option<String>,
        comments: Vec<(u64, String, Option<String>)>,
    }

    struct Job {
        payload: Json,
        polls: usize,
        number: Option<i64>,
    }

    #[derive(Default)]
    struct State {
        labels: Vec<String>,
        /// 番号・題名・閉じたか
        milestones: Vec<(i64, String, bool)>,
        issues: Vec<FakeIssue>,
        jobs: BTreeMap<i64, Job>,
        next_number: i64,
        next_id: u64,
        subs: BTreeMap<i64, Vec<i64>>,
        commits: Vec<(Vec<(String, String)>, String)>,
        /// 取り込み API が使えない（GitHub でログインの鍵など）
        no_import: bool,
        /// 頼んでから何回読むと、取り込みが済むか
        polls_needed: usize,
        /// 取り込みの様子を、全部で n 回目に読んだときに、通信が切れたことにする
        drop_poll_at: Option<usize>,
        polls: usize,
    }

    struct Fake(Mutex<State>);

    impl Fake {
        fn new(first_number: i64) -> Fake {
            return Fake(Mutex::new(State { next_number: first_number, next_id: 1000, polls_needed: 1, labels: vec!["bug".into()], ..Default::default() }));
        }

        fn s(&self) -> std::sync::MutexGuard<'_, State> {
            return self.0.lock().unwrap();
        }

        fn issue(&self, number: i64) -> FakeIssue {
            return self.s().issues.iter().find(|i| i.number == number).cloned().unwrap();
        }
    }

    fn strings(v: &Json) -> Vec<String> {
        return v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
    }

    fn push_issue(s: &mut State, mut issue: FakeIssue) -> i64 {
        issue.number = s.next_number;
        s.next_number += 1;
        s.next_id += 1;
        issue.id = s.next_id;
        for c in issue.comments.iter_mut() {
            s.next_id += 1;
            c.0 = s.next_id;
        }
        let number = issue.number;
        s.issues.push(issue);
        return number;
    }

    impl Remote for Fake {
        async fn label_names(&self) -> Result<Vec<String>, String> {
            return Ok(self.s().labels.clone());
        }

        async fn create_label(&self, label: &Label) -> Result<(), String> {
            self.s().labels.push(label.name.clone());
            return Ok(());
        }

        async fn milestones(&self) -> Result<Vec<(i64, String)>, String> {
            return Ok(self.s().milestones.iter().map(|(n, t, _)| (*n, t.clone())).collect());
        }

        async fn create_milestone(&self, m: &Milestone) -> Result<i64, String> {
            let mut s = self.s();
            let number = s.milestones.len() as i64 + 1;
            s.milestones.push((number, m.title.clone(), false));
            return Ok(number);
        }

        async fn close_milestone(&self, number: i64) -> Result<(), String> {
            self.s().milestones.iter_mut().filter(|m| m.0 == number).for_each(|m| m.2 = true);
            return Ok(());
        }

        async fn issues(&self) -> Result<Vec<RemoteIssue>, String> {
            return Ok(self
                .s()
                .issues
                .iter()
                .map(|i| RemoteIssue { number: i.number, id: i.id, body: i.body.clone(), state_reason: i.state_reason.clone() })
                .collect());
        }

        async fn import(&self, payload: &Json) -> Result<Import, String> {
            let mut s = self.s();
            if s.no_import {
                return Ok(Import::Unsupported("HTTP 403: Resource not accessible by integration".into()));
            }
            let id = s.jobs.len() as i64 + 1;
            s.jobs.insert(id, Job { payload: payload.clone(), polls: 0, number: None });
            return Ok(Import::Started(id));
        }

        async fn import_state(&self, id: i64) -> Result<ImportState, String> {
            let mut s = self.s();
            s.polls += 1;
            if s.drop_poll_at == Some(s.polls) {
                return Err("通信できませんでした: 作り物".into());
            }
            let needed = s.polls_needed;
            let job = s.jobs.get_mut(&id).ok_or("知らない取り込み")?;
            job.polls += 1;
            if let Some(number) = job.number {
                return Ok(ImportState::Imported(number));
            }
            if job.polls < needed {
                return Ok(ImportState::Pending);
            }
            let p = job.payload.clone();
            let i = &p["issue"];
            let issue = FakeIssue {
                title: i["title"].as_str().unwrap().into(),
                body: i["body"].as_str().unwrap().into(),
                closed: i["closed"].as_bool().unwrap(),
                state_reason: if i["closed"].as_bool().unwrap() { Some("completed".into()) } else { None },
                labels: strings(&i["labels"]),
                milestone: i["milestone"].as_i64(),
                assignees: i["assignee"].as_str().map(|a| vec![a.to_string()]).unwrap_or_default(),
                created_at: i["created_at"].as_str().map(str::to_string),
                closed_at: i["closed_at"].as_str().map(str::to_string),
                comments: p["comments"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| (0, c["body"].as_str().unwrap().to_string(), c["created_at"].as_str().map(str::to_string)))
                    .collect(),
                ..Default::default()
            };
            let number = push_issue(&mut s, issue);
            s.jobs.get_mut(&id).unwrap().number = Some(number);
            return Ok(ImportState::Imported(number));
        }

        async fn create_issue(&self, payload: &Json) -> Result<i64, String> {
            let issue = FakeIssue {
                title: payload["title"].as_str().unwrap().into(),
                body: payload["body"].as_str().unwrap().into(),
                labels: strings(&payload["labels"]),
                milestone: payload["milestone"].as_i64(),
                assignees: strings(&payload["assignees"]),
                ..Default::default()
            };
            return Ok(push_issue(&mut self.s(), issue));
        }

        async fn create_comment(&self, number: i64, body: &str) -> Result<(), String> {
            let mut s = self.s();
            s.next_id += 1;
            let id = s.next_id;
            s.issues.iter_mut().find(|i| i.number == number).unwrap().comments.push((id, body.to_string(), None));
            return Ok(());
        }

        async fn close(&self, number: i64, reason: &str, duplicate_of: Option<u64>) -> Result<(), String> {
            let mut s = self.s();
            let issue = s.issues.iter_mut().find(|i| i.number == number).unwrap();
            issue.closed = true;
            issue.state_reason = Some(reason.to_string());
            issue.duplicate_id = duplicate_of;
            return Ok(());
        }

        async fn set_body(&self, number: i64, body: &str) -> Result<(), String> {
            self.s().issues.iter_mut().find(|i| i.number == number).unwrap().body = body.to_string();
            return Ok(());
        }

        async fn comments(&self, number: i64) -> Result<Vec<(u64, String)>, String> {
            return Ok(self.issue(number).comments.iter().map(|(id, body, _)| (*id, body.clone())).collect());
        }

        async fn set_comment(&self, id: u64, body: &str) -> Result<(), String> {
            let mut s = self.s();
            let c = s.issues.iter_mut().flat_map(|i| i.comments.iter_mut()).find(|c| c.0 == id).unwrap();
            c.1 = body.to_string();
            return Ok(());
        }

        async fn sub_issues(&self, parent: i64) -> Result<Vec<i64>, String> {
            return Ok(self.s().subs.get(&parent).cloned().unwrap_or_default());
        }

        async fn add_sub_issue(&self, parent: i64, child_id: u64) -> Result<(), String> {
            let mut s = self.s();
            let child = s.issues.iter().find(|i| i.id == child_id).unwrap().number;
            s.subs.entry(parent).or_default().push(child);
            return Ok(());
        }

        async fn read_file(&self, path: &str) -> Result<Option<String>, String> {
            return Ok(self.s().commits.iter().rev().flat_map(|(files, _)| files).find(|(p, _)| p == path).map(|(_, text)| text.clone()));
        }

        async fn commit_files(&self, files: &[(String, String)], message: &str) -> Result<(), String> {
            self.s().commits.push((files.to_vec(), message.to_string()));
            return Ok(());
        }

        async fn wait(&self, _ms: u64) {}
    }

    // --- ローカルのプロジェクトの用意 ---

    fn number_of(json: &str) -> i64 {
        return serde_json::from_str::<Json>(json).unwrap()["number"].as_i64().unwrap();
    }

    fn close(p: &LocalProject, n: i64, reason: &str, duplicate_of: Option<i64>) {
        let c = tasks::Changes { state: Some("closed".into()), state_reason: Some(reason.into()), duplicate_of, ..Default::default() };
        tasks::update(p, n, c).unwrap();
    }

    /// 移す試しのプロジェクト: マイルストーン 2（1 つは閉じた）、タスク 5（親子・予定なし・重複）、コメント 2、日誌 1、リマインダー 1
    fn sample(s: &Scratch) -> LocalProject {
        let p = LocalProject::create(&s.root.join("work"), "work", "hanako").unwrap();
        meta::create_milestone(&p, "α版", "", Some("2026-11-01T00:00:00Z".into())).unwrap();
        meta::create_milestone(&p, "企画", "", None).unwrap();
        meta::update_milestone(&p, 2, None, None, None, Some("closed".into())).unwrap();
        let t1 = number_of(&tasks::create(&p, "ジャンプ", "#3 のあとで。\n<!-- depends:#2 -->", vec!["種別:イシュー".into()], Some(1), Some(vec!["hanako".into()])).unwrap());
        let t2 = number_of(&tasks::create(&p, "当たり判定", "#1 の続き", vec![], None, None).unwrap());
        let t3 = number_of(&tasks::create(&p, "効果音", "", vec![], None, None).unwrap());
        let t4 = number_of(&tasks::create(&p, "着地", "", vec![], None, None).unwrap());
        let t5 = number_of(&tasks::create(&p, "当たり判定（重複）", "", vec![], None, None).unwrap());
        assert_eq!((t1, t2, t3, t4, t5), (1, 2, 3, 4, 5));
        tasks::link(&p, 1, 4, true, false).unwrap();
        comments::create(&p, 1, "#2 も見る").unwrap();
        comments::create(&p, 2, "できた").unwrap();
        close(&p, 2, "completed", None);
        close(&p, 3, "not_planned", None);
        close(&p, 5, "duplicate", Some(2));
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        journal::save_notes(&p, &today, "#1 を進めた").unwrap();
        let reminder = r#"[{"issue_number":3,"title":"効果音","datetime":"2026-10-03T09:00","channels":["os"]}]"#;
        super::super::config::save(&p, "reminders", reminder, None).unwrap();
        return p;
    }

    fn silent() -> impl Fn(&str, usize, usize) + Send + Sync {
        return |_: &str, _: usize, _: usize| {};
    }

    fn run_on(p: &LocalProject, fake: &Fake) -> Result<Progress, String> {
        let report = silent();
        return tauri::async_runtime::block_on(run(p, fake, "y0zrin", "game", "y0zrin", &report));
    }

    fn markers(fake: &Fake) -> Vec<i64> {
        let mut list: Vec<i64> = fake.s().issues.iter().filter_map(|i| marker_in(&i.body)).map(|(n, _)| n).collect();
        list.sort();
        return list;
    }

    // UT-27: 移すものの数（タスク・コメント・マイルストーン・ラベル・日誌）
    #[test]
    fn plan_counts_what_will_be_sent() {
        let s = Scratch::new("migrate-plan");
        let p = sample(&s);
        let plan = plan(&p);
        assert_eq!((plan.tasks, plan.comments, plan.milestones, plan.journals), (5, 2, 2, 1));
        // 既定の 7 つと、#1 に付けて足された 種別:イシュー
        assert_eq!(plan.labels, crate::DEFAULT_LABELS.len() + 1);

        // 日誌は人のノートがある日の数。同じ日の 2 人目と、前の版のチーム全体の日誌（journal/日付.md）は数えない
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        p.write_text(&format!("journal/{}/taro.md", today), "音を作った\n").unwrap();
        p.write_text("journal/2026-10-01.md", "# 2026-10-01 (木)\n").unwrap();
        assert_eq!(super::plan(&p).journals, 1);
    }

    // UT-30: 済んだ段は、続きから始めたときに送り直さない
    #[test]
    fn run_skips_steps_already_done() {
        let s = Scratch::new("migrate-skip");
        let p = sample(&s);
        let mut progress = start(&p, "y0zrin", "game").unwrap();
        progress.finish_step("labels");
        save_progress(&p, &progress).unwrap();
        let fake = Fake::new(1);
        run_on(&p, &fake).unwrap();
        // labels の段は送らない（作り物の GitHub にはじめからある bug だけ）。milestones の段から始まる
        assert_eq!(fake.s().labels, vec!["bug".to_string()]);
        assert_eq!(fake.s().milestones.len(), 2);
    }

    // UT-28: 本文とコメントの #N（depends・related の印も）を番号の表で 1 回で直す。表にない番号・#12 の中の #1・英数字や & の後ろは直さない
    #[test]
    fn numbers_are_rewritten_in_one_pass() {
        let map: BTreeMap<i64, i64> = [(1, 3), (3, 5), (2, 4)].into_iter().collect();
        assert_eq!(rewrite_numbers("#1 と #3", &map), "#3 と #5");
        assert_eq!(rewrite_numbers("<!-- depends:#1,#2 -->\n<!-- related:#3 -->", &map), "<!-- depends:#3,#4 -->\n<!-- related:#5 -->");
        assert_eq!(rewrite_numbers("#12 と #9 は表にない", &map), "#12 と #9 は表にない");
        assert_eq!(rewrite_numbers("C#1・&#1;・a#2・#-1", &map), "C#1・&#1;・a#2・#-1");
        assert_eq!(rewrite_numbers("- [#1] ジャンプ（#2）", &map), "- [#3] ジャンプ（#4）");
        assert_eq!(rewrite_numbers("タスク#1、#", &map), "タスク#3、#");
        assert!(has_number("見て #2"));
        assert!(!has_number("見出し # と C# だけ"));
    }

    // UT-29: 本文の印から、もう送ったタスクを集める。同じ印が 2 つなら、先に作ったほう
    #[test]
    fn sent_tasks_are_found_by_their_marker() {
        let issue = |number: i64, body: &str| RemoteIssue { number, id: number as u64, body: body.into(), state_reason: None };
        let issues = vec![
            issue(9, &format!("本文\n\n{}", marker(2, "a"))),
            issue(7, &format!("本文 #1\n\n{}", marker(2, "a"))),
            issue(8, &marker(5, "a")),
            issue(6, &marker(5, "b")), // ほかのプロジェクトから移したタスク（7-38 #502）
            issue(2, "<!-- lm:from-local:1 -->"),
            issue(3, "前からある Issue"),
            issue(4, "<!-- lm:from-local:x -->"),
        ];
        let sent = already_sent(&issues, "a");
        assert_eq!(sent, [(2, 7), (5, 8)].into_iter().collect::<BTreeMap<_, _>>());
    }

    // UT-30: github.yaml に段と番号の表を書き、読み直すと続きの段から。移し終えたら読むだけ
    #[test]
    fn progress_is_kept_and_resumed() {
        let s = Scratch::new("migrate-progress");
        let p = sample(&s);
        assert_eq!(read_progress(&p).unwrap(), None);
        let mut progress = start(&p, "y0zrin", "game").unwrap();
        progress.finish_step("labels");
        progress.milestones.insert(1, 4);
        progress.tasks.insert(1, 31);
        progress.pending.insert(2, 77);
        save_progress(&p, &progress).unwrap();
        let again = start(&p, "Y0ZRIN", "Game").unwrap();
        assert_eq!(again, progress);
        assert!(again.has("labels") && !again.has("milestones"));
        let text = p.read_text(PROGRESS_FILE).unwrap().unwrap();
        assert!(text.contains("owner: y0zrin") && text.contains("1: 31"), "{}", text);
        // ほかのリポジトリへは続けない
        assert!(start(&p, "y0zrin", "other").unwrap_err().contains("y0zrin/game"));
        assert!(migrated_to(&p).is_none());
        assert!(p.writable().is_ok());
        // 移し終えたら、読むだけ
        progress.finished_at = Some(now());
        save_progress(&p, &progress).unwrap();
        assert_eq!(migrated_to(&p).as_deref(), Some("y0zrin/game"));
        assert!(start(&p, "y0zrin", "game").unwrap_err().contains("もう y0zrin/game へ移しました"));
        let refused = tasks::create(&p, "あとから", "", vec![], None, None).unwrap_err();
        assert!(refused.contains("y0zrin/game") && refused.contains("読むだけ"), "{}", refused);
        assert!(comments::create(&p, 1, "あとから").is_err());
    }

    // 読めない github.yaml は、番号の表がなくなって二重に送らないよう、移すのを止める
    #[test]
    fn broken_progress_stops_the_migration() {
        let s = Scratch::new("migrate-broken");
        let p = sample(&s);
        p.write_text(PROGRESS_FILE, "owner: [\n").unwrap();
        assert!(start(&p, "y0zrin", "game").unwrap_err().contains("github.yaml を読めませんでした"));
        assert!(p.path(PROGRESS_FILE).exists());
    }

    // IT-19 の作り物の GitHub での形: ラベル・マイルストーン・タスク（日時・コメント）・番号・親子・閉じ方・日誌と設定が移る
    #[test]
    fn everything_moves_to_github() {
        let s = Scratch::new("migrate-all");
        let p = sample(&s);
        // GitHub の番号は 3 から（ローカルの 1→3・3→5 がつながる）
        let fake = Fake::new(3);
        let progress = run_on(&p, &fake).unwrap();
        assert_eq!(progress.tasks, [(1, 3), (2, 4), (3, 5), (4, 6), (5, 7)].into_iter().collect::<BTreeMap<_, _>>());
        assert_eq!(progress.done, STEPS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(progress.finished_at.is_some() && progress.pending.is_empty() && progress.created.is_empty());
        // ラベル（前からある bug も残る）・マイルストーン（閉じたものは閉じる）
        let labels = fake.s().labels.clone();
        assert!(labels.contains(&"bug".to_string()));
        assert!(meta::labels(&p).iter().all(|l| labels.contains(&l.name)));
        assert_eq!(fake.s().milestones, vec![(1, "α版".to_string(), false), (2, "企画".to_string(), true)]);
        // タスク: 番号は 1 回で直る（#1 → #3。つながって #5 にならない）。印が最後に入る。
        // 作った人・書いた人（hanako）は、GitHub では移した人（y0zrin）になるので、頭に書く（UT-95、6-24 #399）
        let jump = fake.issue(3);
        let from = source_of(&p).unwrap();
        assert_eq!(jump.body, format!("> hanako が作ったタスク\n\n#5 のあとで。\n<!-- depends:#4 -->\n\n<!-- lm:from-local:1@{} -->", from));
        assert_eq!(fake.issue(4).body, format!("> hanako が作ったタスク\n\n#3 の続き\n\n<!-- lm:from-local:2@{} -->", from));
        assert_eq!(jump.comments[0].1, "> hanako が書いたコメント\n\n#4 も見る");
        assert_eq!(jump.assignees, vec!["y0zrin".to_string()]);
        assert_eq!(jump.milestone, Some(1));
        assert_eq!(jump.labels, vec!["種別:イシュー".to_string()]);
        let local = tasks::read(&p, 1).unwrap();
        assert_eq!(jump.created_at, utc(&local.created_at().unwrap()));
        assert!(jump.created_at.as_deref().unwrap().ends_with('Z'));
        let hit = fake.issue(4);
        assert!(hit.closed && hit.closed_at.is_some());
        assert_eq!(hit.comments[0].2, utc(&comments::all(&p, 2)[0].created_at));
        // 親子と閉じ方
        assert_eq!(fake.s().subs.get(&3), Some(&vec![6]));
        assert_eq!(fake.issue(5).state_reason.as_deref(), Some("not_planned"));
        let duplicate = fake.issue(7);
        assert_eq!(duplicate.state_reason.as_deref(), Some("duplicate"));
        assert_eq!(duplicate.duplicate_id, Some(hit.id));
        // 日誌（ノートは移した人のファイルにし、#番号も直す）とリマインダーの番号
        let commits = fake.s().commits.clone();
        assert_eq!(commits.len(), 1);
        let files: BTreeMap<String, String> = commits[0].0.iter().cloned().collect();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        assert!(!files.contains_key(&format!("journal/{}.md", today)));
        assert_eq!(files[&format!("journal/{}/y0zrin.md", today)], "#3 を進めた\n");
        assert!(files["config/reminders.yaml"].contains("issue_number: 5"), "{}", files["config/reminders.yaml"]);
        // 移したあとは読むだけ。データのフォルダは消さない
        assert!(tasks::create(&p, "あとから", "", vec![], None, None).is_err());
        assert_eq!(tasks::all(&p).len(), 5);
        // もう一度押しても、送り直さない
        assert!(run_on(&p, &fake).unwrap_err().contains("もう y0zrin/game へ移しました"));
        assert_eq!(fake.s().issues.len(), 5);
    }

    // IT-20: 取り込みを頼んだあと、番号を受け取る前に通信が切れても、続きからで二重にならない
    #[test]
    fn interrupted_import_resumes_without_duplicates() {
        let s = Scratch::new("migrate-resume");
        let p = sample(&s);
        let fake = Fake::new(1);
        {
            let mut state = fake.s();
            state.polls_needed = 2;
            // 1 件目は 2 回目で済む。2 件目を頼んで、1 回目に読むところで切れる
            state.drop_poll_at = Some(3);
        }
        assert!(run_on(&p, &fake).unwrap_err().starts_with("通信できませんでした"));
        let half = read_progress(&p).unwrap().unwrap();
        assert_eq!(half.tasks.len(), 1);
        assert_eq!(half.pending.len(), 1);
        assert!(half.has("milestones") && !half.has("tasks"));
        fake.s().drop_poll_at = None;
        let done = run_on(&p, &fake).unwrap();
        assert_eq!(done.tasks.len(), 5);
        assert_eq!(markers(&fake), vec![1, 2, 3, 4, 5]);
        assert_eq!(fake.s().issues.len(), 5);
        // 作った人の行は、続きから送っても 1 回だけ（UT-95）
        assert!(fake.s().issues.iter().all(|i| i.body.matches("が作ったタスク").count() == 1));
    }

    // 作ったあと、番号を書く前に止まった（github.yaml に番号がない）: 本文の印で見分けて、作り直さない
    #[test]
    fn issues_already_on_github_are_not_sent_again() {
        let s = Scratch::new("migrate-marker");
        let p = sample(&s);
        let fake = Fake::new(1);
        push_issue(&mut fake.s(), FakeIssue { title: "ジャンプ".into(), body: format!("前に送った\n\n{}", marker(1, &source_of(&p).unwrap())), ..Default::default() });
        let done = run_on(&p, &fake).unwrap();
        assert_eq!(done.tasks.get(&1), Some(&1));
        assert_eq!(markers(&fake), vec![1, 2, 3, 4, 5]);
    }

    // 7-38 #502: 別のプロジェクトを移してあるリポジトリへ移しても、全部のタスクが移る。前からある設定は残し、日誌は後ろに足す
    #[test]
    fn a_second_project_moves_to_the_same_repository() {
        let (a, b) = (Scratch::new("migrate-first"), Scratch::new("migrate-second"));
        let (first, second) = (sample(&a), sample(&b));
        let mut m = second.manifest().unwrap();
        m.created_at = "2026-01-01T00:00:00+09:00".into();
        second.save_manifest(&m).unwrap();
        let fake = Fake::new(1);
        run_on(&first, &fake).unwrap();
        let bodies = |fake: &Fake| fake.s().issues.iter().take(5).map(|i| (i.title.clone(), i.body.clone())).collect::<Vec<_>>();
        let before = bodies(&fake);
        let done = run_on(&second, &fake).unwrap();
        assert_eq!(done.tasks, [(1, 6), (2, 7), (3, 8), (4, 9), (5, 10)].into_iter().collect::<BTreeMap<_, _>>());
        assert_eq!(bodies(&fake), before);
        assert_eq!(fake.s().issues.len(), 10);
        assert_eq!(done.kept, vec!["config/reminders.yaml".to_string()]);
        let commits = fake.s().commits.clone();
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[1].0.len(), 1);
        assert_eq!(commits[1].0[0].1, "#1 を進めた\n\n#6 を進めた\n");
    }

    #[test]
    fn a_file_already_there_is_kept_or_joined() {
        let text = |s: &str| Some(s.to_string());
        assert_eq!(beside("config/board.yaml", "a: 1\n".into(), None), Beside::Send("a: 1\n".into()));
        assert_eq!(beside("config/board.yaml", "a: 1\n".into(), text("a: 1")), Beside::Same);
        assert_eq!(beside("config/board.yaml", "a: 1\n".into(), text("a: 2\n")), Beside::Keep);
        assert_eq!(beside("journal/2026-12-22/a.md", "夜\n".into(), text("朝\n")), Beside::Send("朝\n\n夜\n".into()));
        assert_eq!(beside("journal/2026-12-22/a.md", "夜\n".into(), text("朝\n\n夜\n")), Beside::Same);
    }

    // 取り込み API が使えない（GitHub でログインの鍵など）: ふつうに作り、本文とコメントの頭に元の日時を書く
    #[test]
    fn without_the_import_api_issues_are_created_with_their_dates() {
        let s = Scratch::new("migrate-plain");
        let p = sample(&s);
        let fake = Fake::new(3);
        fake.s().no_import = true;
        let done = run_on(&p, &fake).unwrap();
        assert_eq!(done.created.len(), 5);
        assert_eq!(done.partial, None);
        let local = tasks::read(&p, 1).unwrap();
        let jump = fake.issue(3);
        let made = short_time(&local.created_at().unwrap());
        assert_eq!(
            jump.body,
            format!("> {} に hanako が作ったタスク（Life Manager のローカルの 1 番から移した）\n\n#5 のあとで。\n<!-- depends:#4 -->\n\n<!-- lm:from-local:1@{} -->", made, source_of(&p).unwrap())
        );
        assert!(jump.comments[0].1.ends_with("が書いたコメント\n\n#4 も見る"), "{}", jump.comments[0].1);
        assert_eq!(jump.assignees, vec!["y0zrin".to_string()]);
        let hit = fake.issue(4);
        assert!(hit.closed && hit.body.contains("に閉じたタスク"));
        assert_eq!(fake.issue(5).state_reason.as_deref(), Some("not_planned"));
        assert_eq!(fake.issue(7).state_reason.as_deref(), Some("duplicate"));
        assert_eq!(fake.s().subs.get(&3), Some(&vec![6]));
    }

    // UT-99（6-30 #411）: 開始日の行がなければ、ローカルで作った日を最後の行に書く。もう書いてあれば・作った日が読めなければ、そのまま
    #[test]
    fn the_local_creation_day_is_written_as_the_start_date() {
        let m = |description: &str, created_at: &str| Milestone {
            number: 1,
            title: "α版".into(),
            description: description.into(),
            due_on: Some("2026-11-01T00:00:00Z".into()),
            state: "closed".into(),
            created_at: created_at.into(),
            closed_at: None,
            extra: Default::default(),
        };
        assert_eq!(milestone_description(&m("", "2026-10-01T09:30:00+09:00")), "開始: 2026-10-01");
        assert_eq!(milestone_description(&m("遊べる形にする\n", "2026-10-01T09:30:00+09:00")), "遊べる形にする\n開始: 2026-10-01");
        assert_eq!(milestone_description(&m("遊べる形にする\n開始：2026-09-20", "2026-10-01T09:30:00+09:00")), "遊べる形にする\n開始：2026-09-20");
        assert_eq!(milestone_description(&m("遊べる形にする", "")), "遊べる形にする");
        assert_eq!(start_line_date("  開始: 2026-09-20 "), Some("2026-09-20"));
        assert_eq!(start_line_date("開始: いつか"), None);
    }

    // UT-95（6-24 #399）: 元の名前が移す人のログイン名と同じとき（大文字・小文字の違いも）、名前が分からないときは書かない
    #[test]
    fn the_original_author_is_written_only_when_it_differs() {
        assert_eq!(other_author("hanako", "y0zrin"), Some("hanako"));
        assert_eq!(other_author(" 山中優介 ", "y0zrin"), Some("山中優介"));
        assert_eq!(other_author("Y0zrin", "y0zrin"), None);
        assert_eq!(other_author("", "y0zrin"), None);
        let s = Scratch::new("migrate-same-author");
        let p = sample(&s);
        let fake = Fake::new(1);
        let report = silent();
        tauri::async_runtime::block_on(run(&p, &fake, "y0zrin", "game", "hanako", &report)).unwrap();
        assert!(fake.s().issues.iter().all(|i| !i.body.contains("が作ったタスク")));
        assert_eq!(fake.issue(1).comments[0].1, "#2 も見る");
    }

    // 取り込み API の答えの読み方（使えない答え・済んだ番号）
    #[test]
    fn import_answers_are_read() {
        assert!(import_unsupported(404, ""));
        assert!(import_unsupported(415, ""));
        assert!(import_unsupported(403, r#"{"message":"Resource not accessible by integration"}"#));
        assert!(!import_unsupported(403, r#"{"message":"You have exceeded a secondary rate limit"}"#));
        assert!(!import_unsupported(403, r#"{"message":"You have triggered an abuse detection mechanism"}"#));
        assert!(!import_unsupported(422, ""));
        let done = json!({ "status": "imported", "issue_url": "https://api.github.com/repos/o/r/issues/31" });
        assert_eq!(import_state_of(&done), ImportState::Imported(31));
        assert_eq!(import_state_of(&json!({ "status": "pending" })), ImportState::Pending);
        assert!(matches!(import_state_of(&json!({ "status": "failed", "errors": [{ "code": "missing" }] })), ImportState::Failed(e) if e.contains("missing")));
    }

    // 4-43 #340: 使う人のノートは移す人のファイルへ。ログイン名の形の人はその人のファイルへ。ほかは移す人のファイルに見出しを付けて足す
    #[test]
    fn notes_of_several_people_go_to_files_per_login() {
        let s = Scratch::new("migrate-notes");
        let p = sample(&s);
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        p.write_text(&format!("journal/{}/taro.md", today), "音を作った\n").unwrap();
        p.write_text(&format!("journal/{}/山田 花.md", today), "絵を描いた\n").unwrap();
        let map = BTreeMap::from([(1, 3)]);
        let files: BTreeMap<String, String> = person_files_for_github(&p, &today, "y0zrin", &map).into_iter().collect();
        assert_eq!(files.len(), 2);
        assert_eq!(files[&format!("journal/{}/taro.md", today)], "音を作った\n");
        assert_eq!(files[&format!("journal/{}/y0zrin.md", today)], "### hanako\n\n#3 を進めた\n\n### 山田 花\n\n絵を描いた\n");
    }
}
