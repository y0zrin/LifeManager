//! プロジェクト（使うリポジトリ）と、そのメンバー
use crate::cli::project::{list, Project};
use crate::cli::spec::{Args, Danger, Fail, Reply, Spec, REPO};
use crate::cli::{payload, view};
use crate::local;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const TABLE: &[Spec] = &[
    Spec {
        name: "project list",
        words: &[],
        about: "アプリに登録してあるプロジェクトを表示する",
        opts: &[],
        danger: Danger::Read,
        covers: &["list_projects", "load_local_folders"],
        run: |_| Box::pin(projects()),
    },
    Spec {
        name: "project members",
        words: &[],
        about: "担当者にできる人を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["list_collaborators"],
        run: |a| Box::pin(members(a)),
    },
];

async fn projects() -> Result<Reply, Fail> {
    let folders: HashMap<String, String> = serde_json::from_str(&crate::load_local_folders()?).unwrap_or_default();
    let items: Vec<Value> = crate::read_projects()
        .iter()
        .map(|p| {
            let (owner, repo) = (p["owner"].as_str().unwrap_or(""), p["repo"].as_str().unwrap_or(""));
            let full = format!("{}/{}", owner, repo);
            let is_local = local::is_local(owner);
            let folder = if is_local { p["path"].as_str().map(String::from) } else { folder_of(&folders, &full) };
            json!({ "repo": full, "name": p["name"], "local_only": is_local, "folder": folder, "migrated_to": p["migrated_to"] })
        })
        .collect();
    let lines: Vec<String> = items
        .iter()
        .map(|p| {
            let folder = p["folder"].as_str().map(|f| format!("  {}", f)).unwrap_or_default();
            format!("{}{}{}", p["repo"].as_str().unwrap_or(""), if p["local_only"] == true { "（この PC だけ）" } else { "" }, folder)
        })
        .collect();
    let text = if lines.is_empty() { "プロジェクトはまだありません".to_string() } else { lines.join("\n") };
    Ok(Reply::json(Value::Array(items)).text(text))
}

/// 作業フォルダ（持ち主と名前の大文字・小文字は区別しない）
fn folder_of(folders: &HashMap<String, String>, full: &str) -> Option<String> {
    folders.iter().find(|(k, _)| k.eq_ignore_ascii_case(full)).map(|(_, v)| v.clone())
}

async fn members(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let got = crate::list_collaborators(p.host.clone(), p.session.clone(), p.owner.clone(), p.repo.clone()).await.map_err(|e| payload::describe_error(&e))?;
    let logins: Vec<String> = list(&got)?.iter().filter_map(|m| view::text(m, "login")).collect();
    Ok(Reply::json(json!(logins)).text(logins.join("\n")))
}
