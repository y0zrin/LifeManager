#[cfg(not(target_os = "android"))]
pub mod cli;
mod credential;
mod data;
#[cfg(windows)]
mod frame_guard;
mod git;
mod github;
mod host;
mod journal;
mod local;
mod manual;
mod marks;
mod notice_window;
mod notify;
mod offline;
mod process_lock;
mod scheduler;
mod tokens;

use credential::CredentialEntry as Entry;
use github::client::GitHubClient;
use host::{Host, Session};

// --- 認証 ---

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

// --- リポジトリ設定 ---

#[tauri::command]
fn set_repo_config(owner: String, repo: String) -> Result<String, String> {
    let owner_entry =
        Entry::new("life-manager", "github-owner").map_err(|e| e.to_string())?;
    owner_entry
        .set_password(&owner)
        .map_err(|e| e.to_string())?;

    let repo_entry =
        Entry::new("life-manager", "github-repo").map_err(|e| e.to_string())?;
    repo_entry
        .set_password(&repo)
        .map_err(|e| e.to_string())?;

    return Ok(String::from("リポジトリ設定を保存しました"));
}

#[tauri::command]
fn load_repo_config() -> Result<String, String> {
    let owner_entry =
        Entry::new("life-manager", "github-owner").map_err(|e| e.to_string())?;
    let owner = owner_entry.get_password().unwrap_or_default();

    let repo_entry =
        Entry::new("life-manager", "github-repo").map_err(|e| e.to_string())?;
    let repo = repo_entry.get_password().unwrap_or_default();

    let json = format!(r#"{{"owner":"{}","repo":"{}"}}"#, owner, repo);
    return Ok(json);
}

// --- プロジェクト管理 ---

#[tauri::command]
fn list_projects() -> Result<String, String> {
    let entry = Entry::new("life-manager", "projects").map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(json) => Ok(json),
        Err(_) => Ok("[]".to_string()),
    }
}

/// キーチェーンのプロジェクトの一覧
fn read_projects() -> Vec<serde_json::Value> {
    let json = Entry::new("life-manager", "projects").ok().and_then(|e| e.get_password().ok()).unwrap_or_default();
    return serde_json::from_str(&json).unwrap_or_default();
}

fn write_projects(projects: &[serde_json::Value]) -> Result<String, String> {
    let json = serde_json::to_string(projects).map_err(|e| e.to_string())?;
    Entry::new("life-manager", "projects").map_err(|e| e.to_string())?.set_password(&json).map_err(|e| e.to_string())?;
    return Ok(json);
}

// --- ローカルのプロジェクト（GitHub を使わない。1.1・4-2 #157） ---

/// 選んだフォルダの様子（もう .lifemanager があるか・git か・名前）
#[tauri::command]
async fn local_probe(path: String) -> Result<local::projects::Probe, String> {
    return Ok(local::projects::probe(std::path::Path::new(path.trim())));
}

/// 一覧（キーチェーン）を、アプリとコマンドの両方から同時に書き換えないための鍵
fn projects_lock() -> Option<std::fs::File> {
    return process_lock::hold("projects");
}

/// ローカルのプロジェクトを作る（git_init なら先に git init -b main）。一覧に足し、作業フォルダにも入れ、開くプロジェクトにする
#[tauri::command]
async fn local_create(path: String, name: String, git_init: bool) -> Result<String, String> {
    let entry = local_add(&path, Some((&name, git_init)))?;
    set_repo_config(local::LOCAL_OWNER.to_string(), entry["repo"].as_str().unwrap_or_default().to_string())?;
    return Ok(entry.to_string());
}

/// ローカルのプロジェクトを作って（new が None なら、もうあるものを開いて）、一覧に足す。一覧の 1 件を返す
fn local_add(path: &str, new: Option<(&str, bool)>) -> Result<serde_json::Value, String> {
    let _lock = projects_lock();
    let (list, root) = (read_projects(), std::path::Path::new(path.trim()));
    let entry = match new {
        Some((name, git_init)) => local::projects::create(root, name, git_init, &list)?,
        None => local::projects::open(root, &list)?,
    };
    register_local(list, &entry)?;
    return Ok(entry);
}

/// もう .lifemanager があるフォルダを開く（別の PC へコピーしたときなど）。一覧に足し、開くプロジェクトにする
#[tauri::command]
async fn local_open(path: String) -> Result<String, String> {
    let entry = local_add(&path, None)?;
    set_repo_config(local::LOCAL_OWNER.to_string(), entry["repo"].as_str().unwrap_or_default().to_string())?;
    return Ok(entry.to_string());
}

/// このプロジェクト（この PC だけ）の様子: 作品のフォルダ・データのフォルダ・記録・使う人（設定 → 接続。4-7 #161）
#[tauri::command]
async fn local_info(app: Host, state: Session, name: String) -> Result<local::Info, String> {
    return match data::backend_for(&app, &state, local::LOCAL_OWNER, &name).await? {
        data::Backend::Local(p) => Ok(local::info(&p)),
        data::Backend::GitHub(_) => Err(local::folder_missing(&name)),
    };
}

/// GitHub へ移すものの数と、前に移しかけた先（確かめる段。L-11・4-9 #163）
#[tauri::command]
async fn local_migrate_plan(app: Host, state: Session, name: String) -> Result<String, String> {
    let p = match data::backend_for(&app, &state, local::LOCAL_OWNER, &name).await? {
        data::Backend::Local(p) => p,
        data::Backend::GitHub(_) => return Err(local::folder_missing(&name)),
    };
    let progress = local::migrate::read_progress(&p)?;
    return Ok(serde_json::json!({
        "plan": local::migrate::plan(&p),
        "root": p.root.display().to_string(),
        "progress": progress.map(|g| serde_json::json!({ "owner": g.owner, "repo": g.repo, "done": g.done, "finished": g.finished_at.is_some() })),
    })
    .to_string());
}

/// GitHub へ移す（続きからも。L-11・4-9 #163）。段ごとに migrate-progress（{ step, done, total }）を出す。
/// 終わったら、GitHub のプロジェクトを一覧と作業フォルダ（同じ作品のフォルダ）に足し、ローカルのプロジェクトに移した印（migrated）を付ける
#[tauri::command]
async fn local_migrate(
    app: Host,
    state: Session,
    name: String,
    owner: String,
    repo: String,
) -> Result<String, String> {
    let p = match data::backend_for(&app, &state, local::LOCAL_OWNER, &name).await? {
        data::Backend::Local(p) => p,
        data::Backend::GitHub(_) => return Err(local::folder_missing(&name)),
    };
    let _migrating = process_lock::hold_or(&process_lock::name_of("migrate", &p.data), "このプロジェクトは、今、ほかで GitHub へ移しているところです")?;
    // 移すのはローカルのプロジェクトを開いているとき（今のクライアントはない）なので、いつものトークンで作る（6-10 #371）
    let client = account_client(&state).await.map_err(|_| "GitHub でログインしていません。ログインしてから、もう一度移してください".to_string())?;
    // 担当は、移す人の GitHub のアカウントにする（ローカルの名前は GitHub のアカウントとは限らない）
    let me: serde_json::Value = serde_json::from_str(&client.get_authenticated_user().await?).map_err(|e| e.to_string())?;
    let login = me["login"].as_str().unwrap_or_default().to_string();
    let remote = local::migrate::GitHubRemote { client: &client, owner: &owner, repo: &repo };
    let emitter = app.clone();
    let report = move |step: &str, done: usize, total: usize| {
        let _ = emitter.emit("migrate-progress", serde_json::json!({ "step": step, "done": done, "total": total }));
    };
    let progress = local::migrate::run(&p, &remote, &owner, &repo, &login, &report).await?;
    let projects_lock = projects_lock();
    let mut list = read_projects();
    let same = |e: &serde_json::Value| {
        local::projects::kind_of(e) == "github"
            && e["owner"].as_str().map_or(false, |o| o.eq_ignore_ascii_case(&owner))
            && e["repo"].as_str().map_or(false, |r| r.eq_ignore_ascii_case(&repo))
    };
    if !list.iter().any(same) {
        list.push(serde_json::json!({ "owner": owner, "repo": repo, "name": format!("{}/{}", owner, repo) }));
    }
    local::projects::mark_migrated(&mut list, &name, &progress.target());
    write_projects(&list)?;
    drop(projects_lock);
    set_local_folder(owner.clone(), repo.clone(), Some(p.root.display().to_string()))?;
    // Discord の Webhook はこの PC にプロジェクトごとに置いてあるので、移した先にまだなければ写す（通知の設定は config で移る）
    if notify::discord::load_webhook_url_for_project(&owner, &repo).is_none() {
        if let Some(url) = notify::discord::load_webhook_url_for_project(local::LOCAL_OWNER, &name) {
            let _ = notify::share::set_own(&owner, &repo, Some(&url));
        }
    }
    return Ok(serde_json::json!({ "owner": owner, "repo": repo, "tasks": progress.tasks.len(), "kept": progress.kept }).to_string());
}

