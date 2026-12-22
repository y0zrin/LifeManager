//! タスク（tasks/番号/task.md）を読む・作る・変える・親子にする。1.1 の基本設計 2.3・詳細設計 2.4〜2.5・4-3 #158。
//! 画面には GitHub の Issue と同じ形で返す（画面の読み方を変えずにすむ）
use super::history::{self, Names, Stamp};
use super::meta::{self, Milestone};
use super::record::{self, Done};
use super::{front, now, Label, LocalProject};
use serde_json::{json, Value as Json};
use serde_yaml::{Mapping, Value};
use std::collections::BTreeSet;

/// task.md の頭の項目を書く順（基本設計 2.3）
const ORDER: [&str; 13] = [
    "number",
    "title",
    "state",
    "state_reason",
    "duplicate_of",
    "labels",
    "assignees",
    "milestone",
    "parent",
    "author",
    "created_at",
    "updated_at",
    "closed_at",
];
const STATUS_PREFIX: &str = "状態:";

/// 1 件のタスク。頭の項目は読んだまま持ち（手で足した項目も消さない）、決まった項目だけを読み書きする
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub number: i64,
    pub fields: Mapping,
    pub body: String,
}

fn text_of(v: &Value) -> Option<String> {
    return match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    };
}

fn number_of(v: Option<&Value>) -> Option<i64> {
    return match v? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().trim_start_matches('#').parse().ok(),
        _ => None,
    }
    .filter(|n| *n > 0);
}

fn texts(list: &[String]) -> Value {
    return Value::Sequence(list.iter().map(|s| Value::String(s.clone())).collect());
}

fn opt_number(n: Option<i64>) -> Value {
    return n.map(|n| Value::Number(n.into())).unwrap_or(Value::Null);
}

fn opt_text(s: Option<String>) -> Value {
    return s.map(Value::String).unwrap_or(Value::Null);
}

impl Task {
    fn get(&self, key: &str) -> Option<&Value> {
        return self.fields.get(key);
    }

    fn text(&self, key: &str) -> Option<String> {
        return self.get(key).and_then(text_of).filter(|s| !s.is_empty());
    }

    fn set(&mut self, key: &str, value: Value) {
        self.fields.insert(Value::String(key.to_string()), value);
    }

    fn list(&self, key: &str) -> Vec<String> {
        return match self.get(key) {
            Some(Value::Sequence(items)) => items.iter().filter_map(text_of).filter(|s| !s.is_empty()).collect(),
            Some(v) => text_of(v).filter(|s| !s.is_empty()).into_iter().collect(),
            None => Vec::new(),
        };
    }

    pub fn title(&self) -> String {
        return self.text("title").unwrap_or_default();
    }

    pub fn is_closed(&self) -> bool {
        return self.text("state").as_deref() == Some("closed");
    }

    pub fn labels(&self) -> Vec<String> {
        return self.list("labels");
    }

    pub fn assignees(&self) -> Vec<String> {
        return self.list("assignees");
    }

    pub fn milestone(&self) -> Option<i64> {
        return number_of(self.get("milestone"));
    }

    pub fn parent(&self) -> Option<i64> {
        return number_of(self.get("parent"));
    }

    pub fn state_reason(&self) -> Option<String> {
        return self.text("state_reason");
    }

    /// 作った人（ローカルの人の名前。GitHub へ移すときに本文の頭に書く。6-24 #399）
    pub fn author(&self) -> String {
        return self.text("author").unwrap_or_default();
    }

    /// 作った・変えた・閉じた日時（GitHub へ移すとき。4-9 #163）
    pub fn created_at(&self) -> Option<String> {
        return self.text("created_at");
    }

    pub fn updated_at(&self) -> Option<String> {
        return self.text("updated_at");
    }

    pub fn closed_at(&self) -> Option<String> {
        return self.text("closed_at");
    }

    /// 重複の先の番号
    pub fn duplicate_of(&self) -> Option<i64> {
        return number_of(self.get("duplicate_of"));
    }

    fn markdown(&self) -> String {
        let mut fields = self.fields.clone();
        fields.insert(Value::String("number".into()), Value::Number(self.number.into()));
        return front::write(&fields, &ORDER, &self.body);
    }
}

fn rel(number: i64) -> String {
    return format!("tasks/{}/task.md", number);
}

/// tasks/ の中のフォルダの番号（task.md が読めずに移したものも、番号は使ったものとして数える）
fn numbers(p: &LocalProject) -> Vec<i64> {
    let mut list: Vec<i64> = match std::fs::read_dir(p.path("tasks")) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str().and_then(|s| s.parse::<i64>().ok()))
            .filter(|n| *n > 0)
            .collect(),
        Err(_) => Vec::new(),
    };
    list.sort();
    return list;
}

