//! 変更の履歴（tasks/番号/history.jsonl）。1.1 の基本設計 2.4・詳細設計 2.6・4-4 #159。
//! 1 行に 1 つの出来事を、GitHub のタイムラインと同じ形で書く（画面の IssueTimeline・サイクルタイムがそのまま読む）。
//! 書き足すだけで、前の行は書き換えない
use super::meta::{self, Milestone};
use super::tasks::Task;
use super::{Label, LocalProject};
use serde_json::{json, Map, Value as Json};

fn rel(number: i64) -> String {
    return format!("tasks/{}/history.jsonl", number);
}

/// 出来事に書くラベルの色とマイルストーンの名前（変えたときの labels.yaml・milestones.yaml から）
pub struct Names {
    pub labels: Vec<Label>,
    pub milestones: Vec<Milestone>,
}

impl Names {
    pub fn load(p: &LocalProject) -> Names {
        return Names { labels: meta::labels(p), milestones: meta::milestones(p) };
    }

    fn label(&self, name: &str) -> Json {
        let color = self
            .labels
            .iter()
            .find(|l| l.name.to_lowercase() == name.to_lowercase())
            .map(|l| l.color.clone())
            .unwrap_or_else(|| meta::UNKNOWN_COLOR.to_string());
        return json!({ "name": name, "color": color });
    }

    /// マイルストーンの名前（消したマイルストーンは番号で出す）
    fn milestone(&self, number: i64) -> Json {
        let title = self.milestones.iter().find(|m| m.number == number).map(|m| m.title.clone()).unwrap_or_else(|| number.to_string());
        return json!({ "title": title });
    }
}

/// だれが・いつ（出来事ごとに同じ）
pub struct Stamp<'a> {
    pub actor: &'a str,
    pub at: &'a str,
}

impl Stamp<'_> {
    fn event(&self, kind: &str, key: Option<(&str, Json)>) -> Json {
        let mut e = Map::new();
        e.insert("event".into(), json!(kind));
        e.insert("created_at".into(), json!(self.at));
        e.insert("actor".into(), json!({ "login": self.actor }));
        if let Some((key, value)) = key {
            e.insert(key.into(), value);
        }
        return Json::Object(e);
    }
}

/// 変える前と後から出来事を作る（2.6）。before が None なら作ったとき: 付けたラベル・担当・マイルストーンだけ（GitHub と同じ）。
/// 変わっていなければ空。状態のラベルの付け替えも、外した・付けたの 2 つにする（サイクルタイムは「進行中」を付けた時刻を見る）
pub fn events(names: &Names, before: Option<&Task>, after: &Task, stamp: &Stamp) -> Vec<Json> {
    let mut out = Vec::new();
    let empty: Vec<String> = Vec::new();
    if let Some(b) = before {
        if b.title() != after.title() {
            out.push(stamp.event("renamed", Some(("rename", json!({ "from": b.title(), "to": after.title() })))));
        }
    }
    let (old_labels, new_labels) = (before.map(|b| b.labels()).unwrap_or_else(|| empty.clone()), after.labels());
    for l in old_labels.iter().filter(|l| !new_labels.contains(l)) {
        out.push(stamp.event("unlabeled", Some(("label", names.label(l)))));
    }
    for l in new_labels.iter().filter(|l| !old_labels.contains(l)) {
        out.push(stamp.event("labeled", Some(("label", names.label(l)))));
    }
    let (old_people, new_people) = (before.map(|b| b.assignees()).unwrap_or_else(|| empty.clone()), after.assignees());
    for login in old_people.iter().filter(|x| !new_people.contains(x)) {
        out.push(stamp.event("unassigned", Some(("assignee", json!({ "login": login })))));
    }
    for login in new_people.iter().filter(|x| !old_people.contains(x)) {
        out.push(stamp.event("assigned", Some(("assignee", json!({ "login": login })))));
    }
    let old_milestone = before.and_then(|b| b.milestone());
    if old_milestone != after.milestone() {
        if let Some(m) = old_milestone {
            out.push(stamp.event("demilestoned", Some(("milestone", names.milestone(m)))));
        }
        if let Some(m) = after.milestone() {
            out.push(stamp.event("milestoned", Some(("milestone", names.milestone(m)))));
        }
    }
    let Some(b) = before else {
        return out;
    };
    match (b.is_closed(), after.is_closed()) {
        (false, true) => out.push(stamp.event("closed", Some(("state_reason", json!(after.state_reason()))))),
        (true, false) => out.push(stamp.event("reopened", None)),
        _ => {}
    }
    if after.is_closed() && after.duplicate_of().is_some() && after.duplicate_of() != b.duplicate_of() {
        out.push(stamp.event("marked_as_duplicate", None));
    }
    return out;
}