/// ローカルのプロジェクトを一覧（なければ足す）と、作業フォルダ（_local/名前）に入れる
fn register_local(mut list: Vec<serde_json::Value>, entry: &serde_json::Value) -> Result<(), String> {
    let name = entry["repo"].as_str().unwrap_or_default().to_string();
    let path = entry["path"].as_str().unwrap_or_default().to_string();
    if !list.iter().any(|p| local::projects::kind_of(p) == "local" && p["repo"].as_str() == Some(name.as_str())) {
        list.push(entry.clone());
        write_projects(&list)?;
    }
    set_local_folder(local::LOCAL_OWNER.to_string(), name, Some(path))?;
    return Ok(());
}

#[tauri::command]
fn add_project(owner: String, repo: String, name: String, token: Option<String>) -> Result<String, String> {
    let _lock = projects_lock();
    let entry = Entry::new("life-manager", "projects").map_err(|e| e.to_string())?;
    let mut projects: Vec<serde_json::Value> = match entry.get_password() {
        Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
        Err(_) => Vec::new(),
    };

    // 重複チェック
    let exists = projects.iter().any(|p| {
        p.get("owner").and_then(|v| v.as_str()) == Some(&owner)
            && p.get("repo").and_then(|v| v.as_str()) == Some(&repo)
    });

    if !exists {
        projects.push(serde_json::json!({
            "owner": owner,
            "repo": repo,
            "name": name
        }));
        let json = serde_json::to_string(&projects).map_err(|e| e.to_string())?;
        entry.set_password(&json).map_err(|e| e.to_string())?;
    }

    // プロジェクト専用のトークン（入れたときだけ）
    if let Some(t) = token.filter(|t| !t.trim().is_empty()) {
        tokens::set_project(&owner, &repo, &tokens::clean(&t)?)?;
    }

    let result = serde_json::to_string(&projects).map_err(|e| e.to_string())?;
    Ok(result)
}

#[tauri::command]
fn remove_project(owner: String, repo: String) -> Result<String, String> {
    let _lock = projects_lock();
    let entry = Entry::new("life-manager", "projects").map_err(|e| e.to_string())?;
    let mut projects: Vec<serde_json::Value> = match entry.get_password() {
        Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
        Err(_) => Vec::new(),
    };

    projects.retain(|p| {
        !(p.get("owner").and_then(|v| v.as_str()) == Some(&owner)
            && p.get("repo").and_then(|v| v.as_str()) == Some(&repo))
    });

    let json = serde_json::to_string(&projects).map_err(|e| e.to_string())?;
    entry.set_password(&json).map_err(|e| e.to_string())?;

    // プロジェクトのトークンも削除
    tokens::clear_project(&owner, &repo);

    Ok(json)
}

// --- ローカルのフォルダ（PC で git を操作する場所） ---
// PC ごとに違う値なので、その PC のキーチェーンに {"owner/repo": "フォルダ"} の形で持つ。
// プロジェクト一覧に登録していないリポジトリでも設定できるように、一覧とは別に保存する

#[tauri::command]
fn load_local_folders() -> Result<String, String> {
    let entry = Entry::new("life-manager", "local-folders").map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(json) => Ok(json),
        Err(_) => Ok("{}".to_string()),
    }
}

/// フォルダを保存する。None や空文字なら設定を外す。保存後の一覧を返す
#[tauri::command]
fn set_local_folder(owner: String, repo: String, path: Option<String>) -> Result<String, String> {
    let _lock = process_lock::hold("folders");
    let entry = Entry::new("life-manager", "local-folders").map_err(|e| e.to_string())?;
    let mut folders: serde_json::Map<String, serde_json::Value> = match entry.get_password() {
        Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
        Err(_) => serde_json::Map::new(),
    };

    let key = format!("{}/{}", owner, repo);
    match path.filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            folders.insert(key, serde_json::Value::String(p));
        }
        None => {
            folders.remove(&key);
        }
    }

    let json = serde_json::to_string(&folders).map_err(|e| e.to_string())?;
    entry.set_password(&json).map_err(|e| e.to_string())?;
    Ok(json)
}

/// GitHub にあるブランチ・タグ・コミットから履歴を作る（スマホ版や、作業フォルダのない PC のブランチ画面・全体図）
#[tauri::command]
async fn github_history(
    state: Session,
    owner: String,
    repo: String,
) -> Result<git::history::History, String> {
    // API を何度も呼ぶので、ほかの操作を待たせないよう、クライアントを複製してすぐにロックを離す
    let client = {
        let guard = state.lock().await;
        guard.as_ref().ok_or("トークンが未設定です")?.clone()
    };
    return github::history::read_history(&client, &owner, &repo).await;
}

/// GitHub にある 1 つのコミットの内容（作業フォルダのないときの「変更内容を見る」。形は git_show と同じ）
#[tauri::command]
async fn github_commit_detail(
    state: Session,
    owner: String,
    repo: String,
    hash: String,
) -> Result<github::history::CommitDetail, String> {
    let client = {
        let guard = state.lock().await;
        guard.as_ref().ok_or("トークンが未設定です")?.clone()
    };
    return github::history::commit_detail(&client, &owner, &repo, &hash).await;
}

#[tauri::command]
async fn switch_project(
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    // ローカルのプロジェクトは、トークンを求めない。GitHub には問い合わせない（クライアントは外す。1.3）
    if local::is_local(&owner) {
        *state.lock().await = None;
        set_repo_config(owner.clone(), repo.clone())?;
        return Ok(format!("プロジェクトを切り替えました: {}/{}", owner, repo));
    }
    // プロジェクト専用のトークン → なければいつものトークン
    let client = client_for(&owner, &repo)
        .ok_or_else(|| String::from("トークンがありません。GitHub にログインするか、設定 → 接続 でトークンを入れてください。"))?;

    // 開いてすぐの操作もチームの Discord に通知できるように、共有しているつなぎ先を読んでおく
    let (reader, o, r) = (client.clone(), owner.clone(), repo.clone());
    tauri::async_runtime::spawn(async move { notify::share::refresh(&reader, &o, &r).await });

    // GitHubClientを更新
    let mut guard = state.lock().await;
    *guard = Some(client);

    // アクティブプロジェクトとして保存
    let owner_entry = Entry::new("life-manager", "github-owner").map_err(|e| e.to_string())?;
    owner_entry.set_password(&owner).map_err(|e| e.to_string())?;
    let repo_entry = Entry::new("life-manager", "github-repo").map_err(|e| e.to_string())?;
    repo_entry.set_password(&repo).map_err(|e| e.to_string())?;

    return Ok(format!("プロジェクトを切り替えました: {}/{}", owner, repo));
}

#[tauri::command]
async fn set_project_token(
    state: Session,
    owner: String,
    repo: String,
    token: String,
) -> Result<String, String> {
    tokens::set_project(&owner, &repo, &tokens::clean(&token)?)?;
    // 今開いているプロジェクトなら、使うトークンもすぐ差し替える
    reload_active_client(&state).await;
    return Ok("プロジェクトのトークンを保存しました".to_string());
}

#[tauri::command]
fn has_project_token(owner: String, repo: String) -> Result<bool, String> {
    Ok(tokens::project_token(&owner, &repo).is_some())
}

/// プロジェクト専用のトークンを外す（いつものトークンを使うようになる）
#[tauri::command]
async fn clear_project_token(
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    tokens::clear_project(&owner, &repo);
    reload_active_client(&state).await;
    Ok("いつものトークンを使うようにしました".to_string())
}

/// いつものトークンを入れる（貼ったトークンの前後の空白は外す）
#[tauri::command]
async fn set_token(
    state: Session,
    token: String,
) -> Result<String, String> {
    tokens::set_default(&tokens::clean(&token)?)?;
    // 今のプロジェクトに専用のトークンがあれば、そちらを使い続ける
    reload_active_client(&state).await;
    return Ok(String::from("トークンを設定しました"));
}

#[tauri::command]
async fn load_token(
    state: Session,
) -> Result<String, String> {
    // 前のセットアップが、いつものトークンを最初のプロジェクト専用にも入れていたのを外す
    tokens::drop_duplicate_project_tokens(&project_list());
    // ログインの鍵は、期限が近ければここで新しくする（この PC で使う期限が過ぎていたら消えて、ログインし直しになる）
    let _ = tokens::fresh_default().await;
    // ローカルのプロジェクトを開いているなら、トークンがなくても開く（GitHub には問い合わせない。1.3）
    if tokens::active_project().map(|(owner, _)| local::is_local(&owner)).unwrap_or(false) {
        *state.lock().await = None;
        return Ok(String::from("ローカルのプロジェクトを開きました"));
    }
    let client = active_client().ok_or_else(|| String::from("トークンがありません"))?;
    let mut guard = state.lock().await;
    *guard = Some(client);
    return Ok(String::from("トークンをロードしました"));
}