/// 次の番号: `max(next_task, いちばん大きい番号 + 1)`（詳細設計 2.4）
pub fn next_number(next_task: i64, used: &[i64]) -> i64 {
    return next_task.max(used.iter().copied().max().unwrap_or(0) + 1).max(1);
}

/// 1 件読む。ないときは None。読めないときは broken/ へ移して None
pub fn read(p: &LocalProject, number: i64) -> Option<Task> {
    let path = rel(number);
    let text = match p.read_text(&path) {
        Ok(Some(text)) => text,
        Ok(None) => return None,
        Err(e) => {
            p.broken(&path, &e);
            return None;
        }
    };
    return match front::parse(&text) {
        Ok((fields, body)) => Some(Task { number, fields, body }),
        Err(e) => {
            p.broken(&path, &e);
            None
        }
    };
}

/// 全部のタスク（番号の小さい順）
pub fn all(p: &LocalProject) -> Vec<Task> {
    return numbers(p).into_iter().filter_map(|n| read(p, n)).collect();
}

fn must_read(p: &LocalProject, number: i64) -> Result<Task, String> {
    return read(p, number).ok_or_else(|| format!("#{} のタスクが見つかりません", number));
}

/// 更新の日時だけを進める（コメントを書いたとき。鍵を取った中で呼ぶ。変更の履歴には足さない）
pub fn touch(p: &LocalProject, number: i64, at: &str) -> Result<(), String> {
    let mut t = must_read(p, number)?;
    t.set("updated_at", Value::String(at.to_string()));
    return write(p, &t);
}

/// タスクがなければエラー（コメント・変更の履歴を読む・書く前に）
pub fn must_exist(p: &LocalProject, number: i64) -> Result<(), String> {
    return must_read(p, number).map(|_| ());
}

fn write(p: &LocalProject, task: &Task) -> Result<(), String> {
    return p.write_text(&rel(task.number), &task.markdown());
}

/// 使う人（lifemanager.yaml の people の 1 人目。詳細設計 2.5）
pub fn person(p: &LocalProject) -> String {
    return p
        .manifest()
        .ok()
        .and_then(|m| m.people.first().map(|x| x.name.clone()))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| super::default_person(&p.root));
}

// --- 画面に返す形（詳細設計 2.5） ---

/// 一覧を返すときに 1 回だけ読むもの
pub struct View {
    repo_url: String,
    labels: Vec<Label>,
    milestones: Vec<Milestone>,
    all: Vec<Task>,
}

impl View {
    pub fn load(p: &LocalProject) -> View {
        return View { repo_url: repo_url(p), labels: meta::labels(p), milestones: meta::milestones(p), all: all(p) };
    }

    fn label(&self, name: &str) -> Json {
        return match self.labels.iter().find(|l| l.name.to_lowercase() == name.to_lowercase()) {
            Some(l) => meta::label_json(l),
            // 手で書いた・ほかで消したラベルは、灰色で出す（読むときは labels.yaml に書かない）
            None => json!({ "name": name, "color": meta::UNKNOWN_COLOR, "description": "" }),
        };
    }

    pub fn issue(&self, p: &LocalProject, t: &Task) -> Json {
        let children: Vec<&Task> = self.all.iter().filter(|c| c.parent() == Some(t.number)).collect();
        let completed = children.iter().filter(|c| c.is_closed()).count();
        let total = children.len();
        let milestone = t.milestone().and_then(|n| self.milestones.iter().find(|m| m.number == n)).map(|m| meta::milestone_json(m, &self.all));
        let person = |login: String| json!({ "login": login, "avatar_url": "" });
        return json!({
            "id": t.number,
            "number": t.number,
            "title": t.title(),
            "body": if t.body.is_empty() { Json::Null } else { Json::String(t.body.clone()) },
            "state": if t.is_closed() { "closed" } else { "open" },
            "state_reason": t.text("state_reason"),
            "labels": t.labels().iter().map(|l| self.label(l)).collect::<Vec<_>>(),
            "milestone": milestone,
            "assignees": t.assignees().into_iter().map(person).collect::<Vec<_>>(),
            "comments": comment_count(p, t.number),
            "created_at": t.text("created_at"),
            "updated_at": t.text("updated_at").or_else(|| t.text("created_at")),
            "closed_at": t.text("closed_at"),
            "user": person(t.text("author").unwrap_or_default()),
            "url": format!("{}/issues/{}", self.repo_url, t.number),
            "repository_url": self.repo_url,
            "parent_issue_url": t.parent().map(|n| format!("{}/issues/{}", self.repo_url, n)),
            "sub_issues_summary": {
                "total": total,
                "completed": completed,
                "percent_completed": if total == 0 { 0 } else { completed * 100 / total },
            },
        });
    }
}

