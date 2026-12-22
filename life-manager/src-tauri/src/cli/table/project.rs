//! プロジェクト（使うリポジトリ・この PC だけのプロジェクト）と、そのメンバー
use crate::cli::project::{account_session, list, on_event, parse, parse_repo, Project};
use crate::cli::spec::{flag, one, required, usage, Args, Danger, Fail, Opt, Reply, Spec, REPO};
use crate::cli::{payload, view};
use crate::host::Host;
use crate::local;
use serde_json::{json, Value};
use std::collections::HashMap;

const FOLDER: Opt = required("--folder", "フォルダ", "作品のフォルダ");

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
        name: "project info",
        words: &[],
        about: "プロジェクトの様子（公開か・開いているタスクの数・作業フォルダなど。この PC だけのプロジェクトでは、データのフォルダと記録の様子）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["repo_card", "local_info"],
        run: |a| Box::pin(info(a)),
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
    Spec {
        name: "project available",
        words: &[],
        about: "GitHub にある、Life Manager で使えるリポジトリを表示する",
        opts: &[],
        danger: Danger::Read,
        covers: &["list_user_repos", "list_installations"],
        run: |_| Box::pin(available()),
    },
    Spec {
        name: "project add",
        words: &["OWNER/REPO"],
        about: "GitHub のリポジトリを、アプリのプロジェクトの一覧に追加する",
        opts: &[one("--folder", "フォルダ", "この PC の作業フォルダ（クローンしてある場所）")],
        danger: Danger::Write,
        covers: &["add_project"],
        run: |a| Box::pin(add(a)),
    },
    Spec {
        name: "project folder",
        words: &[],
        about: "この PC の作業フォルダ（クローンしてある場所）を表示する・決める",
        opts: &[REPO, one("--set", "フォルダ", "このフォルダにする"), flag("--clear", "決めてあるフォルダを外す（フォルダの中身は残る）")],
        danger: Danger::Write,
        covers: &["set_local_folder"],
        run: |a| Box::pin(folder(a)),
    },
    Spec {
        name: "project remove",
        words: &[],
        about: "プロジェクトをアプリの一覧から外す（リポジトリとフォルダは残る。このプロジェクトだけのトークンは消える）",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["remove_project"],
        run: |a| Box::pin(remove(a)),
    },
    Spec {
        name: "project create-repo",
        words: &["名前"],
        about: "自分の GitHub に新しいリポジトリを作って、プロジェクトの一覧に追加する",
        opts: &[flag("--public", "公開にする（省略すると非公開）")],
        danger: Danger::Confirm,
        covers: &["create_my_repo"],
        run: |a| Box::pin(create_repo(a)),
    },
    Spec {
        name: "project create-local",
        words: &["名前"],
        about: "GitHub を使わない、この PC だけのプロジェクトを作る（データは作品のフォルダの .lifemanager に置く）",
        opts: &[FOLDER, flag("--git-init", "作品のフォルダを git のリポジトリにする")],
        danger: Danger::Write,
        covers: &["local_create", "local_probe"],
        run: |a| Box::pin(create_local(a)),
    },
    Spec {
        name: "project open-local",
        words: &[],
        about: "もうある、この PC だけのプロジェクト（.lifemanager のあるフォルダ）を一覧に追加する",
        opts: &[FOLDER],
        danger: Danger::Write,
        covers: &["local_open"],
        run: |a| Box::pin(open_local(a)),
    },
    Spec {
        name: "project migrate-plan",
        words: &[],
        about: "この PC だけのプロジェクトを GitHub へ移すときの、移すものの数と、前に移しかけた先を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["local_migrate_plan"],
        run: |a| Box::pin(migrate_plan(a)),
    },
    Spec {
        name: "project migrate",
        words: &[],
        about: "この PC だけのプロジェクトのタスクと日誌を、GitHub のリポジトリへ移す（元のプロジェクトは読むだけになる）",
        opts: &[REPO, required("--to", "OWNER/REPO", "移す先のリポジトリ（コミットが 1 つ以上あるもの）")],
        danger: Danger::Confirm,
        covers: &["local_migrate"],
        run: |a| Box::pin(migrate(a)),
    },
];

fn explain(e: String) -> String {
    payload::describe_error(&e)
}

