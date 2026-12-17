//! ラベル（labels.yaml）とマイルストーン（milestones.yaml）。1.1 の詳細設計 2.4〜2.5・基本設計 2.6・4-3 #158。
//! 画面には GitHub のラベル・マイルストーンと同じ形で返す
use super::record::{self, Done};
use super::{now, tasks, Label, LocalProject};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const LABELS: &str = "labels.yaml";
const MILESTONES: &str = "milestones.yaml";
/// 知らないラベルを付けたときの色（GitHub が作るときと同じ灰色）
pub const UNKNOWN_COLOR: &str = "cccccc";

/// milestones.yaml の 1 件。知らない項目（手で足したもの）は extra に残して、書くときに戻す
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Milestone {
    pub number: i64,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub due_on: Option<String>,
    #[serde(default = "open")]
    pub state: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub closed_at: Option<String>,
    #[serde(flatten)]
    pub extra: serde_yaml::Mapping,
}

fn open() -> String {
    return "open".to_string();
}

// --- 読む・書く ---

/// YAML の一覧を読む。ないときは空。読めないときは broken/ へ移して空（ほかは読み続ける。2.3）
fn read_list<T: for<'de> Deserialize<'de>>(p: &LocalProject, rel: &str) -> Vec<T> {
    let text = match p.read_text(rel) {
        Ok(Some(text)) => text,
        Ok(None) => return Vec::new(),
        Err(e) => {
            p.broken(rel, &e);
            return Vec::new();
        }
    };
    if text.trim().is_empty() {
        return Vec::new();
    }
    return match serde_yaml::from_str::<Option<Vec<T>>>(&text) {
        Ok(list) => list.unwrap_or_default(),
        Err(e) => {
            p.broken(rel, &e.to_string());
            Vec::new()
        }
    };
}

pub fn labels(p: &LocalProject) -> Vec<Label> {
    return read_list(p, LABELS);
}

pub fn milestones(p: &LocalProject) -> Vec<Milestone> {
    return read_list(p, MILESTONES);
}

/// 色の頭の「#」を外し、小文字にそろえる（GitHub と同じ形）
fn clean_color(color: &str) -> String {
    return color.trim().trim_start_matches('#').to_lowercase();
}

fn same_name(a: &str, b: &str) -> bool {
    return a.to_lowercase() == b.to_lowercase();
}

/// 付けたラベルのうち、labels.yaml にないものを灰色で足す（鍵を取った中で呼ぶ。2.3）。足したら true
pub fn ensure_labels(p: &LocalProject, names: &[String]) -> Result<bool, String> {
    let mut list = labels(p);
    let mut added = false;
    for name in names {
        if !name.trim().is_empty() && !list.iter().any(|l| same_name(&l.name, name)) {
            list.push(Label { name: name.clone(), color: UNKNOWN_COLOR.to_string(), description: String::new() });
            added = true;
        }
    }
    if added {
        p.write_yaml(LABELS, &list)?;
    }
    return Ok(added);
}

// --- 画面に返す形 ---

pub fn label_json(l: &Label) -> Value {
    return json!({ "name": l.name, "color": clean_color(&l.color), "description": l.description });
}

/// マイルストーンごとの、開いているタスクと閉じたタスクの数
pub fn counts(all: &[tasks::Task], number: i64) -> (usize, usize) {
    let mine: Vec<&tasks::Task> = all.iter().filter(|t| t.milestone() == Some(number)).collect();
    let closed = mine.iter().filter(|t| t.is_closed()).count();
    return (mine.len() - closed, closed);
}

pub fn milestone_json(m: &Milestone, all: &[tasks::Task]) -> Value {
    let (open_issues, closed_issues) = counts(all, m.number);
    return json!({
        "id": m.number,
        "number": m.number,
        "title": m.title,
        "description": m.description,
        "due_on": m.due_on,
        "state": m.state,
        "open_issues": open_issues,
        "closed_issues": closed_issues,
        "created_at": m.created_at,
        "closed_at": m.closed_at,
    });
}

// --- ラベル ---

pub fn list_labels(p: &LocalProject) -> String {
    return Value::Array(labels(p).iter().map(label_json).collect()).to_string();
}