/// 親子の出来事（sub_issue_added・sub_issue_removed・parent_issue_added・parent_issue_removed）。other は相手のタスク
pub fn relation(kind: &str, other: &Task, stamp: &Stamp) -> Json {
    let key = if kind.starts_with("sub_issue") { "sub_issue" } else { "parent_issue" };
    return stamp.event(kind, Some((key, json!({ "number": other.number, "title": other.title() }))));
}

/// 出来事を書き足す（鍵を取った中で呼ぶ）。前の行はそのまま。UTF-8 で読めないファイルは broken/ へ移して、新しく始める
pub fn append(p: &LocalProject, number: i64, events: &[Json]) -> Result<(), String> {
    if events.is_empty() {
        return Ok(());
    }
    let path = rel(number);
    let mut text = match p.read_text(&path) {
        Ok(text) => text.unwrap_or_default(),
        Err(e) => {
            p.broken(&path, &e);
            String::new()
        }
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for e in events {
        text.push_str(&e.to_string());
        text.push('\n');
    }
    return p.write_text(&path, &text);
}

/// 書き足す。書けなくてもタスクの変更は済んでいるので、エラーにはしない（ログに出す）
pub fn keep(p: &LocalProject, number: i64, events: &[Json]) {
    if let Err(e) = append(p, number, events) {
        eprintln!("#{} の変更の履歴を書けませんでした: {}", number, e);
    }
}

/// 出来事の一覧（書いた順）。読めない行は飛ばす（1 行壊れても、ほかの行は出す）
pub fn read(p: &LocalProject, number: i64) -> Vec<Json> {
    let path = rel(number);
    let text = match p.read_text(&path) {
        Ok(Some(text)) => text,
        Ok(None) => return Vec::new(),
        Err(e) => {
            eprintln!("{}", e);
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        match serde_json::from_str::<Json>(line) {
            Ok(e) if e.get("event").is_some_and(|x| x.is_string()) => out.push(e),
            _ => eprintln!("{} の {} 行目を読めませんでした", path, i + 1),
        }
    }
    return out;
}

/// 画面に返す一覧（JSON の配列）。タスクがなければエラー
pub fn list(p: &LocalProject, number: i64) -> Result<String, String> {
    super::tasks::must_exist(p, number)?;
    return Ok(Json::Array(read(p, number)).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::front;
    use crate::local::tests::Scratch;

    fn task(text: &str) -> Task {
        let (fields, body) = front::parse(text).unwrap();
        return Task { number: 1, fields, body };
    }

    fn names() -> Names {
        let label = |name: &str, color: &str| Label { name: name.into(), color: color.into(), description: String::new() };
        let milestone = |number: i64, title: &str| Milestone {
            number,
            title: title.into(),
            description: String::new(),
            due_on: None,
            state: "open".into(),
            created_at: String::new(),
            closed_at: None,
            extra: Default::default(),
        };
        return Names {
            labels: vec![label("状態:未着手", "c2e0c6"), label("状態:進行中", "0075ca"), label("優先:高", "b60205")],
            milestones: vec![milestone(1, "スプリント1"), milestone(2, "スプリント2")],
        };
    }

    const STAMP: Stamp = Stamp { actor: "y0zrin", at: "2026-10-02T11:00:00+09:00" };

    fn kinds(events: &[Json]) -> Vec<String> {
        return events
            .iter()
            .map(|e| {
                let detail = e["label"]["name"].as_str().or(e["assignee"]["login"].as_str()).or(e["milestone"]["title"].as_str()).unwrap_or("");
                if detail.is_empty() {
                    e["event"].as_str().unwrap().to_string()
                } else {
                    format!("{} {}", e["event"].as_str().unwrap(), detail)
                }
            })
            .collect();
    }

    // UT-11: 変える前と後から出来事を作る。変わっていなければ何も作らない
    #[test]
    fn events_follow_what_changed() {
        let before = task("---\ntitle: ジャンプ\nstate: open\nlabels: [状態:未着手, 優先:高]\nassignees: [y0zrin]\nmilestone: 1\n---\n");
        let after = task("---\ntitle: プレイヤーのジャンプ\nstate: closed\nstate_reason: completed\nlabels: [状態:進行中, 優先:高]\nassignees: [hanako]\nmilestone: 2\n---\n本文");
        let events = events(&names(), Some(&before), &after, &STAMP);
        assert_eq!(
            kinds(&events),
            vec![
                "renamed",
                "unlabeled 状態:未着手",
                "labeled 状態:進行中",
                "unassigned y0zrin",
                "assigned hanako",
                "demilestoned スプリント1",
                "milestoned スプリント2",
                "closed",
            ]
        );
        assert_eq!(events[0]["rename"], json!({ "from": "ジャンプ", "to": "プレイヤーのジャンプ" }));
        assert_eq!(events[2]["label"], json!({ "name": "状態:進行中", "color": "0075ca" }));
        assert_eq!(events[7]["state_reason"], "completed");
        assert_eq!((events[0]["actor"]["login"].as_str(), events[0]["created_at"].as_str()), (Some("y0zrin"), Some(STAMP.at)));

        // 変わっていない（本文だけ変えた）
        let same = task("---\ntitle: ジャンプ\nstate: open\nlabels: [状態:未着手, 優先:高]\nassignees: [y0zrin]\nmilestone: 1\n---\n別の本文");
        assert!(super::events(&names(), Some(&before), &same, &STAMP).is_empty());

        // 重複として閉じる → 開き直す。マイルストーンを外す。知らないラベルは灰色
        let duplicate = task("---\ntitle: ジャンプ\nstate: closed\nstate_reason: duplicate\nduplicate_of: 5\nlabels: [状態:未着手, 優先:高, 工程:作る]\nassignees: [y0zrin]\n---\n");
        let closed = super::events(&names(), Some(&before), &duplicate, &STAMP);
        assert_eq!(kinds(&closed), vec!["labeled 工程:作る", "demilestoned スプリント1", "closed", "marked_as_duplicate"]);
        assert_eq!(closed[0]["label"]["color"], "cccccc");
        assert_eq!(closed[2]["state_reason"], "duplicate");
        let reopened = task("---\ntitle: ジャンプ\nstate: open\nlabels: [状態:未着手, 優先:高, 工程:作る]\nassignees: [y0zrin]\n---\n");
        assert_eq!(kinds(&super::events(&names(), Some(&duplicate), &reopened, &STAMP)), vec!["reopened"]);

        // 作ったとき: 付けたラベル・担当・マイルストーンだけ
        assert_eq!(
            kinds(&super::events(&names(), None, &before, &STAMP)),
            vec!["labeled 状態:未着手", "labeled 優先:高", "assigned y0zrin", "milestoned スプリント1"]
        );
        // 親子
        let parent = relation("parent_issue_added", &task("---\ntitle: 親\n---\n"), &STAMP);
        assert_eq!(parent["parent_issue"], json!({ "number": 1, "title": "親" }));
        assert_eq!(relation("sub_issue_removed", &before, &STAMP)["sub_issue"]["title"], "ジャンプ");
    }

    // UT-13: 書き足すだけで、前の行は変わらない。読めない行は飛ばす
    #[test]
    fn history_is_only_appended() {
        let s = Scratch::new("history");
        let p = LocalProject::create(&s.root.join("work"), "game", "y0zrin").unwrap();
        std::fs::create_dir_all(p.path("tasks/1")).unwrap();
        // 手で書いた・最後に改行がない
        let first = "{\"event\":\"labeled\",\"created_at\":\"2026-10-01T09:00:00+09:00\",\"label\":{\"name\":\"a\",\"color\":\"ffffff\"}}\nこわれた行\n{\"event\":\"reopened\"}";
        p.write_text("tasks/1/history.jsonl", first).unwrap();
        append(&p, 1, &[STAMP.event("closed", Some(("state_reason", json!("completed"))))]).unwrap();
        append(&p, 1, &[]).unwrap();
        append(&p, 1, &[STAMP.event("reopened", None), STAMP.event("renamed", Some(("rename", json!({ "from": "a", "to": "b" }))))]).unwrap();
        let text = p.read_text("tasks/1/history.jsonl").unwrap().unwrap();
        assert!(text.starts_with(&format!("{}\n", first)), "{}", text);
        assert_eq!(text.lines().count(), 6);
        let events = read(&p, 1);
        assert_eq!(kinds(&events), vec!["labeled a", "reopened", "closed", "reopened", "renamed"]);
        assert!(read(&p, 2).is_empty());
    }
}