/// 登録しているプロジェクト（持ち主・名前）
fn project_list() -> Vec<(String, String)> {
    let json = Entry::new("life-manager", "projects").ok().and_then(|e| e.get_password().ok()).unwrap_or_default();
    serde_json::from_str::<Vec<serde_json::Value>>(&json)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| Some((p["owner"].as_str()?.to_string(), p["repo"].as_str()?.to_string())))
        .collect()
}

/// プロジェクトで使うクライアント（専用のトークン → いつもの）。いつものは、ログインの鍵が新しくなっても使い続けられる形で作る
fn client_for(owner: &str, repo: &str) -> Option<GitHubClient> {
    if let Some(token) = tokens::project_token(owner, repo) {
        return Some(GitHubClient::new(token));
    }
    tokens::default_token().map(GitHubClient::following_default)
}

/// 今開いているプロジェクトで使うクライアント。ローカルのプロジェクトは GitHub を使わないので None（1.3）
fn active_client() -> Option<GitHubClient> {
    match tokens::active_project() {
        Some((owner, _)) if local::is_local(&owner) => None,
        Some((owner, repo)) => client_for(&owner, &repo),
        None => tokens::default_token().map(GitHubClient::following_default),
    }
}

/// 今開いているプロジェクトで使うトークンで、クライアントを作り直す（トークンがなければ外す）
async fn reload_active_client(state: &Session) {
    let mut guard = state.lock().await;
    *guard = active_client();
}

// --- GitHub でログイン（デバイスフロー）・トークンの確認 ---

/// 「GitHub でログイン」に使う GitHub App の Client ID（秘密ではない）。空なら、ログインは使えない（トークンで入る）
#[tauri::command]
fn auth_client_id() -> String {
    github::auth::CLIENT_ID.to_string()
}

/// Life Manager App を入れる画面（初回の「使用するリポジトリを選ぶ」・2 つ目からの「リポジトリを追加する」）
#[tauri::command]
fn auth_install_url() -> String {
    github::auth::install_url()
}

/// この PC で使う期限が来て、ログインの鍵を消したか（1 回だけ true を返す。最初の画面で知らせる）
#[tauri::command]
fn take_login_notice() -> bool {
    tokens::take_expired_notice()
}

/// ログインを始める（画面に出すコードをもらう）
#[tauri::command]
async fn auth_start() -> Result<github::auth::DeviceCode, String> {
    github::auth::start().await
}

/// 許可されたかを確かめる。許可されたら、いつものトークンとしてしまい、今のプロジェクトで使う。
/// days は、この PC で使う日数（過ぎたらログインし直し）
#[tauri::command]
async fn auth_poll(
    state: Session,
    device_code: String,
    days: Option<u32>,
) -> Result<github::auth::Poll, String> {
    let (poll, tokens) = github::auth::poll(&device_code).await?;
    if let Some(tokens) = tokens {
        tokens::save_login(&tokens, days)?;
        reload_active_client(&state).await;
    }
    Ok(poll)
}

/// ログアウト（学校の PC などで使い終わったとき）。この PC から、いつものトークンもプロジェクト専用のトークンも消す
/// （どれも、だれかの合鍵なので）。使うリポジトリの一覧は、login のアカウントの分としてしまうので、
/// 次に同じアカウントでログインすれば続きから使え、別の人には前の人の一覧が出ない
#[tauri::command]
async fn sign_out(state: Session, login: Option<String>) -> Result<String, String> {
    if let Some(login) = login.as_deref() {
        tokens::put_away_projects(login)?;
    }
    tokens::clear_default();
    for (owner, repo) in project_list() {
        tokens::clear_project(&owner, &repo);
    }
    let mut guard = state.lock().await;
    *guard = None;
    Ok("ログアウトしました".to_string())
}

// --- アカウントの切り替え（この PC でログインしたアカウントをしまっておき、入れ替える） ---

/// 切り替えの一覧に出す、しまってあるアカウント
#[derive(serde::Serialize)]
struct AccountSummary {
    login: String,
    avatar_url: Option<String>,
    /// 使うリポジトリ（owner/repo。見出しに出す）
    projects: Vec<String>,
}

#[tauri::command]
fn list_accounts() -> Vec<AccountSummary> {
    tokens::saved_accounts()
        .into_iter()
        .map(|a| AccountSummary {
            projects: tokens::saved_projects_of(&a.login).into_iter().map(|(o, r)| format!("{}/{}", o, r)).collect(),
            login: a.login,
            avatar_url: a.avatar_url,
        })
        .collect()
}

/// 今のアカウントをしまう（別のアカウントを足すとき。そのあとログインの画面になる）
#[tauri::command]
async fn stash_account(
    state: Session,
    login: String,
    avatar_url: Option<String>,
) -> Result<(), String> {
    tokens::stash_active(&login, avatar_url)?;
    reload_active_client(&state).await;
    Ok(())
}

/// しまってあるアカウントに切り替える（今のアカウントはしまう）
#[tauri::command]
async fn switch_account(
    state: Session,
    current: String,
    current_avatar: Option<String>,
    target: String,
) -> Result<(), String> {
    if !tokens::has_saved_keys(&target) {
        return Err(format!("{} の鍵がこの PC にありません。「別のアカウントを追加」からログインしてください", target));
    }
    tokens::stash_active(&current, current_avatar)?;
    if let Err(e) = tokens::restore(&target) {
        // 切り替えられなければ、元のアカウントに戻す
        let _ = tokens::restore(&current);
        reload_active_client(&state).await;
        return Err(e);
    }
    reload_active_client(&state).await;
    Ok(())
}

/// しまってあるアカウントを、今のアカウントにする（今のアカウントがないとき: 足すのをやめた・ログアウトした）
#[tauri::command]
async fn restore_account(state: Session, login: String) -> Result<(), String> {
    tokens::restore(&login)?;
    reload_active_client(&state).await;
    Ok(())
}

/// ログインしたばかりのアカウントが前にこの PC で使っていたものなら、使うリポジトリの一覧を戻す（戻して、開くリポジトリもあれば true）
#[tauri::command]
fn adopt_login(login: String) -> Result<bool, String> {
    tokens::adopt(&login)
}

/// しまってあるアカウントを、この PC から外す（そのアカウントの鍵を消す）
#[tauri::command]
fn forget_account(login: String) -> Result<(), String> {
    tokens::forget(&login)
}

/// トークンを確かめる。token を渡せばそれを、渡さなければ owner/repo のプロジェクトで使うトークン（なければいつもの）を確かめる
#[tauri::command]
async fn check_token(
    token: Option<String>,
    owner: Option<String>,
    repo: Option<String>,
    repos: Vec<github::token_check::RepoRef>,
) -> Result<github::token_check::TokenReport, String> {
    const NO_TOKEN: &str = "トークンがありません。ログインの期限が来たときは、もう一度ログインしてください";
    let project = match (owner.as_deref(), repo.as_deref(), &token) {
        (Some(o), Some(r), None) => tokens::project_token(o, r),
        _ => None,
    };
    // いつものトークン（ログインの鍵なら、期限が近ければ新しくしてから確かめる）を使うか
    let by_default = token.is_none() && project.is_none();
    let token = match (token, project) {
        (Some(t), _) => tokens::clean(&t)?,
        (None, Some(t)) => t,
        (None, None) => tokens::fresh_default().await.ok_or(NO_TOKEN)?,
    };
    let report = github::token_check::check(&token, &repos).await;
    // ログインの鍵が期限の前に断られたら、新しくしてもう一度確かめる
    if by_default && report.as_ref().is_err_and(|e| e == github::token_check::INVALID) {
        if let Some(fresh) = tokens::recover_rejected(&token).await {
            return github::token_check::check(&fresh, &repos).await;
        }
        if tokens::default_token().is_none() {
            return Err("ログインの鍵が使えなくなりました。期限が切れたか、GitHub で取り消されました。もう一度ログインしてください".into());
        }
    }
    report
}

/// ログインの鍵のようす（期限・前に新しくした結果。鍵そのものは渡さない）
#[tauri::command]
fn login_status() -> tokens::LoginStatus {
    tokens::login_status()
}

/// 今すぐログインの鍵を新しくしてみる（新しくできなくても、今の鍵は期限まで使える）
#[tauri::command]
async fn refresh_login_now() -> Result<tokens::RefreshNote, String> {
    tokens::refresh_login_now().await
}

#[derive(serde::Serialize)]
struct ProjectTokenUse {
    owner: String,
    repo: String,
    /// project（専用）/ default（いつもの）/ none（どちらもない）
    source: &'static str,
}

#[derive(serde::Serialize)]
struct TokenOverview {
    /// いつものトークンがあるか・その種類（トークンそのものは渡さない）
    has_default: bool,
    default_kind: Option<&'static str>,
    projects: Vec<ProjectTokenUse>,
}

