//! ラベル・マイルストーン・テンプレート
use crate::cli::project::{list, Project};
use crate::cli::spec::{one, usage, Args, Danger, Fail, Reply, Spec, REPO};
use crate::cli::{payload, view};
use serde_json::{json, Value};

pub const TABLE: &[Spec] = &[
    Spec {
        name: "label list",
        words: &[],
        about: "ラベルの一覧を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["list_labels"],
        run: |a| Box::pin(labels(a)),
    },
    Spec {
        name: "milestone list",
        words: &[],
        about: "マイルストーンの一覧を表示する",
        opts: &[REPO, one("--state", "open|closed|all", "開いているもの（省略したとき）・閉じたもの・全部")],
        danger: Danger::Read,
        covers: &["list_milestones", "list_closed_milestones"],
        run: |a| Box::pin(milestones(a)),
    },
    Spec {
        name: "template list",
        words: &[],
        about: "タスクのテンプレートを表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["list_issue_templates"],
        run: |a| Box::pin(templates(a)),
    },
];

async fn labels(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let all: Vec<Value> = list(&crate::list_labels(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?)?.iter().map(view::label).collect();
    let lines: Vec<String> = all.iter().filter_map(|l| view::text(l, "name")).collect();
    Ok(Reply::json(Value::Array(all)).text(lines.join("\n")))
}

async fn milestones(args: Args) -> Result<Reply, Fail> {
    let state = args.get("--state").unwrap_or_else(|| "open".into());
    if !["open", "closed", "all"].contains(&state.as_str()) {
        return usage(format!("--state は open・closed・all のどれかです（{} は使えません）", state));
    }
    let p = Project::open(&args)?;
    let mut all: Vec<Value> = Vec::new();
    if state != "closed" {
        let (h, s, o, r) = p.parts();
        all.extend(list(&crate::list_milestones(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?)?);
    }
    if state != "open" {
        let (h, s, o, r) = p.parts();
        all.extend(list(&crate::list_closed_milestones(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?)?);
    }
    let all: Vec<Value> = all.iter().map(view::milestone).collect();
    let lines: Vec<String> = all
        .iter()
        .map(|m| {
            let count = |k: &str| m[k].as_u64().unwrap_or(0);
            let due = view::text(m, "due").map(|d| format!("  〜{}", d)).unwrap_or_default();
            format!("{} {}  {}/{}{}", m["number"], m["title"].as_str().unwrap_or(""), count("closed_issues"), count("closed_issues") + count("open_issues"), due)
        })
        .collect();
    Ok(Reply::json(Value::Array(all)).text(lines.join("\n")))
}

async fn templates(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let all = crate::list_issue_templates(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?;
    let lines: Vec<String> = all.iter().map(|t| format!("{}  {}", t.file, t.name)).collect();
    Ok(Reply::json(json!(all)).text(lines.join("\n")))
}