async fn projects() -> Result<Reply, Fail> {
    let folders = folders()?;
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
            format!("{}{}{}", p["repo"].as_str().unwrap_or(""), if p["local_only"] == true { "  [この PC だけ]" } else { "" }, folder)
        })
        .collect();
    let text = if lines.is_empty() { "プロジェクトはまだありません".to_string() } else { lines.join("\n") };
    Ok(Reply::json(Value::Array(items)).text(text))
}

fn folders() -> Result<HashMap<String, String>, Fail> {
    Ok(serde_json::from_str(&crate::load_local_folders()?).unwrap_or_default())
}

/// 作業フォルダ（持ち主と名前の大文字・小文字は区別しない）
fn folder_of(folders: &HashMap<String, String>, full: &str) -> Option<String> {
    folders.iter().find(|(k, _)| k.eq_ignore_ascii_case(full)).map(|(_, v)| v.clone())
}

/// プロジェクトの作業フォルダ（この PC だけのプロジェクトは、作品のフォルダ）。決まっていなければ None
pub fn folder_for(p: &Project) -> Result<Option<String>, Fail> {
    folder_by(&p.owner, &p.repo)
}

pub fn folder_by(owner: &str, repo: &str) -> Result<Option<String>, Fail> {
    if local::is_local(owner) {
        let all = crate::read_projects();
        let found = all.iter().find(|x| x["owner"].as_str() == Some(owner) && x["repo"].as_str() == Some(repo));
        return Ok(found.and_then(|x| x["path"].as_str()).map(String::from));
    }
    Ok(folder_of(&folders()?, &format!("{}/{}", owner, repo)))
}

/// 一覧の中の、このプロジェクト（名前の大文字・小文字は、GitHub と同じく区別しない）
fn listed(owner: &str, repo: &str) -> Option<(String, String)> {
    let all = crate::read_projects();
    let text = |p: &Value, k: &str| p[k].as_str().unwrap_or("").to_string();
    all.iter().map(|p| (text(p, "owner"), text(p, "repo"))).find(|(o, r)| o.eq_ignore_ascii_case(owner) && r.eq_ignore_ascii_case(repo))
}

async fn info(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let mut json = if p.is_local() {
        json!(crate::local_info(p.host.clone(), p.session.clone(), p.repo.clone()).await?)
    } else {
        let mut card = crate::github::cards::repo_card(p.session.clone(), p.owner.clone(), p.repo.clone()).await.map_err(explain)?;
        if let Some(c) = card.as_object_mut() {
            c.remove("faces");
        }
        card["folder"] = json!(folder_of(&folders()?, &p.full()));
        card["url"] = json!(format!("https://github.com/{}", p.full()));
        card
    };
    json["repo"] = json!(p.full());
    Ok(Reply::json(json))
}

async fn members(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let got = crate::list_collaborators(p.host.clone(), p.session.clone(), p.owner.clone(), p.repo.clone()).await.map_err(explain)?;
    let logins: Vec<String> = list(&got)?.iter().filter_map(|m| view::text(m, "login")).collect();
    Ok(Reply::json(json!(logins)).text(logins.join("\n")))
}

async fn available() -> Result<Reply, Fail> {
    let session = account_session()?;
    let repos: Vec<Value> = list(&crate::list_user_repos(session.clone()).await.map_err(explain)?)?
        .iter()
        .map(|r| json!({ "repo": r["full_name"], "private": r["private"], "url": r["html_url"], "in_list": r["full_name"].as_str().and_then(|f| f.split_once('/')).is_some_and(|(o, n)| listed(o, n).is_some()) }))
        .collect();
    // 自分で作ったトークンで入っているときは、Life Manager App を入れた先は読めない
    let accounts: Vec<Value> = match crate::list_installations(session).await {
        Ok(text) => list(&text)?.iter().map(|i| json!({ "login": i["account"]["login"], "repositories": i["repository_selection"], "settings_url": i["html_url"] })).collect(),
        Err(_) => Vec::new(),
    };
    let lines: Vec<String> = repos
        .iter()
        .map(|r| format!("{}{}{}", r["repo"].as_str().unwrap_or(""), if r["private"] == true { "（非公開）" } else { "" }, if r["in_list"] == true { "  一覧にある" } else { "" }))
        .collect();
    Ok(Reply::json(json!({ "repos": repos, "accounts": accounts })).text(lines.join("\n")))
}