/// どのプロジェクトがどのトークンを使っているか（トークンそのものは渡さない）
#[tauri::command]
fn token_overview() -> TokenOverview {
    let default = tokens::default_token();
    TokenOverview {
        has_default: default.is_some(),
        default_kind: default.as_deref().map(tokens::kind_of),
        projects: project_list()
            .into_iter()
            .map(|(owner, repo)| {
                let source = if tokens::project_token(&owner, &repo).is_some() {
                    "project"
                } else if default.is_some() {
                    "default"
                } else {
                    "none"
                };
                ProjectTokenUse { owner, repo, source }
            })
            .collect(),
    }
}

/// ログインした人が使えるリポジトリ（最初のセットアップで選ぶため）。
/// 「GitHub でログイン」なら、Life Manager App を入れたリポジトリだけ（更新の新しい順）
#[tauri::command]
async fn list_user_repos(state: Session) -> Result<String, String> {
    let client = account_client(&state).await?;
    if tokens::default_token().is_some_and(|t| tokens::kind_of(&t) == "app") {
        let mut repos = client.list_installed_repos().await?;
        repos.sort_by(|a, b| b["updated_at"].as_str().unwrap_or("").cmp(a["updated_at"].as_str().unwrap_or("")));
        return Ok(serde_json::Value::Array(repos).to_string());
    }
    client.list_user_repos().await
}

/// Life Manager App を入れてある先（初回の「使用するリポジトリを選ぶ」と、2 つ目からの「リポジトリを追加する」を分けるため）。
/// [{ id, account: { login, type, id }, repository_selection: "all" | "selected", html_url }]
#[tauri::command]
async fn list_installations(state: Session) -> Result<String, String> {
    let client = account_client(&state).await?;
    let list: Vec<serde_json::Value> = client
        .list_installations()
        .await?
        .iter()
        .map(|i| {
            serde_json::json!({
                "id": i["id"],
                "account": { "login": i["account"]["login"], "type": i["account"]["type"], "id": i["account"]["id"] },
                "repository_selection": i["repository_selection"],
                "html_url": i["html_url"],
            })
        })
        .collect();
    Ok(serde_json::Value::Array(list).to_string())
}

// --- チーム（招待・メンバー）。最初のセットアップの「チームに入る」と、設定 → チーム ---

fn parse_json(text: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// 自分で作ったトークン（Fine-grained token）に権限がないときの GitHub の言葉を、直し方つきの言葉にする。what は「招待すること」など
fn token_permission_message(err: &str, what: &str) -> String {
    if err.contains("not accessible by personal access token") {
        format!(
            "今のトークン（自分で作ったトークン）では、{}ができません。「GitHub でログイン」で入り直すか、GitHub のトークンの画面でこのトークンに「Administration」の権限（Read and write）を足してください",
            what
        )
    } else if err.contains("not accessible by integration") {
        // GitHub でログインしたとき: そのリポジトリ（アカウント）に Life Manager が入っていない
        format!(
            "{}ができません。このリポジトリに Life Manager が入っていないか、入れたときに選んでいません。持ち主（リーダー）が GitHub で Life Manager を入れて、このリポジトリを選ぶと使えます",
            what
        )
    } else {
        err.to_string()
    }
}

/// 自分宛ての招待。{"repos": [リポジトリへの招待], "orgs": [組織への招待]}
#[tauri::command]
async fn list_my_invitations(state: Session) -> Result<String, String> {
    let client = account_client(&state).await?;
    let repos = parse_json(&client.list_my_repo_invitations().await?)?;
    // 組織の招待を読むには read:org が要る。トークンで入った人は読めないことがあるので、そのときは無しとする
    let orgs = match client.list_my_org_invitations().await {
        Ok(text) => parse_json(&text).unwrap_or_else(|_| serde_json::json!([])),
        Err(_) => serde_json::json!([]),
    };
    Ok(serde_json::json!({ "repos": repos, "orgs": orgs }).to_string())
}

/// リポジトリへの招待を受ける（accept = true）・断る
#[tauri::command]
async fn answer_invitation(state: Session, id: u64, accept: bool) -> Result<(), String> {
    let client = account_client(&state).await?;
    client.answer_repo_invitation(id, accept).await.map_err(|e| {
        let what = if accept { "招待を受けること" } else { "招待を断ること" };
        let message = token_permission_message(&e, what);
        if message != e { format!("{}（メールの「View invitation」からも受けられます）", message) } else { e }
    })
}

/// 自分用のリポジトリを作る（作ったリポジトリを返す）
#[tauri::command]
async fn create_my_repo(state: Session, name: String, private: bool) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("リポジトリの名前を入れてください".into());
    }
    // 自分のアカウントに作る。ローカルのプロジェクトを開いていると今のクライアントはないので、いつものトークンで作る（6-31 #413）
    let client = account_client(&state).await?;
    client.create_user_repo(name, private).await.map_err(|e| {
        if e.contains("already exists") {
            format!("「{}」というリポジトリはもうあります。別の名前にするか、一覧から選んでください", name)
        } else if e.contains("not accessible by integration") {
            // GitHub でログインしたとき: 自分のアカウントに Life Manager が入っていない（入れたリポジトリにしか触れない）
            "Life Manager があなたのアカウントにまだ入っていないため、ここでは作れません。先に「使用するリポジトリを選ぶ」で Life Manager を入れてください。入れたあとは、ここで作れます".to_string()
        } else if e.contains("not accessible by personal access token") {
            format!("{}。GitHub の画面 github.com/new で作ってから、一覧から選んでも同じです", token_permission_message(&e, "リポジトリを作ること"))
        } else {
            e
        }
    })
}

/// 設定 → 接続 のメンバーの欄に出すもの。自分の権限（管理者・書き込み）、組織のリポジトリか、メンバー、送った招待（管理者だけ）。
/// つながらないときは、前に読んだものを返す（自分のニックネームを登録できるように。#267）
#[tauri::command]
async fn team_overview(app: Host, state: Session, owner: String, repo: String) -> Result<String, String> {
    crate::data::github_only(&owner)?;
    let client = current_client(&state).await?;
    return offline::read_through(&app, &owner, &repo, "team_overview", read_team(&client, &owner, &repo)).await;
}

async fn read_team(client: &GitHubClient, owner: &str, repo: &str) -> Result<String, String> {
    let info = parse_json(&client.get_repo(owner, repo).await?)?;
    let admin = info["permissions"]["admin"].as_bool().unwrap_or(false);
    let push = info["permissions"]["push"].as_bool().unwrap_or(false);
    let organization = info["owner"]["type"].as_str() == Some("Organization");
    // 読めないものがあっても、読めたものは出す（トークンの権限が足りないときなど）。
    // 途中でつながらなくなったときは、欠けたものを覚えないように、全体を読めなかったことにする
    let (members, members_error) = if push {
        match client.list_collaborators(owner, repo).await {
            Ok(text) => (parse_json(&text)?, None),
            Err(e) if github::client::is_network_error(&e) => return Err(e),
            Err(e) => (serde_json::json!([]), Some(token_permission_message(&e, "メンバーを読むこと"))),
        }
    } else {
        (serde_json::json!([]), None)
    };
    let (invitations, invitations_error) = if admin {
        match client.list_repo_invitations(owner, repo).await {
            Ok(text) => (parse_json(&text)?, None),
            Err(e) if github::client::is_network_error(&e) => return Err(e),
            Err(e) => (serde_json::Value::Null, Some(token_permission_message(&e, "招待すること・送った招待を読むこと"))),
        }
    } else {
        (serde_json::Value::Null, None)
    };
    Ok(serde_json::json!({
        "admin": admin,
        "push": push,
        "private": info["private"].as_bool().unwrap_or(false),
        "organization": organization,
        "members": members,
        "members_error": members_error,
        "invitations": invitations,
        "invitations_error": invitations_error,
    })
    .to_string())
}

/// 招待の結果（画面で 1 人ずつ出す）
#[derive(Debug, serde::Serialize, PartialEq)]
struct InviteOutcome {
    /// invited = 招待した、already = もう使える人、no_user = その名前の人がいない、forbidden = 招待できない、invalid = GitHub が受け付けない、failed = そのほか
    status: &'static str,
    message: Option<String>,
}

