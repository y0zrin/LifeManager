//! 日誌の人ごとのノート（journal/日付/ログイン名.md）と、日報の文。
//! 画面の src/lib/journalNotes.ts・dailyReport.ts・journalMembers.ts と同じ形。同じ見本（src/lib/fixtures/journal.json）を両方のテストで読む（UT-140）
use chrono::{DateTime, Datelike, Local, NaiveDate};
use serde_json::{json, Value};

const PLAN_HEAD: &str = "## 明日の予定";

/// 番号と題のあるもの（終えたタスク・メモ・明日の予定）
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub number: i64,
    pub title: String,
    /// 終えたのではなく閉じたタスクの、閉じ方（重複・予定なし）
    pub how: &'static str,
}

impl Item {
    pub fn new(number: i64, title: &str) -> Item {
        Item { number, title: title.to_string(), how: "" }
    }

    pub fn of(issue: &Value) -> Item {
        let how = match issue["state_reason"].as_str() {
            Some("duplicate") => "重複",
            Some("not_planned") => "予定なし",
            _ => "",
        };
        Item { number: issue["number"].as_i64().unwrap_or(0), title: issue["title"].as_str().unwrap_or("").to_string(), how }
    }

    fn text(&self) -> String {
        if self.how.is_empty() {
            self.title.clone()
        } else {
            format!("{}（{}）", self.title, self.how)
        }
    }

    pub fn json(&self) -> Value {
        json!({ "number": self.number, "title": self.text() })
    }
}

/// 「- [#12] 題」の行
fn plan_line(line: &str) -> Option<Item> {
    let rest = line.trim_start().strip_prefix(['-', '*'])?;
    let (number, title) = rest.trim_start().strip_prefix("[#").filter(|_| rest.starts_with(char::is_whitespace))?.split_once(']')?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(Item::new(number.parse().ok()?, title.trim()))
}

fn is_heading(line: &str) -> bool {
    let rest = line.trim_start_matches('#');
    (1..=6).contains(&(line.len() - rest.len())) && rest.starts_with(char::is_whitespace)
}

/// 人のファイルの中身を、ノートと明日の予定に分ける（最後の「## 明日の予定」から、次の見出しまでが予定）
pub fn split(body: &str) -> (String, Vec<Item>) {
    let body = body.replace("\r\n", "\n");
    let lines: Vec<&str> = body.split('\n').collect();
    let Some(at) = lines.iter().rposition(|l| l.trim() == PLAN_HEAD) else { return (body.trim().to_string(), Vec::new()) };
    let end = (at + 1..lines.len()).find(|i| is_heading(lines[*i])).unwrap_or(lines.len());
    let mut plan: Vec<Item> = Vec::new();
    for item in lines[at + 1..end].iter().filter_map(|l| plan_line(l)) {
        if !plan.iter().any(|p| p.number == item.number) {
            plan.push(item);
        }
    }
    let note: Vec<&str> = lines[..at].iter().chain(&lines[end..]).copied().collect();
    (note.join("\n").trim().to_string(), plan)
}

/// ノートと明日の予定から、人のファイルの中身を作る
pub fn build(note: &str, plan: &[Item]) -> String {
    let text = note.replace("\r\n", "\n").trim().to_string();
    if plan.is_empty() {
        return text;
    }
    let list: Vec<String> = plan.iter().map(|p| format!("- [#{}] {}", p.number, p.title.split_whitespace().collect::<Vec<_>>().join(" ")).trim_end().to_string()).collect();
    format!("{}{}{}\n{}", text, if text.is_empty() { "" } else { "\n\n" }, PLAN_HEAD, list.join("\n"))
}

/// 同じ人の同じ日の、2 つのノートをつなぐ（GitHub へ移すとき、移した先にもうあったとき）。もう入っていれば None
pub fn join(first: &str, second: &str) -> Option<String> {
    let ((note, plan), (more, more_plan)) = (split(first), split(second));
    let new: Vec<Item> = more_plan.into_iter().filter(|p| !plan.iter().any(|x| x.number == p.number)).collect();
    let add = if note.contains(&more) { String::new() } else { more };
    if add.is_empty() && new.is_empty() {
        return None;
    }
    let note = [note, add].into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join("\n\n");
    Some(build(&note, &[plan, new].concat()))
}