/// 作業フォルダの書き方をそろえる（ないフォルダは断る）
pub fn existing_folder(path: &str) -> Result<String, Fail> {
    let full = std::path::absolute(path.trim()).map_err(|e| format!("{} を読めませんでした: {}", path, e))?;
    if !full.is_dir() {
        return Err(format!("フォルダ {} がありません", full.display()).into());
    }
    Ok(full.display().to_string())
}

async fn add(args: Args) -> Result<Reply, Fail> {
    let (owner, repo) = parse_repo(&args.words[0])?;
    if local::is_local(&owner) {
        return usage("この PC だけのプロジェクトは、project open-local --folder で追加してください");
    }
    let folder = args.get("--folder").map(|f| existing_folder(&f)).transpose()?;
    let (full, already) = register(&owner, &repo, folder.clone()).await?;
    let reply = Reply::json(json!({ "repo": full, "folder": folder, "already": already }));
    Ok(reply.text(&full).note(if already { format!("{} は、もう一覧にあります", full) } else { format!("{} を一覧に追加しました", full) }))
}

/// プロジェクトの一覧に追加して、作業フォルダを決める。GitHub での名前と、もう一覧にあったかを返す
pub async fn register(owner: &str, repo: &str, folder: Option<String>) -> Result<(String, bool), Fail> {
    // 読めるリポジトリかを確認し、名前の大文字・小文字を GitHub のものにそろえる
    let Some(client) = account_session()?.lock().await.clone() else { return Err("ログインの鍵を読めませんでした".into()) };
    let found = parse(&client.get_repo(owner, repo).await.map_err(explain)?)?;
    let Some((owner, repo)) = found["full_name"].as_str().and_then(|f| f.split_once('/')).map(|(o, r)| (o.to_string(), r.to_string())) else {
        return Err(format!("{}/{} を読めませんでした", owner, repo).into());
    };
    let full = format!("{}/{}", owner, repo);
    let already = listed(&owner, &repo).is_some();
    if !already {
        crate::add_project(owner.clone(), repo.clone(), full.clone(), None)?;
    }
    if folder.is_some() {
        crate::set_local_folder(owner, repo, folder)?;
    }
    Ok((full, already))
}

async fn folder(args: Args) -> Result<Reply, Fail> {
    let (owner, repo) = parse_repo(&args.need("--repo"))?;
    let full = format!("{}/{}", owner, repo);
    let set = args.get("--set");
    if set.is_some() && args.has("--clear") {
        return usage("--set と --clear は、どちらか 1 つを指定してください");
    }
    if local::is_local(&owner) && (set.is_some() || args.has("--clear")) {
        return usage("この PC だけのプロジェクトのフォルダは変えられません。動かしたフォルダは project open-local --folder で追加してください");
    }
    let mut now = folder_of(&folders()?, &full);
    if set.is_some() || args.has("--clear") {
        let to = set.map(|f| existing_folder(&f)).transpose()?;
        let (owner, repo) = listed(&owner, &repo).unwrap_or((owner, repo));
        crate::set_local_folder(owner, repo, to.clone())?;
        now = to;
    }
    Ok(Reply::json(json!({ "repo": full, "folder": now })).text(now.unwrap_or_else(|| format!("作業フォルダは決まっていません。クローンしてあれば project folder --repo {} --set フォルダ で決め、なければ git clone {} --to 親のフォルダ で作れます", full, full))))
}

async fn remove(args: Args) -> Result<Reply, Fail> {
    let (owner, repo) = parse_repo(&args.need("--repo"))?;
    let Some((owner, repo)) = listed(&owner, &repo) else { return Err(format!("{}/{} は、一覧にありません", owner, repo).into()) };
    crate::remove_project(owner.clone(), repo.clone())?;
    if local::is_local(&owner) {
        crate::set_local_folder(owner.clone(), repo.clone(), None)?;
    }
    Ok(Reply::json(json!({ "repo": format!("{}/{}", owner, repo), "removed": true })).text(format!("{}/{} を一覧から外しました", owner, repo)))
}