/// GitHub の返事（状態と本文）を、招待の結果に直す。user_exists は 404 のときに確かめた結果
fn invite_outcome(status: u16, body: &str, user_exists: Option<bool>) -> InviteOutcome {
    let json: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    let github_message = json["errors"][0]["message"]
        .as_str()
        .or_else(|| json["message"].as_str())
        .map(|s| s.to_string());
    let outcome = |status: &'static str, message: Option<String>| InviteOutcome { status, message };
    match status {
        201 => outcome("invited", None),
        204 => outcome("already", None),
        404 if user_exists == Some(false) => outcome("no_user", None),
        404 => outcome("forbidden", Some("このリポジトリの管理者だけが招待できます。リポジトリが見つからないか、管理者の権限がありません".into())),
        403 => {
            let raw = github_message.unwrap_or_default();
            let message = if raw.contains("not accessible by personal access token") {
                token_permission_message(&raw, "招待すること")
            } else if raw.to_lowercase().contains("limit") {
                "招待の数が上限に達しました。時間をおいてから送ってください".to_string()
            } else if raw.to_lowercase().contains("admin") {
                "このリポジトリの管理者だけが招待できます".to_string()
            } else {
                format!("招待できませんでした（{}）", raw)
            };
            outcome("forbidden", Some(message))
        }
        422 => outcome("invalid", Some(format!("GitHub が受け付けませんでした（{}）", github_message.unwrap_or_default()))),
        _ => outcome("failed", Some(format!("HTTP {}: {}", status, github_message.unwrap_or_default()))),
    }
}

/// 名前で招待する（1 人ずつ呼ぶ）。permission は組織のリポジトリのときだけ（pull / triage / push / maintain / admin）
#[tauri::command]
async fn invite_member(
    state: Session,
    owner: String,
    repo: String,
    username: String,
    permission: Option<String>,
) -> Result<InviteOutcome, String> {
    crate::data::github_only(&owner)?;
    let client = current_client(&state).await?;
    let username = username.trim().trim_start_matches('@');
    let (status, body) = client.invite_collaborator(&owner, &repo, username, permission.as_deref()).await?;
    let exists = if status == 404 { Some(client.user_exists(username).await?) } else { None };
    Ok(invite_outcome(status, &body, exists))
}

/// 送った招待を取り消す
#[tauri::command]
async fn cancel_invitation(state: Session, owner: String, repo: String, id: u64) -> Result<(), String> {
    crate::data::github_only(&owner)?;
    let client = current_client(&state).await?;
    client.cancel_repo_invitation(&owner, &repo, id).await.map_err(|e| token_permission_message(&e, "招待を取り消すこと"))
}

/// メンバーを外す（管理者だけ。組織のリポジトリでは、組織のメンバーとしての権限は残る）
#[tauri::command]
async fn remove_member(state: Session, owner: String, repo: String, username: String) -> Result<(), String> {
    crate::data::github_only(&owner)?;
    let client = current_client(&state).await?;
    let username = username.trim().trim_start_matches('@');
    client.remove_collaborator(&owner, &repo, username).await.map_err(|e| {
        if e.starts_with("HTTP 403") && !e.contains("not accessible by") {
            "メンバーを外せるのはこのリポジトリの管理者だけです".to_string()
        } else {
            token_permission_message(&e, "メンバーを外すこと")
        }
    })
}

/// 今のトークンの GitHub クライアント。通信のあいだほかの操作を待たせないよう、複製してすぐにロックを離す
async fn current_client(state: &Session) -> Result<GitHubClient, String> {
    let guard = state.lock().await;
    return Ok(guard.as_ref().ok_or("トークンが未設定です")?.clone());
}

/// アカウントで使う先（リポジトリの一覧・App を入れた先・自分あての招待）を読むクライアント。
/// ローカルのプロジェクトを開いていると今のクライアントはない（1.1）ので、いつものトークンで作る（6-8 #367）
async fn account_client(state: &Session) -> Result<GitHubClient, String> {
    let current = state.lock().await.clone();
    return account_client_from(current, tokens::default_token);
}

pub(crate) fn account_client_from(current: Option<GitHubClient>, default_token: impl FnOnce() -> Option<String>) -> Result<GitHubClient, String> {
    if let Some(client) = current {
        return Ok(client);
    }
    return default_token().map(GitHubClient::following_default).ok_or_else(|| "トークンが未設定です".to_string());
}

// --- Issue ---
// つながらないときは、最後に読んだ内容を返し、変更は送信待ちに並べる（offline モジュール）

/// cached が true なら GitHub に聞かず、手元の写しに送信待ちの変更を重ねたものを返す（送信待ちが変わったときの表示の更新用）
#[tauri::command]
async fn list_issues(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_state: Option<String>,
    cached: Option<bool>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    let s = issue_state.unwrap_or_else(|| "open".to_string());
    return data::list_issues(&app, &b, &owner, &repo, &s, cached.unwrap_or(false)).await;
}

/// 仲間の変更を読み直す（#269）。変わった Issue だけを読み、送信待ちを重ねた `{ open, closed }` を返す
#[tauri::command]
async fn refresh_issues(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::refresh_issues(&app, &b, &owner, &repo).await;
}

#[tauri::command]
async fn create_issue(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    title: String,
    body: String,
    labels: Vec<String>,
    milestone: Option<i64>,
    assignees: Option<Vec<String>>,
    notice: Option<offline::store::Notice>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::create_issue(&app, &b, &owner, &repo, title, body, labels, milestone, assignees, notice).await;
}

/// issue_number が負の数なら、まだ GitHub に送っていない Issue（仮の番号）。
/// notice は GitHub に送れたときに出す通知（「{issue}」は番号に置き換わる）
#[tauri::command]
async fn update_issue(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: i64,
    title: Option<String>,
    body: Option<String>,
    issue_state: Option<String>,
    labels: Option<Vec<String>>,
    milestone: Option<i64>,
    assignees: Option<Vec<String>>,
    state_reason: Option<String>,
    duplicate_issue_id: Option<u64>,
    notice: Option<offline::store::Notice>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    let changes = offline::store::Changes { title, body, state: issue_state, labels, milestone, assignees, state_reason, duplicate_issue_id };
    return data::update_issue(&app, &b, &owner, &repo, issue_number, changes, notice).await;
}

// --- User ---

/// owner / repo が分かるときは、そのリポジトリの写しにも覚える（リポジトリごとにトークンが違うことがあるため）
#[tauri::command]
async fn get_current_user(
    app: Host,
    state: Session,
    owner: Option<String>,
    repo: Option<String>,
) -> Result<String, String> {
    let b = match (owner.as_deref(), repo.as_deref()) {
        (Some(o), Some(r)) if local::is_local(o) => data::backend_for(&app, &state, o, r).await?,
        _ => data::Backend::GitHub(current_client(&state).await?),
    };
    return data::get_current_user(&app, &b, owner.as_deref(), repo.as_deref()).await;
}

// --- Collaborators ---

#[tauri::command]
async fn list_collaborators(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_collaborators(&app, &b, &owner, &repo).await;
}

// --- Labels ---

#[tauri::command]
async fn list_labels(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_labels(&app, &b, &owner, &repo).await;
}

#[tauri::command]
async fn create_label(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    name: String,
    color: String,
    description: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::create_label(&b, &owner, &repo, &name, &color, &description).await;
}

#[tauri::command]
async fn update_label(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    current_name: String,
    new_name: String,
    color: String,
    description: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::update_label(&b, &owner, &repo, &current_name, &new_name, &color, &description).await;
}

#[tauri::command]
async fn delete_label(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    name: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::delete_label(&b, &owner, &repo, &name).await;
}

/// 既定のラベルは、チームの仕事に要るものだけ（ユーザー決定 2026-10-01）: 優先と、だれの仕事か（セクション）。
/// 種別（イシュー・メモ・ルーチン・バグ）と状態（ボードの区画）は、アプリがタスクを作る・付箋を動かすときに付ける（なければ GitHub が作る）。
/// 見積もり（見積:3pt など）は、単位がリポジトリの設定で変わるので、付けるときに画面が作る。
/// ローカルのプロジェクトも、作るときにこの 7 つを入れる（local::LocalProject::create）
pub(crate) const DEFAULT_LABELS: [(&str, &str, &str); 7] = [
    ("優先:高",                 "B60205", "先にやる"),
    ("優先:中",                 "FBCA04", "ふつう"),
    ("優先:低",                 "0E8A16", "手が空いたら"),
    ("セクション:プログラマー", "1D76DB", "プログラムを書く仕事"),
    ("セクション:デザイナー",   "D876E3", "絵・UI・モデルなど、見た目を作る仕事"),
    ("セクション:プランナー",   "F9A03F", "企画・仕様・レベルデザイン・調整の仕事"),
    ("セクション:その他",       "BFD4F2", "サウンド・資料など、ほかの仕事"),
];

#[tauri::command]
async fn setup_labels(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::setup_labels(&b, &owner, &repo).await;
}

// --- Milestones ---

#[tauri::command]
async fn list_milestones(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_milestones(&app, &b, &owner, &repo).await;
}

/// クリップボードに文を書く。画面のクリップボードは、窓にフォーカスがないと断られるので、そのときに使う（6-21 #383）
#[tauri::command]
fn write_clipboard(text: String) -> Result<(), String> {
    #[cfg(not(target_os = "android"))]
    {
        let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        return clipboard.set_text(text).map_err(|e| e.to_string());
    }
    #[cfg(target_os = "android")]
    {
        let _ = text;
        return Err("unsupported".to_string());
    }
}