/// 「2026-10-02（金）」
fn day_label(date: &str) -> String {
    match NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        Ok(d) => format!("{}（{}）", date, ["日", "月", "火", "水", "木", "金", "土"][d.weekday().num_days_from_sunday() as usize]),
        Err(_) => date.to_string(),
    }
}

/// 1 人の 1 日
#[derive(Debug, Default)]
pub struct Day {
    pub date: String,
    pub person: String,
    pub note: String,
    pub plan: Vec<Item>,
    pub done: Vec<Item>,
    pub memos: Vec<Item>,
    pub in_progress: usize,
}

impl Day {
    pub fn json(&self) -> Value {
        let items = |list: &[Item]| list.iter().map(Item::json).collect::<Vec<_>>();
        json!({
            "date": self.date, "person": self.person, "note": self.note, "plan": items(&self.plan),
            "done": items(&self.done), "memos": items(&self.memos), "in_progress": self.in_progress,
        })
    }

    /// 日誌の Markdown（ファイルで出す形）
    pub fn markdown(&self) -> String {
        let items = |list: &[Item]| -> Vec<String> {
            if list.is_empty() {
                return vec!["- なし".into()];
            }
            list.iter().map(|i| format!("- [#{}] {}", i.number, i.text())).collect()
        };
        let mut lines = vec![format!("# {} {}", day_label(&self.date), self.person).trim_end().to_string(), String::new()];
        let note = self.note.replace("\r\n", "\n").trim().to_string();
        if !note.is_empty() {
            lines.extend(["## ノート".into(), note, String::new()]);
        }
        if !self.plan.is_empty() {
            lines.push(PLAN_HEAD.into());
            lines.extend(items(&self.plan));
            lines.push(String::new());
        }
        lines.push("## 完了".into());
        lines.extend(items(&self.done));
        lines.extend([String::new(), "## メモ".into()]);
        lines.extend(items(&self.memos));
        lines.extend([String::new(), "## 統計".into(), format!("- 完了: {}", self.done.len()), format!("- 進行中: {}", self.in_progress), String::new()]);
        lines.join("\n")
    }

    /// 日報の文（ないものは行を出さない）
    pub fn report(&self) -> String {
        let names = |list: &[Item]| list.iter().map(|i| format!("#{} {}", i.number, i.text())).collect::<Vec<_>>().join("、");
        let mut lines = vec![format!("【日報】{} {}", day_label(&self.date), self.person).trim_end().to_string()];
        let note = self.note.replace("\r\n", "\n").trim().to_string();
        if !note.is_empty() {
            lines.push(format!("ノート:{}{}", if note.contains('\n') { "\n" } else { " " }, note));
        }
        for (head, list) in [("終えたタスク", &self.done), ("作ったメモ", &self.memos)] {
            if !list.is_empty() {
                lines.push(format!("{}: {}", head, names(list)));
            }
        }
        if self.in_progress > 0 {
            lines.push(format!("進行中: {} 件", self.in_progress));
        }
        if !self.plan.is_empty() {
            lines.push(format!("明日の予定: {}", names(&self.plan)));
        }
        lines.join("\n")
    }
}