pub fn create_label(p: &LocalProject, name: &str, color: &str, description: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("ラベルの名前を入れてください".to_string());
    }
    let label = Label { name: name.to_string(), color: clean_color(color), description: description.to_string() };
    p.locked(|| -> Result<(), String> {
        let mut list = labels(p);
        if list.iter().any(|l| same_name(&l.name, name)) {
            return Err(format!("ラベル「{}」はもうあります", name));
        }
        list.push(label.clone());
        p.write_yaml(LABELS, &list)?;
        record::noted(p, &[Done::LabelCreated(name)]);
        return Ok(());
    })?;
    return Ok(label_json(&label).to_string());
}

/// 名前・色・説明を変える。名前を変えたら、付けているタスクのラベルも変える（GitHub と同じ）
pub fn update_label(p: &LocalProject, current: &str, new_name: &str, color: &str, description: &str) -> Result<String, String> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err("ラベルの名前を入れてください".to_string());
    }
    let label = Label { name: new_name.to_string(), color: clean_color(color), description: description.to_string() };
    p.locked(|| -> Result<(), String> {
        let mut list = labels(p);
        let at = list.iter().position(|l| same_name(&l.name, current)).ok_or_else(|| format!("ラベル「{}」が見つかりません", current))?;
        if !same_name(current, new_name) && list.iter().any(|l| same_name(&l.name, new_name)) {
            return Err(format!("ラベル「{}」はもうあります", new_name));
        }
        let old = list[at].name.clone();
        list[at] = label.clone();
        p.write_yaml(LABELS, &list)?;
        if old != new_name {
            tasks::rename_label_everywhere(p, &old, Some(new_name))?;
        }
        record::noted(p, &[Done::LabelChanged(new_name)]);
        return Ok(());
    })?;
    return Ok(label_json(&label).to_string());
}

/// ラベルを消す。付けているタスクからも外す（GitHub と同じ）
pub fn delete_label(p: &LocalProject, name: &str) -> Result<String, String> {
    p.locked(|| -> Result<(), String> {
        let mut list = labels(p);
        let at = list.iter().position(|l| same_name(&l.name, name)).ok_or_else(|| format!("ラベル「{}」が見つかりません", name))?;
        let old = list.remove(at).name;
        p.write_yaml(LABELS, &list)?;
        tasks::rename_label_everywhere(p, &old, None)?;
        record::noted(p, &[Done::LabelDeleted(&old)]);
        return Ok(());
    })?;
    return Ok(String::new());
}

/// 既定の 7 つを入れる（もうあるものはそのまま）。返す文は GitHub のときと同じ形
pub fn setup_labels(p: &LocalProject) -> Result<String, String> {
    let (created, skipped) = p.locked(|| -> Result<(usize, usize), String> {
        let mut list = labels(p);
        let (mut created, mut skipped) = (0, 0);
        for (name, color, description) in crate::DEFAULT_LABELS {
            if list.iter().any(|l| same_name(&l.name, name)) {
                skipped += 1;
            } else {
                list.push(Label { name: name.to_string(), color: clean_color(color), description: description.to_string() });
                created += 1;
            }
        }
        if created > 0 {
            p.write_yaml(LABELS, &list)?;
            record::noted(p, &[Done::LabelsSetUp]);
        }
        return Ok((created, skipped));
    })?;
    return Ok(format!("作成: {}個, スキップ(既存): {}個", created, skipped));
}

// --- マイルストーン ---

/// 開いているマイルストーン（GitHub の一覧と同じく、開いているものだけ）。数はタスクから数える
pub fn list_milestones(p: &LocalProject) -> String {
    let all = tasks::all(p);
    return Value::Array(milestones(p).iter().filter(|m| m.state != "closed").map(|m| milestone_json(m, &all)).collect()).to_string();
}

/// 閉じたマイルストーン（マイルストーンの画面の段に出す。6-23 #381）
pub fn list_closed_milestones(p: &LocalProject) -> String {
    let all = tasks::all(p);
    return Value::Array(milestones(p).iter().filter(|m| m.state == "closed").map(|m| milestone_json(m, &all)).collect()).to_string();
}

/// 次の番号: `max(next_milestone, いちばん大きい番号 + 1)`（2.4）
fn next_milestone(next: i64, list: &[Milestone]) -> i64 {
    return next.max(list.iter().map(|m| m.number).max().unwrap_or(0) + 1).max(1);
}