/// 閉じたマイルストーン（マイルストーンの画面の段。6-23 #381）
#[tauri::command]
async fn list_closed_milestones(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_closed_milestones(&app, &b, &owner, &repo).await;
}

#[tauri::command]
async fn create_milestone(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    title: String,
    description: String,
    due_on: Option<String>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::create_milestone(&app, &b, &owner, &repo, title, description, due_on).await;
}

#[tauri::command]
async fn update_milestone(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    milestone_number: i64,
    title: Option<String>,
    description: Option<String>,
    due_on: Option<String>,
    milestone_state: Option<String>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::update_milestone(&app, &b, &owner, &repo, milestone_number, title, description, due_on, milestone_state).await;
}

// --- Comments ---

#[tauri::command]
async fn list_comments(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: i64,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_comments(&app, &b, &owner, &repo, issue_number).await;
}

#[tauri::command]
async fn create_comment(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: i64,
    body: String,
    notice: Option<offline::store::Notice>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::create_comment(&app, &b, &owner, &repo, issue_number, body, notice).await;
}

/// 自分のコメントを編集する（#567）。base は編集を始めたときの文
#[tauri::command]
async fn update_comment(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: i64,
    comment_id: i64,
    body: String,
    base: Option<String>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::update_comment(&app, &b, &owner, &repo, issue_number, comment_id, body, base).await;
}

/// Issue テンプレート（リポジトリの .github/ISSUE_TEMPLATE/*.md）。つながらないときは最後に読んだもの
#[tauri::command]
async fn list_issue_templates(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<Vec<github::templates::IssueTemplate>, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_issue_templates(&app, &b, &owner, &repo).await;
}

/// Issue テンプレートをリポジトリに置く（1 つのコミット）。置いたあとの一覧を返す
#[tauri::command]
async fn add_issue_templates(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    templates: Vec<github::templates::IssueTemplate>,
    message: String,
) -> Result<Vec<github::templates::IssueTemplate>, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::add_issue_templates(&app, &b, &owner, &repo, templates, &message).await;
}

/// Issue の変更の履歴（タイムライン）。つながっているときだけ
#[tauri::command]
async fn list_issue_timeline(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: u32,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_timeline(&app, &b, &owner, &repo, issue_number).await;
}

// --- サブイシュー（親子）。つながっているときだけ使える（送信待ちには並べない） ---

#[tauri::command]
async fn list_sub_issues(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: i64,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_sub_issues(&app, &b, &owner, &repo, issue_number).await;
}

/// child_number は子にする Issue の番号（まだ GitHub に送っていない Issue は仮の番号。#273）。replace_parent なら、ほかの親から付け替える
#[tauri::command]
async fn add_sub_issue(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: i64,
    child_number: i64,
    replace_parent: Option<bool>,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::add_sub_issue(&app, &b, &owner, &repo, issue_number, child_number, replace_parent.unwrap_or(false)).await;
}

#[tauri::command]
async fn remove_sub_issue(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    issue_number: i64,
    child_number: i64,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::remove_sub_issue(&app, &b, &owner, &repo, issue_number, child_number).await;
}

// --- オフライン（送信待ち） ---

/// 送信待ちの一覧・ぶつかったもの・最後の通信ができなかったか
#[tauri::command]
fn offline_status(app: Host, owner: String, repo: String) -> offline::OfflineStatus {
    return data::offline_status(&app, &owner, &repo);
}

/// 送信待ちを今すぐ送る
#[tauri::command]
async fn sync_outbox(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<offline::sync::SyncResult, String> {
    if local::is_local(&owner) {
        return Ok(offline::sync::SyncResult::default());
    }
    let client = current_client(&state).await?;
    return offline::sync_now(&app, &client, &owner, &repo).await;
}

/// ぶつかったものを片付ける。choice: "remote"（GitHub の内容を残す）/ "local"（自分の変更で上書き）/ "custom"（直した value を送る）
#[tauri::command]
async fn resolve_conflict(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    id: u64,
    choice: String,
    value: Option<String>,
) -> Result<(), String> {
    if local::is_local(&owner) {
        return Ok(());
    }
    let client = current_client(&state).await.ok();
    return offline::resolve_conflict(&app, client.as_ref(), &owner, &repo, id, &choice, value);
}

// --- 設定ファイル（config/*.yaml） ---
// つながらないときは最後に読んだ内容を返し、書き換えは送信待ちに並べる（offline モジュール）

async fn read_config(
    app: &Host,
    state: &Session,
    owner: &str,
    repo: &str,
    key: &str,
) -> Result<String, String> {
    let b = data::backend_for(app, state, owner, repo).await?;
    return data::read_config(app, &b, owner, repo, key).await;
}

async fn save_config(
    app: &Host,
    state: &Session,
    owner: &str,
    repo: &str,
    key: &str,
    json: String,
    base: Option<String>,
) -> Result<String, String> {
    let b = data::backend_for(app, state, owner, repo).await?;
    return data::save_config(app, &b, owner, repo, key, json, base).await;
}

// --- Routines ---

#[tauri::command]
async fn get_routines(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "routines").await;
}

#[tauri::command]
async fn save_routines(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    routines: String,
    base: Option<String>,
) -> Result<String, String> {
    return save_config(&app, &state, &owner, &repo, "routines", routines, base).await;
}

// --- ジャーナル ---

/// 日誌を書いた日と人（日誌のカレンダーの 📓。4-45 #345）
#[tauri::command]
async fn list_journal_days(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<Vec<journal::generator::JournalDay>, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::list_journal_days(&app, &b, &owner, &repo).await;
}

/// その日の、人のノート（4-43 #340）
#[tauri::command]
async fn get_journal_notes(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    date: String,
) -> Result<Vec<journal::generator::PersonNotes>, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::get_journal_notes(&app, &b, &owner, &repo, &date).await;
}

/// 自分のノートを保存する。つながらないときは送信待ちに並べる（pending: true）
#[tauri::command]
async fn save_journal_notes(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    date: String,
    notes: String,
) -> Result<offline::JournalResult, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::save_journal_notes(&app, &b, &owner, &repo, &date, notes).await;
}

// --- 通知 ---

#[tauri::command]
async fn send_notification(
    app: Host,
    title: String,
    body: String,
) -> Result<String, String> {
    app.notify_os(&title, &body).map_err(|e| format!("通知送信エラー: {}", e))?;
    return Ok("通知を送信しました".to_string());
}

// --- 通知スケジュール ---

#[tauri::command]
async fn get_notification_schedules(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "notifications").await;
}

#[tauri::command]
async fn save_notification_schedules(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    schedules: String,
    base: Option<String>,
) -> Result<String, String> {
    return save_config(&app, &state, &owner, &repo, "notifications", schedules, base).await;
}

// --- イベント通知設定 ---

#[tauri::command]
async fn get_event_notification_config(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "event_notifications").await;
}

#[tauri::command]
async fn save_event_notification_config(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    config_json: String,
) -> Result<String, String> {
    return save_config(&app, &state, &owner, &repo, "event_notifications", config_json, None).await;
}

// --- リマインダー ---

#[tauri::command]
async fn get_reminders(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "reminders").await;
}

/// まだ GitHub に作っていない Issue（仮の番号）のリマインダーは、その Issue を送ったあとで GitHub に書く
#[tauri::command]
async fn save_reminders(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    reminders: String,
    base: Option<String>,
) -> Result<String, String> {
    return save_config(&app, &state, &owner, &repo, "reminders", reminders, base).await;
}

#[tauri::command]
fn refresh_scheduler() {
    scheduler::routine::request_refresh();
}

// --- ボード設定 ---

#[tauri::command]
async fn get_board_config(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "board").await;
}

#[tauri::command]
async fn save_board_config(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    config: String,
) -> Result<String, String> {
    return save_config(&app, &state, &owner, &repo, "board", config, None).await;
}

// --- 見積もりの単位 ---

#[tauri::command]
async fn get_estimate_config(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "estimate").await;
}

#[tauri::command]
async fn save_estimate_config(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    config: String,
) -> Result<String, String> {
    return save_config(&app, &state, &owner, &repo, "estimate", config, None).await;
}

// --- メンバーのニックネーム（#267） ---

/// リポジトリに登録されているニックネーム（{"ログイン名":"ニックネーム"}）
#[tauri::command]
async fn get_nicknames(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "nicknames").await;
}

/// 自分のニックネームを登録する（空なら外す）
#[tauri::command]
async fn save_nickname(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    nickname: String,
) -> Result<String, String> {
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::save_mine(&app, &b, &owner, &repo, "nicknames", &nickname).await;
}

/// Discord で @ で呼ぶための ID（{"ログイン名":"ID"}。#589）
#[tauri::command]
async fn get_discord_ids(app: Host, state: Session, owner: String, repo: String) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "discord_ids").await;
}