/// この PC の時刻での日付
fn local_day(iso: &Value) -> String {
    iso.as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|t| t.with_timezone(&Local).format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// その人の、その日の動き（終えたタスク・作ったメモ・進行中の数）。login が None なら人で絞らない（ローカルのみのプロジェクト）
pub fn member_day(all: &[Value], login: Option<&str>, date: &str) -> (Vec<Item>, Vec<Item>, usize) {
    let labeled = |i: &Value, name: &str| i["labels"].as_array().is_some_and(|l| l.iter().any(|l| l["name"] == name));
    let mine = |i: &Value| login.is_none_or(|me| i["assignees"].as_array().is_some_and(|a| a.iter().any(|a| a["login"] == me)));
    let closed = |i: &Value| i["state"] == "closed";
    let mut list: Vec<&Value> = all.iter().collect();
    list.sort_by_key(|i| i["number"].as_i64());
    let done = list.iter().filter(|i| closed(i) && local_day(&i["closed_at"]) == date && !labeled(i, "種別:メモ") && mine(i)).map(|i| Item::of(i)).collect();
    let memos = list.iter().filter(|i| labeled(i, "種別:メモ") && local_day(&i["created_at"]) == date && login.is_none_or(|me| i["user"]["login"] == me)).map(|i| Item::of(i)).collect();
    let in_progress = list.iter().filter(|i| !closed(i) && labeled(i, "状態:進行中") && mine(i)).count();
    (done, memos, in_progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-140（1.1 単体テスト仕様書）: 日誌のノートと日報を、画面と同じ形で読み書きする（変更 23）。画面の側は src/lib/marks.test.ts
    #[test]
    fn writes_the_journal_like_the_screen_does() {
        let f: Value = serde_json::from_str(include_str!("../../../src/lib/fixtures/journal.json")).unwrap();
        let items = |v: &Value| -> Vec<Item> { v.as_array().unwrap().iter().map(Item::of).collect() };
        for c in f["notes"].as_array().unwrap() {
            let (note, plan) = split(c["body"].as_str().unwrap());
            assert_eq!((json!(note), &plan), (c["note"].clone(), &items(&c["plan"])), "{}", c["name"]);
            assert_eq!(build(&note, &plan), c["built"].as_str().unwrap(), "{}", c["name"]);
        }
        for c in f["days"].as_array().unwrap() {
            let i = &c["input"];
            let text = |k: &str| i[k].as_str().unwrap().to_string();
            let day = Day {
                date: text("date"),
                person: text("user"),
                note: text("notes"),
                plan: items(&i["plan"]),
                done: items(&i["done"]),
                memos: items(&i["memos"]),
                in_progress: i["inProgress"].as_u64().unwrap() as usize,
            };
            assert_eq!(json!(day.markdown().split('\n').collect::<Vec<_>>()), c["journal"], "{}", c["name"]);
            assert_eq!(json!(day.report().split('\n').collect::<Vec<_>>()), c["report"], "{}", c["name"]);
        }
    }

    #[test]
    fn joins_two_notes_of_the_same_day() {
        let a = "朝\n\n## 明日の予定\n- [#1] 走る";
        let b = "夜\n\n## 明日の予定\n- [#1] 走る\n- [#2] 跳ぶ\n";
        let joined = join(a, b).unwrap();
        assert_eq!(joined, "朝\n\n夜\n\n## 明日の予定\n- [#1] 走る\n- [#2] 跳ぶ");
        assert_eq!(join(&joined, b), None);
        assert_eq!(join("", "夜").as_deref(), Some("夜"));
    }

    #[test]
    fn picks_what_the_person_did_that_day() {
        let at = |h: u32| Local::now().date_naive().and_hms_opt(h, 0, 0).unwrap().and_local_timezone(Local).unwrap().to_rfc3339();
        let today = Local::now().format("%Y-%m-%d").to_string();
        let one = |n: i64, state: &str, label: &str, who: &str, by: &str| {
            json!({ "number": n, "title": format!("t{}", n), "state": state, "closed_at": if state == "closed" { json!(at(1)) } else { Value::Null }, "created_at": at(0),
                "labels": [{ "name": label }], "assignees": [{ "login": who }], "user": { "login": by } })
        };
        let all = vec![
            one(5, "closed", "種別:バグ", "a", "b"),
            one(3, "closed", "種別:イシュー", "b", "a"),
            one(4, "closed", "種別:メモ", "a", "a"),
            one(6, "open", "状態:進行中", "a", "a"),
        ];
        let numbers = |l: &[Item]| l.iter().map(|i| i.number).collect::<Vec<_>>();
        let (done, memos, doing) = member_day(&all, Some("a"), &today);
        assert_eq!((numbers(&done), numbers(&memos), doing), (vec![5], vec![4], 1));
        let (done, _, _) = member_day(&all, None, &today);
        assert_eq!(numbers(&done), [3, 5]);
        assert_eq!(member_day(&all, Some("a"), "2020-01-01").0, []);
    }
}