/// GitHub の API の URL と同じ形（画面の parseIssueApiUrl・isSameRepo がそのまま読む）
pub fn repo_url(p: &LocalProject) -> String {
    return format!("https://api.github.com/repos/{}/{}", super::LOCAL_OWNER, p.name);
}

fn comment_count(p: &LocalProject, number: i64) -> usize {
    return match std::fs::read_dir(p.path(&format!("tasks/{}/comments", number))) {
        Ok(entries) => entries.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "md")).count(),
        Err(_) => 0,
    };
}

pub fn one(p: &LocalProject, number: i64) -> Result<String, String> {
    let view = View::load(p);
    let task = view.all.iter().find(|t| t.number == number).ok_or_else(|| format!("#{} のタスクが見つかりません", number))?;
    return Ok(view.issue(p, task).to_string());
}

/// open・closed・all の一覧（新しい順。GitHub と同じ）
pub fn list(p: &LocalProject, state: &str) -> String {
    let view = View::load(p);
    let items: Vec<Json> = view
        .all
        .iter()
        .rev()
        .filter(|t| match state {
            "closed" => t.is_closed(),
            "all" => true,
            _ => !t.is_closed(),
        })
        .map(|t| view.issue(p, t))
        .collect();
    return Json::Array(items).to_string();
}


/// 読み直し（`{ open, closed }`。写しはないので、全部を読む）
pub fn refresh(p: &LocalProject) -> String {
    let view = View::load(p);
    let (closed, open): (Vec<&Task>, Vec<&Task>) = view.all.iter().rev().partition(|t| t.is_closed());
    let to_json = |list: Vec<&Task>| list.into_iter().map(|t| view.issue(p, t)).collect::<Vec<_>>();
    return json!({ "open": to_json(open), "closed": to_json(closed) }).to_string();
}

// --- 作る・変える ---

fn check_milestone(p: &LocalProject, milestone: Option<i64>) -> Result<(), String> {
    if let Some(n) = milestone.filter(|n| *n > 0) {
        if !meta::milestones(p).iter().any(|m| m.number == n) {
            return Err(format!("マイルストーン {} が見つかりません", n));
        }
    }
    return Ok(());
}

fn clean(list: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in list.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    return out;
}

pub fn create(
    p: &LocalProject,
    title: &str,
    body: &str,
    labels: Vec<String>,
    milestone: Option<i64>,
    assignees: Option<Vec<String>>,
) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("題名を入れてください".to_string());
    }
    let milestone = milestone.filter(|n| *n > 0);
    let labels = clean(labels);
    let number = p.locked(|| -> Result<i64, String> {
        check_milestone(p, milestone)?;
        let mut manifest = p.manifest()?;
        let number = next_number(manifest.next_task, &numbers(p));
        let at = now();
        let mut task = Task { number, fields: Mapping::new(), body: body.replace("\r\n", "\n") };
        task.set("title", Value::String(title.to_string()));
        task.set("state", Value::String("open".into()));
        task.set("state_reason", Value::Null);
        task.set("duplicate_of", Value::Null);
        task.set("labels", texts(&labels));
        task.set("assignees", texts(&clean(assignees.unwrap_or_default())));
        task.set("milestone", opt_number(milestone));
        task.set("parent", Value::Null);
        task.set("author", Value::String(person(p)));
        task.set("created_at", Value::String(at.clone()));
        task.set("updated_at", Value::String(at.clone()));
        task.set("closed_at", Value::Null);
        // タスクを書いてから番号を進める（途中で止まっても、次は tasks/ の番号から続く）
        write(p, &task)?;
        manifest.next_task = number + 1;
        p.save_manifest(&manifest)?;
        meta::ensure_labels(p, &labels)?;
        // 作ったときに付けたラベル・担当・マイルストーンも履歴に（GitHub と同じ。進行中で作ったタスクのサイクルタイムが出るように）
        let author = task.text("author").unwrap_or_default();
        history::keep(p, number, &history::events(&Names::load(p), None, &task, &Stamp { actor: &author, at: &at }));
        record::noted(p, &[Done::TaskCreated(number)]);
        return Ok(number);
    })?;
    return one(p, number);
}

/// 変えるところ（None は変えない）。milestone は 0 で外す。duplicate_of は重複の先の番号（id と番号は同じ）
#[derive(Debug, Clone, Default)]
pub struct Changes {
    pub title: Option<String>,
    pub body: Option<String>,
    pub state: Option<String>,
    pub labels: Option<Vec<String>>,
    pub milestone: Option<i64>,
    pub assignees: Option<Vec<String>>,
    pub state_reason: Option<String>,
    pub duplicate_of: Option<i64>,
}