/// 自分の Discord のユーザー ID を登録する（空なら外す）
#[tauri::command]
async fn save_discord_id(app: Host, state: Session, owner: String, repo: String, id: String) -> Result<String, String> {
    let clean = offline::config::clean_discord_id(&id);
    if clean.is_empty() && !id.trim().is_empty() {
        return Err("Discord のユーザー ID は、17〜20 桁の数字です".to_string());
    }
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    return data::save_mine(&app, &b, &owner, &repo, "discord_ids", &clean).await;
}

// --- 保存した見方（タスク一覧） ---

#[tauri::command]
async fn get_saved_views(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
) -> Result<String, String> {
    return read_config(&app, &state, &owner, &repo, "views").await;
}

#[tauri::command]
async fn save_saved_views(
    app: Host,
    state: Session,
    owner: String,
    repo: String,
    views: String,
    base: Option<String>,
) -> Result<String, String> {
    return save_config(&app, &state, &owner, &repo, "views", views, base).await;
}

// --- Discord Webhook（プロジェクト別対応） ---

/// このプロジェクトの GitHub（ローカルのプロジェクトとログインしていない時は None）
async fn project_client(state: &Session, owner: &str) -> Option<GitHubClient> {
    return if local::is_local(owner) { None } else { state.lock().await.clone() };
}

/// 今のつなぎ先（{ source: none・own・shared, by, name, link, gone, private, can_write, can_share, exposed }）。URL は返さない
#[tauri::command]
async fn discord_connection(state: Session, owner: String, repo: String) -> Result<String, String> {
    let client = project_client(&state, &owner).await;
    return Ok(notify::share::connection(client.as_ref(), &owner, &repo).await.to_string());
}

/// 貼られた URL を確認して、保存して、テストの通知を送る。share なら、チームで共有する（非公開のリポジトリだけ。#271）
#[tauri::command]
async fn discord_connect(app: Host, state: Session, owner: String, repo: String, webhook_url: String, share: bool) -> Result<String, String> {
    if share {
        let (client, login) = client_and_login(&app, &state, &owner, &repo).await?;
        notify::share::connect(Some((&client, &login)), &owner, &repo, &webhook_url).await?;
    } else {
        notify::share::connect(None, &owner, &repo, &webhook_url).await?;
    }
    return Ok("Discord とつないで、テストの通知を送りました".to_string());
}

async fn client_and_login(app: &Host, state: &Session, owner: &str, repo: &str) -> Result<(GitHubClient, String), String> {
    let client = project_client(state, owner).await.ok_or("トークンがありません。GitHub にログインするか、設定 → 接続 でトークンを入れてください。")?;
    let login = offline::login_of(app, &client, owner, repo).await?;
    return Ok((client, login));
}

/// この端末に保存している Webhook を、チームで共有する
#[tauri::command]
async fn discord_share(app: Host, state: Session, owner: String, repo: String) -> Result<String, String> {
    let (client, login) = client_and_login(&app, &state, &owner, &repo).await?;
    notify::share::share_own(&client, &login, &owner, &repo).await?;
    return Ok("Discord のつなぎ先を、チームで共有しました".to_string());
}

#[tauri::command]
async fn discord_disconnect(state: Session, owner: String, repo: String) -> Result<String, String> {
    let client = project_client(&state, &owner).await;
    notify::share::disconnect(client.as_ref(), &owner, &repo).await?;
    return Ok("Discord Webhook URLを解除しました".to_string());
}

/// Webhook の URL をクリップボードにコピーする（共有できないリポジトリで、メンバーに渡すため）。
/// Android は Rust から書けないので、画面の側でコピーするために URL を返す
#[tauri::command]
fn discord_copy_url(owner: String, repo: String) -> Result<Option<String>, String> {
    let url = notify::discord::load_webhook_url_for_project(&owner, &repo).ok_or(notify::discord::NOT_CONNECTED)?;
    if cfg!(target_os = "android") {
        return Ok(Some(url));
    }
    write_clipboard(url)?;
    return Ok(None);
}

/// 公開のリポジトリに URL が残っている Webhook を、Discord から削除する
#[tauri::command]
async fn discord_delete_exposed(state: Session, owner: String, repo: String) -> Result<String, String> {
    let client = project_client(&state, &owner).await.ok_or("トークンがありません。GitHub にログインするか、設定 → 接続 でトークンを入れてください。")?;
    notify::share::delete_exposed(&client, &owner, &repo).await?;
    return Ok("Webhook を Discord から削除しました".to_string());
}

#[tauri::command]
async fn test_discord_webhook(owner: String, repo: String) -> Result<String, String> {
    let url = notify::discord::load_webhook_url_for_project(&owner, &repo).ok_or(notify::discord::NOT_CONNECTED)?;
    notify::discord::send_now(&url, notify::card::TEST_TEXT).await?;
    notify::discord::forget_error(&owner, &repo);
    return Ok("Discord にテスト通知を送りました".to_string());
}

/// 決まった時刻の通知（JSON）を、今すぐ送ってみる（#590）
#[tauri::command]
async fn send_notice_now(app: Host, state: Session, owner: String, repo: String, schedule: String) -> Result<String, String> {
    let schedule = serde_json::from_str(&schedule).map_err(|e| format!("通知の設定を読めませんでした: {}", e))?;
    let b = data::backend_for(&app, &state, &owner, &repo).await?;
    let sent = scheduler::routine::send_now(&app, &b, &owner, &repo, &schedule).await?;
    return Ok(if sent { "通知を送りました" } else { "今は該当するタスクがないので、送りませんでした" }.to_string());
}

/// タスクの書き込みと一緒に送れない操作（プルリク・レビュー・リリース）の通知を送る（#587）
#[tauri::command]
fn send_event_notice(app: Host, owner: String, repo: String, notice: offline::store::Notice, number: i64) {
    offline::spawn_notice(&app, &owner, &repo, Some(notice), number);
}

/// 送れなかった理由と、送れなかった通知の数（{ kind, message, at, unsent }。失敗がなければ kind は null）
#[tauri::command]
fn discord_state(owner: String, repo: String) -> String {
    return notify::discord::state(&owner, &repo).to_string();
}

/// 送れなかった通知を、もう一度送る。送る数を返す
#[tauri::command]
fn discord_resend(owner: String, repo: String) -> Result<usize, String> {
    return notify::discord::resend(&owner, &repo);
}

// --- 日報（4-6 #154。ローカルのプロジェクトの日誌から） ---

/// 日報の長さの上限（Discord の 1 つのメッセージは 2000 字まで）
const REPORT_MAX_CHARS: usize = 1900;

/// 長い日報を切って「…」
fn fit_report(text: &str) -> String {
    if text.chars().count() <= REPORT_MAX_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(REPORT_MAX_CHARS - 1).collect();
    return format!("{}…", cut);
}

/// 日報を、プロジェクトの Discord の Webhook に送る
#[tauri::command]
async fn send_daily_report(owner: String, repo: String, text: String) -> Result<String, String> {
    let Some(url) = notify::discord::load_webhook_url_for_project(&owner, &repo) else {
        return Err(notify::discord::NOT_CONNECTED.to_string());
    };
    notify::discord::send_now(&url, &fit_report(&text)).await?;
    return Ok("日報を Discord に送りました".to_string());
}

/// 日誌を Markdown のファイルに書き出す（保存の窓で場所を選ぶ）。やめたときは空を返す
#[tauri::command]
async fn export_journal_markdown(app: tauri::AppHandle, date: String, text: String) -> Result<String, String> {
    use tauri_plugin_dialog::DialogExt;
    let name = journal::generator::export_file_name(&date);
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_file_name(name).add_filter("Markdown", &["md"]).blocking_save_file())
        .await
        .map_err(|e| e.to_string())?;
    let Some(picked) = picked else { return Ok(String::new()) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, text.replace("\r\n", "\n")).map_err(|e| format!("{} に書き出せませんでした: {}", path.display(), e))?;
    return Ok(format!("{} に書き出しました", path.display()));
}

#[cfg(test)]
mod report_tests {
    use super::*;

    // Discord の 2000 字に入るよう、長い日報は切って「…」
    #[test]
    fn long_reports_are_cut_to_fit_discord() {
        assert_eq!(fit_report("【日報】短い"), "【日報】短い");
        let long = "あ".repeat(3000);
        let fitted = fit_report(&long);
        assert_eq!(fitted.chars().count(), REPORT_MAX_CHARS);
        assert!(fitted.ends_with('…'));
    }
}