async fn create_repo(args: Args) -> Result<Reply, Fail> {
    let made = parse(&crate::create_my_repo(account_session()?, args.words[0].clone(), !args.has("--public")).await.map_err(explain)?)?;
    let Some((owner, repo)) = made["full_name"].as_str().and_then(|f| f.split_once('/')) else {
        return Err("リポジトリの名前が返ってきませんでした。GitHub の画面で確認してください".into());
    };
    let full = format!("{}/{}", owner, repo);
    crate::add_project(owner.into(), repo.into(), full.clone(), None)?;
    let reply = Reply::json(json!({ "repo": full, "private": made["private"], "url": made["html_url"] })).text(format!("{} {}", full, made["html_url"].as_str().unwrap_or("")));
    Ok(reply.note(format!("{}を作って、一覧に追加しました", if made["private"] == true { "非公開のリポジトリ" } else { "公開のリポジトリ" })))
}

fn local_reply(entry: &Value, note: &str) -> Reply {
    let full = format!("{}/{}", local::LOCAL_OWNER, entry["repo"].as_str().unwrap_or(""));
    Reply::json(json!({ "repo": full, "folder": entry["path"], "local_only": true })).text(&full).note(note)
}

async fn create_local(args: Args) -> Result<Reply, Fail> {
    let folder = std::path::absolute(args.need("--folder")).map_err(|e| format!("フォルダを読めませんでした: {}", e))?;
    let there = local::projects::probe(&folder);
    if there.exists {
        return Err(format!("{} には、もうプロジェクト「{}」があります。使うときは project open-local --folder で追加してください", there.root, there.name).into());
    }
    let entry = crate::local_add(&folder.display().to_string(), Some((&args.words[0], args.has("--git-init"))))?;
    Ok(local_reply(&entry, "この PC だけのプロジェクトを作りました"))
}

async fn open_local(args: Args) -> Result<Reply, Fail> {
    let entry = crate::local_add(&existing_folder(&args.need("--folder"))?, None)?;
    Ok(local_reply(&entry, "この PC だけのプロジェクトを一覧に追加しました"))
}

/// --repo が、この PC だけのプロジェクトか
fn local_name(args: &Args) -> Result<String, Fail> {
    match parse_repo(&args.need("--repo"))? {
        (owner, name) if local::is_local(&owner) => Ok(name),
        (owner, name) => usage(format!("{}/{} は GitHub のプロジェクトです。この PC だけのプロジェクト（_local/名前）を指定してください", owner, name)),
    }
}

async fn migrate_plan(args: Args) -> Result<Reply, Fail> {
    let name = local_name(&args)?;
    Ok(Reply::json(parse(&crate::local_migrate_plan(Host::headless(on_event), Default::default(), name).await?)?))
}

async fn migrate(args: Args) -> Result<Reply, Fail> {
    let name = local_name(&args)?;
    let (owner, repo) = parse_repo(&args.need("--to"))?;
    if local::is_local(&owner) {
        return usage("--to は、GitHub のリポジトリを OWNER/REPO の形で指定してください");
    }
    // 移している途中で止まっても、同じコマンドをもう一度実行すると続きから進む
    let done = parse(&crate::local_migrate(Host::headless(on_event), Default::default(), name.clone(), owner.clone(), repo.clone()).await.map_err(explain)?)?;
    let full = format!("{}/{}", owner, repo);
    let mut reply = Reply::json(json!({ "repo": full, "from": format!("_local/{}", name), "tasks": done["tasks"], "kept": done["kept"] })).text(&full);
    reply = reply.note(format!("「{}」を {} へ移しました（タスク {} 件）", name, full, done["tasks"]));
    let kept: Vec<&str> = done["kept"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).collect();
    if !kept.is_empty() {
        reply = reply.note(format!("移した先にもうあったので、送らなかった設定: {}", kept.join("・")));
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_folder_without_minding_the_case() {
        let folders = HashMap::from([("Y0zrin/Game".to_string(), "D:/game".to_string())]);
        assert_eq!(folder_of(&folders, "y0zrin/game").as_deref(), Some("D:/game"));
        assert_eq!(folder_of(&folders, "y0zrin/other"), None);
        assert!(existing_folder("Z:/ない/フォルダ").is_err());
        assert!(!existing_folder(".").unwrap().ends_with('.'));
    }
}