/// 変える前と後から、記録の題を作る
fn what_changed<'a>(before: &'a Task, after: &'a Task) -> Vec<Done<'a>> {
    let n = after.number;
    let mut done = Vec::new();
    if before.title() != after.title() {
        done.push(Done::TaskRetitled(n));
    }
    if before.body != after.body {
        done.push(Done::TaskBody(n));
    }
    match (before.is_closed(), after.is_closed()) {
        (false, true) => done.push(Done::TaskClosed(n)),
        (true, false) => done.push(Done::TaskReopened(n)),
        _ => {}
    }
    let (old, new) = (before.labels(), after.labels());
    let status_changed = new.iter().any(|l| l.starts_with(STATUS_PREFIX) && !old.contains(l));
    let closing = !before.is_closed() && after.is_closed();
    for label in after.list_ref("labels") {
        if !old.iter().any(|o| o == label) {
            match label.strip_prefix(STATUS_PREFIX) {
                Some(status) => done.push(Done::TaskStatus(n, status)),
                None => done.push(Done::TaskLabeled(n, label)),
            }
        }
    }
    for label in before.list_ref("labels") {
        // 状態の付け替えは「状態を 〜 に」だけにする。閉じるときは状態も外すので、「閉じた」だけにする（7-26）
        if !new.iter().any(|x| x == label) && !((status_changed || closing) && label.starts_with(STATUS_PREFIX)) {
            done.push(Done::TaskUnlabeled(n, label));
        }
    }
    if before.assignees() != after.assignees() {
        done.push(Done::TaskAssignees(n));
    }
    if before.milestone() != after.milestone() {
        done.push(Done::TaskMilestone(n));
    }
    if done.is_empty() {
        done.push(Done::TaskChanged(n));
    }
    return done;
}

impl Task {
    /// 文字の一覧を借りて返す（記録の題に使う）
    fn list_ref(&self, key: &str) -> Vec<&str> {
        return match self.get(key) {
            Some(Value::Sequence(items)) => items.iter().filter_map(|v| v.as_str()).filter(|s| !s.is_empty()).collect(),
            Some(Value::String(s)) if !s.is_empty() => vec![s.as_str()],
            _ => Vec::new(),
        };
    }
}

/// 変える（鍵を取った中で呼ぶ）。変える前と後を返す。変えたことを変更の履歴（history.jsonl）に足す
pub fn change(p: &LocalProject, number: i64, c: Changes) -> Result<(Task, Task), String> {
    let before = must_read(p, number)?;
    let mut t = before.clone();
    if let Some(title) = c.title.as_deref().map(str::trim) {
        if title.is_empty() {
            return Err("題名を入れてください".to_string());
        }
        t.set("title", Value::String(title.to_string()));
    }
    if let Some(body) = c.body {
        t.body = body.replace("\r\n", "\n");
    }
    if let Some(labels) = c.labels {
        t.set("labels", texts(&clean(labels)));
    }
    if let Some(assignees) = c.assignees {
        t.set("assignees", texts(&clean(assignees)));
    }
    if let Some(m) = c.milestone {
        let m = Some(m).filter(|n| *n > 0);
        check_milestone(p, m)?;
        t.set("milestone", opt_number(m));
    }
    match c.state.as_deref() {
        Some("closed") if !t.is_closed() => {
            t.set("state", Value::String("closed".into()));
            t.set("closed_at", Value::String(now()));
            t.set("state_reason", Value::String(c.state_reason.clone().unwrap_or_else(|| "completed".into())));
        }
        Some("open") if t.is_closed() => {
            t.set("state", Value::String("open".into()));
            t.set("closed_at", Value::Null);
            t.set("state_reason", Value::Null);
            t.set("duplicate_of", Value::Null);
        }
        _ => {
            // 閉じたまま、閉じ方だけを変える
            if let Some(reason) = c.state_reason.clone().filter(|_| t.is_closed()) {
                t.set("state_reason", Value::String(reason));
            }
        }
    }
    if t.is_closed() {
        let duplicate = t.text("state_reason").as_deref() == Some("duplicate");
        let target = if duplicate { c.duplicate_of.or_else(|| number_of(t.get("duplicate_of"))) } else { None };
        if target == Some(number) {
            return Err("自分自身の重複にはできません".to_string());
        }
        t.set("duplicate_of", opt_number(target));
    }
    if t == before {
        return Ok((before, t));
    }
    let at = now();
    t.set("updated_at", Value::String(at.clone()));
    write(p, &t)?;
    meta::ensure_labels(p, &t.labels())?;
    history::keep(p, number, &history::events(&Names::load(p), Some(&before), &t, &Stamp { actor: &person(p), at: &at }));
    record::noted(p, &what_changed(&before, &t));
    return Ok((before, t));
}