pub fn create_milestone(p: &LocalProject, title: &str, description: &str, due_on: Option<String>) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("マイルストーンの名前を入れてください".to_string());
    }
    let made = p.locked(|| -> Result<Milestone, String> {
        let mut manifest = p.manifest()?;
        let mut list = milestones(p);
        if list.iter().any(|m| m.title == title) {
            return Err(format!("マイルストーン「{}」はもうあります", title));
        }
        let m = Milestone {
            number: next_milestone(manifest.next_milestone, &list),
            title: title.to_string(),
            description: description.to_string(),
            due_on: due_on.filter(|d| !d.trim().is_empty()),
            state: open(),
            created_at: now(),
            closed_at: None,
            extra: serde_yaml::Mapping::new(),
        };
        list.push(m.clone());
        p.write_yaml(MILESTONES, &list)?;
        manifest.next_milestone = m.number + 1;
        p.save_manifest(&manifest)?;
        record::noted(p, &[Done::MilestoneCreated(title)]);
        return Ok(m);
    })?;
    return Ok(milestone_json(&made, &[]).to_string());
}

/// 変える・閉じる・開き直す。None は変えない。due_on が空の文字なら期限を外す
pub fn update_milestone(
    p: &LocalProject,
    number: i64,
    title: Option<String>,
    description: Option<String>,
    due_on: Option<String>,
    state: Option<String>,
) -> Result<String, String> {
    let changed = p.locked(|| -> Result<Milestone, String> {
        let mut list = milestones(p);
        let m = list.iter_mut().find(|m| m.number == number).ok_or_else(|| format!("マイルストーン {} が見つかりません", number))?;
        // 閉じた（Some(true)）・開き直した（Some(false)）
        let mut closed = None;
        if let Some(t) = title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            m.title = t.to_string();
        }
        if let Some(d) = description {
            m.description = d;
        }
        if let Some(d) = due_on {
            m.due_on = Some(d).filter(|d| !d.trim().is_empty());
        }
        match state.as_deref() {
            Some("closed") if m.state != "closed" => {
                m.state = "closed".to_string();
                m.closed_at = Some(now());
                closed = Some(true);
            }
            Some("open") if m.state == "closed" => {
                m.state = open();
                m.closed_at = None;
                closed = Some(false);
            }
            _ => {}
        }
        let m = m.clone();
        p.write_yaml(MILESTONES, &list)?;
        let done = match closed {
            Some(true) => Done::MilestoneClosed(&m.title),
            Some(false) => Done::MilestoneReopened(&m.title),
            None => Done::MilestoneChanged(&m.title),
        };
        record::noted(p, &[done]);
        return Ok(m);
    })?;
    return Ok(milestone_json(&changed, &tasks::all(p)).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    fn project(s: &Scratch) -> LocalProject {
        return LocalProject::create(&s.root.join("work"), "work", "y0zrin").unwrap();
    }

    fn names(p: &LocalProject) -> Vec<String> {
        return labels(p).into_iter().map(|l| l.name).collect();
    }

    // UT-15: ラベルを作る・名前と色を変える・消す。setup で 7 つ入る（もうあるものはそのまま）
    #[test]
    fn labels_can_be_made_changed_and_deleted() {
        let s = Scratch::new("labels");
        let p = project(&s);
        assert_eq!(labels(&p).len(), 7);
        assert_eq!(setup_labels(&p).unwrap(), "作成: 0個, スキップ(既存): 7個");

        let made: Value = serde_json::from_str(&create_label(&p, "工程:企画", "#ABCDEF", "企画の段").unwrap()).unwrap();
        assert_eq!(made, json!({ "name": "工程:企画", "color": "abcdef", "description": "企画の段" }));
        assert!(create_label(&p, "工程:企画", "000000", "").unwrap_err().contains("もうあります"));

        // 名前を変えると、付けているタスクも変わる
        tasks::create(&p, "企画書", "", vec!["工程:企画".into(), "優先:高".into()], None, None).unwrap();
        update_label(&p, "工程:企画", "工程:計画", "112233", "").unwrap();
        assert!(names(&p).contains(&"工程:計画".to_string()));
        assert_eq!(labels(&p).iter().find(|l| l.name == "工程:計画").map(|l| l.color.as_str()), Some("112233"));
        assert_eq!(tasks::read(&p, 1).unwrap().labels(), vec!["工程:計画", "優先:高"]);

        // 消すと、タスクからも外れる
        delete_label(&p, "工程:計画").unwrap();
        assert!(!names(&p).contains(&"工程:計画".to_string()));
        assert_eq!(tasks::read(&p, 1).unwrap().labels(), vec!["優先:高"]);
        assert!(delete_label(&p, "ない").is_err());

        // まとめて作ると、消したものだけ戻る。もうあるもの（色と説明を変えたもの）はそのまま
        delete_label(&p, "優先:低").unwrap();
        update_label(&p, "優先:中", "優先:中", "000000", "変えた").unwrap();
        assert_eq!(setup_labels(&p).unwrap(), "作成: 1個, スキップ(既存): 6個");
        assert_eq!(labels(&p).len(), 7);
        assert!(names(&p).contains(&"優先:低".to_string()));
        let mid = labels(&p).into_iter().find(|l| l.name == "優先:中").unwrap();
        assert_eq!((mid.color.as_str(), mid.description.as_str()), ("000000", "変えた"));

        // 空から入れると 7 つ
        p.write_text("labels.yaml", "[]").unwrap();
        assert_eq!(setup_labels(&p).unwrap(), "作成: 7個, スキップ(既存): 0個");
        assert_eq!(labels(&p).len(), 7);
    }

    // UT-16: マイルストーンを作る（番号が進む）・変える・閉じる・開き直す。一覧は開いているものだけ
    #[test]
    fn milestones_can_be_made_changed_closed_and_reopened() {
        let s = Scratch::new("milestones");
        let p = project(&s);
        let one: Value = serde_json::from_str(&create_milestone(&p, "スプリント1", "敵", Some("2026-10-08T00:00:00Z".into())).unwrap()).unwrap();
        assert_eq!((one["number"].as_i64(), one["due_on"].as_str(), one["open_issues"].as_i64()), (Some(1), Some("2026-10-08T00:00:00Z"), Some(0)));
        let two: Value = serde_json::from_str(&create_milestone(&p, "スプリント2", "", None).unwrap()).unwrap();
        assert_eq!(two["number"], 2);
        assert_eq!(p.manifest().unwrap().next_milestone, 3);

        // 数はタスクから
        tasks::create(&p, "a", "", vec![], Some(1), None).unwrap();
        let b: Value = serde_json::from_str(&tasks::create(&p, "b", "", vec![], Some(1), None).unwrap()).unwrap();
        tasks::update(&p, b["number"].as_i64().unwrap(), tasks::Changes { state: Some("closed".into()), ..Default::default() }).unwrap();
        let list: Value = serde_json::from_str(&list_milestones(&p)).unwrap();
        assert_eq!((list[0]["open_issues"].as_i64(), list[0]["closed_issues"].as_i64()), (Some(1), Some(1)));

        // 変える（期限を外す）・閉じる・開き直す
        let changed: Value = serde_json::from_str(&update_milestone(&p, 1, Some("スプリント1（敵）".into()), None, Some(String::new()), None).unwrap()).unwrap();
        assert_eq!((changed["title"].as_str(), changed["due_on"].is_null()), (Some("スプリント1（敵）"), true));
        let closed: Value = serde_json::from_str(&update_milestone(&p, 1, None, None, None, Some("closed".into())).unwrap()).unwrap();
        assert_eq!(closed["state"], "closed");
        assert!(closed["closed_at"].is_string());
        let list: Value = serde_json::from_str(&list_milestones(&p)).unwrap();
        assert_eq!(list.as_array().unwrap().iter().map(|m| m["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![2]);
        let reopened: Value = serde_json::from_str(&update_milestone(&p, 1, None, None, None, Some("open".into())).unwrap()).unwrap();
        assert_eq!((reopened["state"].as_str(), reopened["closed_at"].is_null()), (Some("open"), true));
        assert!(update_milestone(&p, 9, None, None, None, None).is_err());
    }

    // 手で足した項目は、書き直しても残る
    #[test]
    fn milestones_keep_fields_added_by_hand() {
        let s = Scratch::new("milestones-extra");
        let p = project(&s);
        p.write_text(MILESTONES, "- number: 4\n  title: 発表会\n  memo: 体育館\n").unwrap();
        update_milestone(&p, 4, Some("発表会（体育館）".into()), None, None, None).unwrap();
        let text = p.read_text(MILESTONES).unwrap().unwrap();
        assert!(text.contains("memo: 体育館"), "{}", text);
        assert_eq!(milestones(&p)[0].title, "発表会（体育館）");
        // 番号は、ファイルの中のいちばん大きい番号の次
        let made: Value = serde_json::from_str(&create_milestone(&p, "次", "", None).unwrap()).unwrap();
        assert_eq!(made["number"], 5);
    }
}