// --- アプリ起動 ---

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // もう一度起動したときは、インジケーターに残っている Life Manager を前に出す（二重に起動しない）
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| notice_window::show_main(app)));
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Session::default())
        .setup(|app| {
            // 通知の窓・インジケーターを作れなくても、アプリは起動する（知らせはアプリの中に出す）
            #[cfg(desktop)]
            if let Err(e) = notice_window::setup(app) {
                eprintln!("通知の窓を用意できませんでした: {e}");
            }
            // 窓と、その中の枠（メディアビューワーの PDF など）が、外のページへ移らないようにする（メインの窓と通知の窓）
            #[cfg(windows)]
            for w in tauri::Manager::webview_windows(app).values() {
                frame_guard::guard(w);
            }
            let app_handle = app.handle().clone();
            credential::init_android_data_dir(&app_handle);
            tauri::async_runtime::spawn(async move {
                scheduler::routine::start_scheduler(Host::app(app_handle)).await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_version,
            set_token,
            load_token,
            auth_client_id,
            auth_install_url,
            list_installations,
            take_login_notice,
            auth_start,
            auth_poll,
            sign_out,
            list_accounts,
            stash_account,
            switch_account,
            restore_account,
            adopt_login,
            forget_account,
            check_token,
            token_overview,
            login_status,
            refresh_login_now,
            clear_project_token,
            list_user_repos,
            list_my_invitations,
            answer_invitation,
            create_my_repo,
            team_overview,
            invite_member,
            cancel_invitation,
            remove_member,
            set_repo_config,
            load_repo_config,
            list_projects,
            add_project,
            remove_project,
            switch_project,
            local_probe,
            local_create,
            local_open,
            local_info,
            local_migrate_plan,
            local_migrate,
            set_project_token,
            has_project_token,
            load_local_folders,
            set_local_folder,
            github_history,
            github_commit_detail,
            list_issues,
            refresh_issues,
            create_issue,
            update_issue,
            get_current_user,
            list_collaborators,
            list_labels,
            create_label,
            update_label,
            delete_label,
            setup_labels,
            list_milestones,
            list_closed_milestones,
            write_clipboard,
            create_milestone,
            update_milestone,
            list_comments,
            create_comment,
            update_comment,
            list_issue_timeline,
            list_issue_templates,
            add_issue_templates,
            list_sub_issues,
            add_sub_issue,
            remove_sub_issue,
            offline_status,
            sync_outbox,
            resolve_conflict,
            get_routines,
            save_routines,
            list_journal_days,
            get_journal_notes,
            save_journal_notes,
            send_notification,
            get_notification_schedules,
            save_notification_schedules,
            get_event_notification_config,
            save_event_notification_config,
            get_reminders,
            save_reminders,
            refresh_scheduler,
            get_board_config,
            save_board_config,
            get_saved_views,
            save_saved_views,
            get_estimate_config,
            save_estimate_config,
            get_nicknames,
            save_nickname,
            get_discord_ids,
            save_discord_id,
            discord_connection,
            discord_connect,
            discord_share,
            discord_disconnect,
            discord_copy_url,
            discord_delete_exposed,
            test_discord_webhook,
            send_notice_now,
            send_event_notice,
            discord_state,
            discord_resend,
            send_daily_report,
            export_journal_markdown,
            github::releases::list_releases,
            github::releases::release_milestones,
            github::releases::milestone_closed_issues,
            github::releases::generate_release_notes,
            github::releases::create_release,
            github::releases::update_release,
            github::releases::upload_release_asset,
            github::cards::repo_card,
            github::teamwork::team_totals,
            github::artifacts::issue_artifacts,
            notice_window::notice_fit,
            notice_window::focus_main,
            notice_window::set_close_to_tray,
            notice_window::set_tray_labels,
            github::artifacts::media_read_github,
            git::media::media_read_local,
            git::media::media_open_local,
            git::media::media_read_commit,
            github::releases::close_milestone,
            github::releases::activity_feed,
            github::actions::actions_overview,
            github::actions::installation_permissions,
            github::actions::enable_dependabot,
            github::actions::set_actions_enabled,
            github::actions::repo_root_files,
            github::actions::actions_workflows,
            github::actions::run_jobs,
            github::actions::job_log,
            github::actions::rerun_run,
            github::actions::cancel_run,
            github::actions::dispatch_workflow,
            github::actions::commit_checks,
            github::actions::commits_checks,
            github::pulls::list_pulls,
            github::pulls::pull_verdicts,
            github::pulls::pull_detail,
            github::pulls::pull_files,
            github::pulls::pull_commits,
            github::pulls::pull_repo_info,
            github::pulls::compare_branches,
            github::pulls::create_pull,
            github::pulls::update_pull,
            github::pulls::merge_pull,
            github::pulls::review_pull,
            github::pulls::comment_pull,
            github::pulls::edit_pull_comment,
            github::pulls::comment_pull_line,
            github::pulls::set_pull_reviewers,
            github::pulls::update_pull_branch,
            github::pulls::set_pull_draft,
            github::pulls::delete_pull_branch,
            github::pulls::restore_pull_branch,
            github::pulls::branch_pull,
            git::commands::git_version,
            git::commands::git_add_new_file,
            git::commands::git_setup_status,
            git::commands::git_install,
            git::commands::git_set_identity,
            git::commands::git_check_folder,
            git::commands::git_clone,
            git::commands::git_clone_url,
            git::commands::git_folder_state,
            git::commands::git_publish_prepare,
            git::commands::git_remote_exists,
            git::commands::git_publish_push,
            git::commands::git_status,
            git::commands::git_branches,
            git::commands::git_stashes,
            git::commands::git_diff,
            git::commands::git_stage,
            git::commands::git_unstage,
            git::commands::git_commit,
            git::commands::git_first_commit,
            git::commands::git_init,
            git::commands::git_push,
            git::commands::git_pull,
            git::commands::git_fetch,
            git::commands::git_fetch_branch,
            git::commands::git_pull_branch,
            git::commands::git_switch,
            git::commands::git_stash_push,
            git::commands::git_stash_pop,
            git::commands::git_stash_drop,
            git::commands::git_tag,
            git::commands::git_discard_all,
            git::commands::git_open_terminal,
            git::commands::git_ignore_tracked,
            git::commands::git_ignore_add,
            git::commands::git_commit_watch,
            git::commands::git_my_commits_since,
            git::commands::git_use_account,
            manual::open_manual,
            git::commands::git_gitignore_read,
            git::commands::git_gitignore_write,
            git::commands::git_history,
            git::commands::git_detach,
            git::commands::git_show,
            git::commands::git_cherry_pick,
            git::commands::git_revert,
            git::commands::git_reset,
            git::commands::git_merge,
            git::commands::git_rebase,
            git::commands::git_push_branch,
            git::commands::git_set_upstream,
            git::commands::git_rename_branch,
            git::commands::git_delete_branch,
            git::commands::git_abort,
            git::commands::git_conflict_file,
            git::commands::git_resolve_conflict,
            git::commands::git_take_side,
            git::commands::git_open_file,
            git::commands::git_continue,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_, event| {
            // まとめるために待っている Discord の通知を、終える前に送る
            if let tauri::RunEvent::Exit = event {
                notify::discord::finish_before_exit();
            }
        });
}

#[cfg(test)]
mod account_client_tests {
    use super::*;

    // UT-85: ローカルのプロジェクトを開いていても（今のクライアントがなくても）、ログインしていればアカウントの先を読める（6-8 #367）
    #[test]
    fn falls_back_to_the_default_token_when_no_project_client() {
        assert!(account_client_from(Some(GitHubClient::new("project".to_string())), || panic!("今のクライアントがあれば、いつものトークンを読まない")).is_ok());
        assert!(account_client_from(None, || Some("default".to_string())).is_ok());
        assert_eq!(account_client_from(None, || None).err().as_deref(), Some("トークンが未設定です"));
    }
}

#[cfg(test)]
mod team_tests {
    use super::*;

    #[test]
    fn invite_results_are_told_apart() {
        assert_eq!(invite_outcome(201, "{}", None).status, "invited");
        assert_eq!(invite_outcome(204, "", None).status, "already");
        // 404 は、その名前の人がいないのか、リポジトリを管理できないのかを確かめてから分ける
        assert_eq!(invite_outcome(404, r#"{"message":"Not Found"}"#, Some(false)).status, "no_user");
        assert_eq!(invite_outcome(404, r#"{"message":"Not Found"}"#, Some(true)).status, "forbidden");
        let limit = invite_outcome(403, r#"{"message":"You have exceeded the invitation rate limit"}"#, None);
        assert_eq!(limit.status, "forbidden");
        assert!(limit.message.unwrap().contains("上限"));
        let invalid = invite_outcome(422, r#"{"message":"Validation Failed","errors":[{"message":"Repository owner cannot be a collaborator"}]}"#, None);
        assert_eq!(invalid.status, "invalid");
        assert!(invalid.message.unwrap().contains("Repository owner cannot be a collaborator"));
        assert_eq!(invite_outcome(500, "oops", None).status, "failed");
        // 自分で作ったトークンに Administration の権限がないとき
        let pat = invite_outcome(403, r#"{"message":"Resource not accessible by personal access token"}"#, None);
        assert_eq!(pat.status, "forbidden");
        assert!(pat.message.unwrap().contains("Administration"));
    }
}