pub fn update(p: &LocalProject, number: i64, c: Changes) -> Result<String, String> {
    p.locked(|| change(p, number, c))?;
    return one(p, number);
}

/// ラベルの名前を変えた・消したときに、付けているタスクも合わせる（鍵を取った中で呼ぶ。GitHub と同じ）
pub fn rename_label_everywhere(p: &LocalProject, old: &str, new: Option<&str>) -> Result<(), String> {
    for mut t in all(p) {
        let labels = t.labels();
        if !labels.iter().any(|l| l.to_lowercase() == old.to_lowercase()) {
            continue;
        }
        let renamed: Vec<String> = labels
            .into_iter()
            .filter_map(|l| if l.to_lowercase() == old.to_lowercase() { new.map(|n| n.to_string()) } else { Some(l) })
            .collect();
        t.set("labels", texts(&clean(renamed)));
        write(p, &t)?;
    }
    return Ok(());
}

// --- 親子（サブイシュー） ---

/// 子の一覧（番号の小さい順）
pub fn sub_issues(p: &LocalProject, parent: i64) -> Result<String, String> {
    let view = View::load(p);
    if !view.all.iter().any(|t| t.number == parent) {
        return Err(format!("#{} のタスクが見つかりません", parent));
    }
    let items: Vec<Json> = view.all.iter().filter(|t| t.parent() == Some(parent)).map(|t| view.issue(p, t)).collect();
    return Ok(Json::Array(items).to_string());
}

/// task の上をたどったところに target がいるか（親子が輪にならないように）
fn has_ancestor(all: &[Task], task: i64, target: i64) -> bool {
    let mut seen = BTreeSet::new();
    let mut at = Some(task);
    while let Some(n) = at {
        if n == target {
            return true;
        }
        if !seen.insert(n) {
            return false;
        }
        at = all.iter().find(|t| t.number == n).and_then(|t| t.parent());
    }
    return false;
}

/// 子にする（ほかの親の子なら replace_parent で付け替える）・子から外す。親の Issue を返す（GitHub と同じ）
pub fn link(p: &LocalProject, parent: i64, child: i64, add: bool, replace_parent: bool) -> Result<String, String> {
    p.locked(|| -> Result<(), String> {
        let tasks = all(p);
        let find = |n: i64| tasks.iter().find(|t| t.number == n).cloned().ok_or_else(|| format!("#{} のタスクが見つかりません", n));
        let up = find(parent)?;
        let mut c = find(child)?;
        let before = c.parent();
        if add {
            if parent == child {
                return Err("タスクを自分の子にはできません".to_string());
            }
            if has_ancestor(&tasks, parent, child) {
                return Err(format!("#{} は #{} の上にあるタスクなので、子にはできません", child, parent));
            }
            match c.parent() {
                Some(now_parent) if now_parent == parent => return Ok(()),
                Some(now_parent) if !replace_parent => {
                    return Err(format!("#{} は、もう #{} の子です", child, now_parent));
                }
                _ => {}
            }
            c.set("parent", Value::Number(parent.into()));
        } else {
            if c.parent() != Some(parent) {
                return Err(format!("#{} は #{} の子ではありません", child, parent));
            }
            c.set("parent", Value::Null);
        }
        let at = now();
        c.set("updated_at", Value::String(at.clone()));
        write(p, &c)?;
        // 子と親の両方の履歴に（付け替えたときは、前の親からも外す。2.6）
        let actor = person(p);
        let stamp = Stamp { actor: &actor, at: &at };
        let mut done = Vec::new();
        if let Some(old) = before.filter(|old| add && *old != parent).and_then(|old| tasks.iter().find(|t| t.number == old)) {
            history::keep(p, child, &[history::relation("parent_issue_removed", old, &stamp)]);
            history::keep(p, old.number, &[history::relation("sub_issue_removed", &c, &stamp)]);
            done.push(Done::SubIssueRemoved(old.number, child));
        }
        let (to_child, to_parent) = if add { ("parent_issue_added", "sub_issue_added") } else { ("parent_issue_removed", "sub_issue_removed") };
        history::keep(p, child, &[history::relation(to_child, &up, &stamp)]);
        history::keep(p, parent, &[history::relation(to_parent, &c, &stamp)]);
        done.push(if add { Done::SubIssueAdded(parent, child) } else { Done::SubIssueRemoved(parent, child) });
        record::noted(p, &done);
        return Ok(());
    })?;
    return one(p, parent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    fn project(s: &Scratch, name: &str) -> LocalProject {
        return LocalProject::create(&s.root.join("work"), name, "y0zrin").unwrap();
    }

    fn parse(json: &str) -> Json {
        return serde_json::from_str(json).unwrap();
    }

    fn make(p: &LocalProject, title: &str) -> i64 {
        return parse(&create(p, title, "", vec![], None, None).unwrap())["number"].as_i64().unwrap();
    }

    fn close(p: &LocalProject, n: i64) {
        update(p, n, Changes { state: Some("closed".into()), ..Default::default() }).unwrap();
    }

    // UT-07: max(next_task, いちばん大きい番号 + 1)。tasks/ が空なら next_task。作ったあと next_task が進む
    #[test]
    fn numbers_follow_the_largest_task() {
        assert_eq!(next_number(1, &[]), 1);
        assert_eq!(next_number(5, &[]), 5);
        assert_eq!(next_number(3, &[1, 2, 9]), 10);
        assert_eq!(next_number(20, &[1, 2, 9]), 20);

        let s = Scratch::new("numbers");
        let p = project(&s, "game");
        assert_eq!(make(&p, "a"), 1);
        assert_eq!(p.manifest().unwrap().next_task, 2);
        // 手で足した（ほかから写した）タスクがあれば、その次から
        std::fs::create_dir_all(p.path("tasks/7")).unwrap();
        p.write_text("tasks/7/task.md", "---\ntitle: 写した\nstate: open\n---\n").unwrap();
        assert_eq!(make(&p, "b"), 8);
        assert_eq!(p.manifest().unwrap().next_task, 9);
    }

    // UT-08: GitHub の Issue の形で返す。知らないラベルは灰色で labels.yaml に足される
    #[test]
    fn created_task_has_the_issue_shape() {
        let s = Scratch::new("create");
        let p = project(&s, "アクション ゲーム");
        let m: Json = parse(&meta::create_milestone(&p, "スプリント1", "", Some("2026-10-08T00:00:00Z".into())).unwrap());
        let made = parse(
            &create(&p, "ジャンプ: 作る", "スペースキーで跳ぶ\r\n", vec!["優先:高".into(), "工程:作る".into(), "優先:高".into()], m["number"].as_i64(), Some(vec!["y0zrin".into()]))
                .unwrap(),
        );
        assert_eq!((made["id"].as_i64(), made["number"].as_i64()), (Some(1), Some(1)));
        assert_eq!(made["title"], "ジャンプ: 作る");
        assert_eq!(made["body"], "スペースキーで跳ぶ\n");
        assert_eq!(made["state"], "open");
        assert_eq!(made["labels"], json!([
            { "name": "優先:高", "color": "b60205", "description": "先にやる" },
            { "name": "工程:作る", "color": "cccccc", "description": "" },
        ]));
        assert_eq!((made["milestone"]["title"].as_str(), made["milestone"]["open_issues"].as_i64()), (Some("スプリント1"), Some(1)));
        assert_eq!(made["assignees"], json!([{ "login": "y0zrin", "avatar_url": "" }]));
        assert_eq!(made["comments"], 0);
        assert_eq!(made["user"], json!({ "login": "y0zrin", "avatar_url": "" }));
        assert_eq!(made["url"], "https://api.github.com/repos/_local/アクション ゲーム/issues/1");
        assert_eq!(made["repository_url"], "https://api.github.com/repos/_local/アクション ゲーム");
        assert!(made["parent_issue_url"].is_null());
        assert!(made["created_at"].is_string() && made["closed_at"].is_null() && made.get("html_url").is_none());
        assert!(chrono::DateTime::parse_from_rfc3339(made["created_at"].as_str().unwrap()).is_ok(), "{}", made["created_at"]);
        assert_eq!(made["updated_at"], made["created_at"]);
        assert_eq!(made["sub_issues_summary"], json!({ "total": 0, "completed": 0, "percent_completed": 0 }));
        // 知らないラベルは灰色で足された
        assert!(meta::labels(&p).iter().any(|l| l.name == "工程:作る" && l.color == "cccccc"));
        // ファイルは決めた順・LF
        let text = p.read_text("tasks/1/task.md").unwrap().unwrap();
        assert!(text.starts_with("---\nnumber: 1\ntitle: \"ジャンプ: 作る\"\nstate: open\n"), "{}", text);
        assert!(!text.contains('\r'));
        assert!(create(&p, "  ", "", vec![], None, None).is_err());
        assert!(create(&p, "x", "", vec![], Some(9), None).unwrap_err().contains("マイルストーン"));
    }

    // UT-115: 閉じるときに状態を外しても、記録の題は「閉じた」だけ。ほかのラベルを外したことは書く（7-26）
    #[test]
    fn closing_says_only_closed() {
        let task = |state: &str, labels: &str| {
            let (fields, body) = front::parse(&format!("---\ntitle: ジャンプ\nstate: {}\nlabels: [{}]\n---\n", state, labels)).unwrap();
            Task { number: 1, fields, body }
        };
        let says = |a: &Task, b: &Task| what_changed(a, b).iter().map(record::says).collect::<Vec<_>>();
        let doing = task("open", "状態:進行中, 優先:高");
        assert_eq!(says(&doing, &task("closed", "優先:高")), vec!["#1 を閉じた"]);
        assert_eq!(says(&doing, &task("closed", "")), vec!["#1 を閉じた", "#1 から 優先:高 を外した"]);
        assert_eq!(says(&doing, &task("open", "優先:高")), vec!["#1 から 状態:進行中 を外した"]);
        assert_eq!(says(&task("closed", "優先:高"), &task("open", "優先:高, 状態:未整理")), vec!["#1 を開き直した", "#1 の状態を 未整理 に"]);
    }

    // UT-09: 題名・本文・状態・ラベル・担当・マイルストーン・閉じ方・重複の先を変えられる。閉じたら closed_at、開き直したら消える
    #[test]
    fn tasks_can_be_changed_closed_and_reopened() {
        let s = Scratch::new("update");
        let p = project(&s, "game");
        meta::create_milestone(&p, "M", "", None).unwrap();
        let n = make(&p, "ジャンプ");
        let other = make(&p, "跳ぶ");
        let changed = parse(
            &update(
                &p,
                n,
                Changes {
                    title: Some("プレイヤーのジャンプ".into()),
                    body: Some("- [ ] 跳ぶ".into()),
                    labels: Some(vec!["状態:進行中".into()]),
                    assignees: Some(vec!["y0zrin".into()]),
                    milestone: Some(1),
                    ..Default::default()
                },
            )
            .unwrap(),
        );
        assert_eq!((changed["title"].as_str(), changed["body"].as_str()), (Some("プレイヤーのジャンプ"), Some("- [ ] 跳ぶ")));
        assert_eq!(changed["labels"][0]["name"], "状態:進行中");
        assert_eq!(changed["assignees"], json!([{ "login": "y0zrin", "avatar_url": "" }]));
        assert_eq!(changed["milestone"]["number"], 1);
        // マイルストーンを外す（0）
        let removed = parse(&update(&p, n, Changes { milestone: Some(0), ..Default::default() }).unwrap());
        assert!(removed["milestone"].is_null());

        // 重複として閉じる → 開き直す
        let closed = parse(
            &update(&p, n, Changes { state: Some("closed".into()), state_reason: Some("duplicate".into()), duplicate_of: Some(other), ..Default::default() })
                .unwrap(),
        );
        assert_eq!((closed["state"].as_str(), closed["state_reason"].as_str()), (Some("closed"), Some("duplicate")));
        assert!(closed["closed_at"].is_string());
        assert_eq!(read(&p, n).unwrap().get("duplicate_of"), Some(&Value::Number(other.into())));
        // 閉じたまま閉じ方だけを変える
        let planned = parse(&update(&p, n, Changes { state_reason: Some("not_planned".into()), ..Default::default() }).unwrap());
        assert_eq!(planned["state_reason"], "not_planned");
        assert_eq!(read(&p, n).unwrap().get("duplicate_of"), Some(&Value::Null));
        let reopened = parse(&update(&p, n, Changes { state: Some("open".into()), ..Default::default() }).unwrap());
        assert_eq!(reopened["state"], "open");
        assert!(reopened["closed_at"].is_null() && reopened["state_reason"].is_null());

        assert!(update(&p, 99, Changes::default()).is_err());
        assert!(update(&p, n, Changes { title: Some(" ".into()), ..Default::default() }).is_err());
    }

    // UT-10: 壊れた task.md は broken へ移り、ほかのタスクは並ぶ。sub_issues_summary を子から数える
    #[test]
    fn broken_tasks_are_moved_aside_and_children_are_counted() {
        let s = Scratch::new("list");
        let p = project(&s, "game");
        let parent = make(&p, "親");
        let a = make(&p, "子 a");
        let b = make(&p, "子 b");
        let broken = make(&p, "壊れる");
        link(&p, parent, a, true, false).unwrap();
        link(&p, parent, b, true, false).unwrap();
        close(&p, b);
        p.write_text(&rel(broken), "題名だけ（頭の項目がない）").unwrap();

        let open: Json = parse(&list(&p, "open"));
        let numbers: Vec<i64> = open.as_array().unwrap().iter().map(|i| i["number"].as_i64().unwrap()).collect();
        assert_eq!(numbers, vec![a, parent]);
        assert!(!p.path(&rel(broken)).exists());
        assert!(std::fs::read_dir(p.path("broken")).unwrap().count() == 1);
        let summary = &open[1]["sub_issues_summary"];
        assert_eq!(*summary, json!({ "total": 2, "completed": 1, "percent_completed": 50 }));
        assert_eq!(open[0]["parent_issue_url"], format!("https://api.github.com/repos/_local/game/issues/{}", parent));

        let both = parse(&refresh(&p));
        assert_eq!((both["open"].as_array().unwrap().len(), both["closed"].as_array().unwrap().len()), (2, 1));
        // 壊れた番号は使わない
        assert_eq!(make(&p, "次"), broken + 1);
    }

    // 子にする・付け替える・外す。自分や上のタスクは子にできない
    #[test]
    fn sub_issues_can_be_linked_without_loops() {
        let s = Scratch::new("sub");
        let p = project(&s, "game");
        let (top, mid, low, other) = (make(&p, "上"), make(&p, "中"), make(&p, "下"), make(&p, "別"));
        let parent = parse(&link(&p, top, mid, true, false).unwrap());
        assert_eq!(parent["number"], top);
        assert_eq!(parent["sub_issues_summary"]["total"], 1);
        link(&p, mid, low, true, false).unwrap();
        assert!(link(&p, low, top, true, false).unwrap_err().contains("上にある"));
        assert!(link(&p, low, low, true, false).is_err());
        // 付け替えは replace_parent のときだけ
        assert!(link(&p, other, low, true, false).unwrap_err().contains("もう"));
        link(&p, other, low, true, true).unwrap();
        assert_eq!(read(&p, low).unwrap().parent(), Some(other));
        let children: Json = parse(&sub_issues(&p, other).unwrap());
        assert_eq!(children.as_array().unwrap().len(), 1);
        // 外す
        assert!(link(&p, mid, low, false, false).is_err());
        link(&p, other, low, false, false).unwrap();
        assert_eq!(read(&p, low).unwrap().parent(), None);
        assert!(sub_issues(&p, 99).is_err());
    }

    // 手で足した項目は、変えても残る
    #[test]
    fn fields_added_by_hand_stay() {
        let s = Scratch::new("extra");
        let p = project(&s, "game");
        std::fs::create_dir_all(p.path("tasks/3")).unwrap();
        p.write_text("tasks/3/task.md", "---\nnumber: 3\ntitle: 手で書いた\nstate: open\nlabels: [種別:イシュー]\nmemo: あとで\n---\n本文\n").unwrap();
        update(&p, 3, Changes { labels: Some(vec!["優先:低".into()]), ..Default::default() }).unwrap();
        let text = p.read_text("tasks/3/task.md").unwrap().unwrap();
        assert!(text.contains("memo: あとで"), "{}", text);
        assert!(text.ends_with("---\n本文\n"), "{}", text);
    }

    // UT-12: 子にする・付け替える・外すと、子と親の両方の history.jsonl に足される。作る・変えるときも履歴に残る
    #[test]
    fn history_follows_changes_and_sub_issues() {
        let s = Scratch::new("history-tasks");
        let p = project(&s, "game");
        let events = |n: i64| history::read(&p, n).iter().map(|e| e["event"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // 進行中で作ったタスクも、付けた時刻が残る（サイクルタイム）
        let n = parse(&create(&p, "ジャンプ", "", vec!["状態:進行中".into()], None, Some(vec!["y0zrin".into()])).unwrap())["number"].as_i64().unwrap();
        assert_eq!(events(n), vec!["labeled", "assigned"]);
        assert_eq!(history::read(&p, n)[0]["label"]["name"], "状態:進行中");
        // 本文だけ変えても出来事はない。閉じると closed
        update(&p, n, Changes { body: Some("本文".into()), ..Default::default() }).unwrap();
        close(&p, n);
        assert_eq!(events(n), vec!["labeled", "assigned", "closed"]);

        let (a, b, child) = (make(&p, "親 a"), make(&p, "親 b"), make(&p, "子"));
        link(&p, a, child, true, false).unwrap();
        link(&p, b, child, true, true).unwrap();
        link(&p, b, child, false, false).unwrap();
        assert_eq!(events(child), vec!["parent_issue_added", "parent_issue_removed", "parent_issue_added", "parent_issue_removed"]);
        assert_eq!(events(a), vec!["sub_issue_added", "sub_issue_removed"]);
        assert_eq!(events(b), vec!["sub_issue_added", "sub_issue_removed"]);
        assert_eq!(history::read(&p, child)[0]["parent_issue"], json!({ "number": a, "title": "親 a" }));
        assert_eq!(history::read(&p, a)[0]["sub_issue"]["title"], "子");
        // 同じ親に 2 回付けても、1 回分だけ
        link(&p, a, child, true, false).unwrap();
        link(&p, a, child, true, false).unwrap();
        assert_eq!(events(a).len(), 3);
        assert!(history::list(&p, 99).is_err());
    }
}
