//! どちらの置き場を使うかを決める（1.1 の詳細設計 1.1）。owner が `_local` ならローカルのプロジェクト（local）、ほかは GitHub（offline）。
//! コマンドは名前と引数を今のまま使い、ここで振り分ける（タスク・ラベル・マイルストーン・テンプレート・サブイシュー・設定は 4-3 #158）
#![allow(dead_code)]

use crate::credential::CredentialEntry as Entry;
use crate::github::client::GitHubClient;
use crate::github::templates::IssueTemplate;
use crate::journal::generator::{JournalDay, PersonNotes};
use crate::local::{self, LocalProject};
use crate::offline::{self, store::Changes, store::Notice};
use serde_json::{json, Value};
use std::path::PathBuf;
use crate::host::{Host, Session};

pub enum Backend {
    GitHub(GitHubClient),
    Local(LocalProject),
}

/// コマンドの入口で、プロジェクトの置き場を選ぶ
pub async fn backend_for(
    app: &Host,
    state: &Session,
    owner: &str,
    repo: &str,
) -> Result<Backend, String> {
    let client = if local::is_local(owner) { None } else { state.lock().await.clone() };
    let open = if app.is_app() { LocalProject::open } else { LocalProject::open_beside_app };
    return Ok(match choose_with(open, owner, repo, projects_json, client)? {
        Backend::Local(project) => Backend::Local(project.with_app(app.clone())),
        github => github,
    });
}

/// プロジェクトの一覧（キーチェーンの projects の JSON）
fn projects_json() -> String {
    return Entry::new("life-manager", "projects").ok().and_then(|e| e.get_password().ok()).unwrap_or_default();
}

/// ローカルのプロジェクトの置き場（コマンドの外から使う。スケジューラ。4-5 #160）
pub fn local_backend(app: &Host, name: &str) -> Result<Backend, String> {
    return Ok(match choose(local::LOCAL_OWNER, name, projects_json, None)? {
        Backend::Local(project) => Backend::Local(project.with_app(app.clone())),
        github => github,
    });
}

pub fn choose(owner: &str, repo: &str, projects: impl FnOnce() -> String, client: Option<GitHubClient>) -> Result<Backend, String> {
    return choose_with(LocalProject::open, owner, repo, projects, client);
}

type Open = fn(&std::path::Path, &str) -> Result<LocalProject, String>;

/// 置き場を選ぶ（キーチェーンを読むところを外に出して、テストできるようにしてある）。
/// プロジェクトの一覧は、ローカルのプロジェクトのときだけ読む
fn choose_with(open: Open, owner: &str, repo: &str, projects: impl FnOnce() -> String, client: Option<GitHubClient>) -> Result<Backend, String> {
    if local::is_local(owner) {
        let root = local_folder_of(&projects(), repo).ok_or_else(|| local::folder_missing(repo))?;
        return Ok(Backend::Local(open(&root, repo)?));
    }
    return Ok(Backend::GitHub(client.ok_or("トークンが未設定です")?));
}

/// プロジェクトの一覧（キーチェーンの projects の JSON）から、ローカルのプロジェクトの作品のフォルダを引く
pub fn local_folder_of(projects_json: &str, name: &str) -> Option<PathBuf> {
    let list: Vec<serde_json::Value> = serde_json::from_str(projects_json).ok()?;
    return list
        .iter()
        .find(|p| p["owner"].as_str() == Some(local::LOCAL_OWNER) && p["repo"].as_str() == Some(name))
        .and_then(|p| p["path"].as_str())
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from);
}

// --- 振り分け（4-3 #158）。GitHub は今の offline の関数、ローカルは local の関数 ---

/// ローカルのプロジェクトでは使えないコマンドの文（画面は呼ばないので、念のための守り）
pub fn not_for_local() -> String {
    return "ローカルのプロジェクトでは使えません".to_string();
}

/// GitHub にしかないコマンド（プルリク・Actions・リリース・チーム・ヒストリーなど）の頭で呼ぶ。
/// ローカルのプロジェクトなら断る（画面は呼ばないので、念のための守り。4-7 #161）
pub fn github_only(owner: &str) -> Result<(), String> {
    if local::is_local(owner) {
        return Err(not_for_local());
    }
    return Ok(());
}

fn person_json(login: &str) -> Value {
    return json!({ "login": login, "avatar_url": "" });
}

pub async fn list_issues(app: &Host, b: &Backend, owner: &str, repo: &str, state: &str, cached: bool) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::list_issues(app, c, owner, repo, state, cached).await,
        Backend::Local(p) => Ok(local::tasks::list(p, state)),
    };
}

/// タスク 1 件（手元の写しは使わない）
pub async fn get_issue(b: &Backend, owner: &str, repo: &str, number: i64) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => c.get_issue(owner, repo, number as u32).await,
        Backend::Local(p) => local::tasks::one(p, number),
    };
}

pub async fn refresh_issues(app: &Host, b: &Backend, owner: &str, repo: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::refresh_issues(app, c, owner, repo).await,
        Backend::Local(p) => Ok(local::tasks::refresh(p)),
    };
}

#[allow(clippy::too_many_arguments)]
pub async fn create_issue(
    app: &Host,
    b: &Backend,
    owner: &str,
    repo: &str,
    title: String,
    body: String,
    labels: Vec<String>,
    milestone: Option<i64>,
    assignees: Option<Vec<String>>,
    notice: Option<Notice>,
) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::create_issue(app, c, owner, repo, title, body, labels, milestone, assignees, notice).await,
        // 知らせ（OS の通知・Discord）は、書けたあとに出す（要件 L-07。#335）
        Backend::Local(p) => {
            let json = local::tasks::create(p, &title, &body, labels, milestone, assignees)?;
            let number = serde_json::from_str::<Value>(&json).ok().and_then(|v| v["number"].as_i64()).unwrap_or(0);
            offline::spawn_notice(app, owner, repo, notice, number);
            Ok(json)
        }
    };
}

pub async fn update_issue(app: &Host, b: &Backend, owner: &str, repo: &str, number: i64, c: Changes, notice: Option<Notice>) -> Result<String, String> {
    return match b {
        Backend::GitHub(client) => offline::update_issue(app, client, owner, repo, number, c, notice).await,
        Backend::Local(p) => {
            let json = local::tasks::update(
                p,
                number,
                local::tasks::Changes {
                    title: c.title,
                    body: c.body,
                    state: c.state,
                    labels: c.labels,
                    milestone: c.milestone,
                    assignees: c.assignees,
                    state_reason: c.state_reason,
                    // ローカルのタスクは id と番号が同じ
                    duplicate_of: c.duplicate_issue_id.map(|id| id as i64),
                },
            )?;
            offline::spawn_notice(app, owner, repo, notice, number);
            Ok(json)
        }
    };
}

/// 使う人。ローカルのプロジェクトでは lifemanager.yaml の 1 人目（詳細設計 2.5）
pub async fn get_current_user(app: &Host, b: &Backend, owner: Option<&str>, repo: Option<&str>) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::get_current_user(app, c, owner, repo).await,
        Backend::Local(p) => {
            let name = local::tasks::person(p);
            Ok(json!({ "login": name, "name": name, "avatar_url": "" }).to_string())
        }
    };
}

pub async fn list_collaborators(app: &Host, b: &Backend, owner: &str, repo: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::read_through(app, owner, repo, "collaborators", c.list_collaborators(owner, repo)).await,
        Backend::Local(p) => Ok(Value::Array(vec![person_json(&local::tasks::person(p))]).to_string()),
    };
}

// --- ラベル ---

pub async fn list_labels(app: &Host, b: &Backend, owner: &str, repo: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::read_through(app, owner, repo, "labels", c.list_labels(owner, repo)).await,
        Backend::Local(p) => Ok(local::meta::list_labels(p)),
    };
}

pub async fn create_label(b: &Backend, owner: &str, repo: &str, name: &str, color: &str, description: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => c.create_label(owner, repo, name, color, description).await,
        Backend::Local(p) => local::meta::create_label(p, name, color, description),
    };
}

pub async fn update_label(b: &Backend, owner: &str, repo: &str, current: &str, new_name: &str, color: &str, description: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => c.update_label(owner, repo, current, new_name, color, description).await,
        Backend::Local(p) => local::meta::update_label(p, current, new_name, color, description),
    };
}

pub async fn delete_label(b: &Backend, owner: &str, repo: &str, name: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => c.delete_label(owner, repo, name).await,
        Backend::Local(p) => local::meta::delete_label(p, name),
    };
}

/// 既定のラベル（crate::DEFAULT_LABELS）を入れる。もうあるものはそのまま
pub async fn setup_labels(b: &Backend, owner: &str, repo: &str) -> Result<String, String> {
    let client = match b {
        Backend::GitHub(c) => c,
        Backend::Local(p) => return local::meta::setup_labels(p),
    };
    let mut created = 0;
    let mut skipped = 0;
    let mut errors: Vec<String> = Vec::new();
    for (name, color, description) in crate::DEFAULT_LABELS {
        match client.create_label(owner, repo, name, color, description).await {
            Ok(_) => created += 1,
            Err(e) if e.contains("422") => skipped += 1,
            Err(e) => errors.push(format!("{}: {}", name, e)),
        }
    }
    let mut msg = format!("作成: {}個, スキップ(既存): {}個", created, skipped);
    if !errors.is_empty() {
        msg.push_str(&format!(", エラー: {:?}", errors));
    }
    return Ok(msg);
}

// --- マイルストーン ---

pub async fn list_milestones(app: &Host, b: &Backend, owner: &str, repo: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::list_milestones(app, c, owner, repo).await,
        Backend::Local(p) => Ok(local::meta::list_milestones(p)),
    };
}

pub async fn list_closed_milestones(app: &Host, b: &Backend, owner: &str, repo: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::list_closed_milestones(app, c, owner, repo).await,
        Backend::Local(p) => Ok(local::meta::list_closed_milestones(p)),
    };
}

pub async fn create_milestone(app: &Host, b: &Backend, owner: &str, repo: &str, title: String, description: String, due_on: Option<String>) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::create_milestone(app, c, owner, repo, title, description, due_on).await,
        Backend::Local(p) => local::meta::create_milestone(p, &title, &description, due_on),
    };
}

#[allow(clippy::too_many_arguments)]
pub async fn update_milestone(
    app: &Host,
    b: &Backend,
    owner: &str,
    repo: &str,
    number: i64,
    title: Option<String>,
    description: Option<String>,
    due_on: Option<String>,
    state: Option<String>,
) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::update_milestone(app, c, owner, repo, number, title, description, due_on, state).await,
        Backend::Local(p) => local::meta::update_milestone(p, number, title, description, due_on, state),
    };
}

// --- コメント・変更の履歴 ---

pub async fn list_comments(app: &Host, b: &Backend, owner: &str, repo: &str, number: i64) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::list_comments(app, c, owner, repo, number).await,
        Backend::Local(p) => local::comments::list(p, number),
    };
}

pub async fn create_comment(app: &Host, b: &Backend, owner: &str, repo: &str, number: i64, body: String, notice: Option<Notice>) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::create_comment(app, c, owner, repo, number, body, notice).await,
        Backend::Local(p) => {
            let json = local::comments::create(p, number, &body)?;
            offline::spawn_notice(app, owner, repo, notice, number);
            Ok(json)
        }
    };
}

pub async fn update_comment(app: &Host, b: &Backend, owner: &str, repo: &str, number: i64, id: i64, body: String, base: Option<String>) -> Result<String, String> {
    if body.trim().is_empty() {
        return Err("コメントを入れてください".to_string());
    }
    return match b {
        Backend::GitHub(c) => offline::update_comment(app, c, owner, repo, number, id, body, base).await,
        Backend::Local(p) => local::comments::update(p, number, id, &body),
    };
}

pub async fn list_timeline(app: &Host, b: &Backend, owner: &str, repo: &str, number: u32) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::list_timeline(app, c, owner, repo, number).await,
        Backend::Local(p) => Ok(offline::timeline_payload(&local::history::list(p, number as i64)?, None)),
    };
}

// --- テンプレート ---

pub async fn list_issue_templates(app: &Host, b: &Backend, owner: &str, repo: &str) -> Result<Vec<IssueTemplate>, String> {
    return match b {
        Backend::GitHub(c) => offline::list_issue_templates(app, c, owner, repo).await,
        Backend::Local(p) => Ok(local::templates::list(p)),
    };
}

pub async fn add_issue_templates(app: &Host, b: &Backend, owner: &str, repo: &str, added: Vec<IssueTemplate>, message: &str) -> Result<Vec<IssueTemplate>, String> {
    return match b {
        Backend::GitHub(c) => offline::add_issue_templates(app, c, owner, repo, added, message).await,
        // 作品の git に入るファイルなので、コミットは使う人がする（message は使わない）
        Backend::Local(p) => local::templates::add(p, &added),
    };
}

// --- サブイシュー ---

pub async fn list_sub_issues(app: &Host, b: &Backend, owner: &str, repo: &str, number: i64) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::list_sub_issues(app, c, owner, repo, number).await,
        Backend::Local(p) => local::tasks::sub_issues(p, number),
    };
}

#[allow(clippy::too_many_arguments)]
pub async fn add_sub_issue(app: &Host, b: &Backend, owner: &str, repo: &str, parent: i64, child: i64, replace_parent: bool) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::add_sub_issue(app, c, owner, repo, parent, child, replace_parent).await,
        Backend::Local(p) => local::tasks::link(p, parent, child, true, replace_parent),
    };
}

pub async fn remove_sub_issue(app: &Host, b: &Backend, owner: &str, repo: &str, parent: i64, child: i64) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::remove_sub_issue(app, c, owner, repo, parent, child).await,
        Backend::Local(p) => local::tasks::link(p, parent, child, false, false),
    };
}

// --- 設定ファイル（config/*.yaml） ---

pub async fn read_config(app: &Host, b: &Backend, owner: &str, repo: &str, key: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::read_config(app, c, owner, repo, key).await,
        Backend::Local(p) => local::config::read(p, key),
    };
}

/// 設定を読む（書き直す前に読むとき）。read_config とちがい、読めなかったら空にせずエラーにする
pub async fn read_config_strict(b: &Backend, owner: &str, repo: &str, key: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::read_config_strict(c, owner, repo, key).await,
        Backend::Local(p) => local::config::read(p, key),
    };
}

/// base は、画面が読んだときの内容（一覧の設定だけ）。渡すと、そのあとでコマンドやほかの人が変えた分も残す（7-40 #508）
pub async fn save_config(app: &Host, b: &Backend, owner: &str, repo: &str, key: &str, json: String, base: Option<String>) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::save_config(app, c, owner, repo, key, json, base).await,
        Backend::Local(p) => local::config::save(p, key, &json, base.as_deref()),
    };
}

/// 自分のニックネーム（key = nicknames。#267）か Discord のユーザー ID（discord_ids。#589）を登録する。空なら外す
pub async fn save_mine(app: &Host, b: &Backend, owner: &str, repo: &str, key: &str, value: &str) -> Result<String, String> {
    return match b {
        Backend::GitHub(c) => offline::save_mine(app, c, owner, repo, key, value).await,
        Backend::Local(_) => Err("ローカルのみのプロジェクトでは、メンバーの設定は登録できません".to_string()),
    };
}

// --- 日誌（4-5 #160。ローカルは local::journal。日誌は人ごとのノートのファイルだけ。4-45 #345） ---

/// 日誌を書いた日と人（日誌のカレンダーの 📓。4-45 #345）
pub async fn list_journal_days(app: &Host, b: &Backend, owner: &str, repo: &str) -> Result<Vec<JournalDay>, String> {
    return match b {
        Backend::GitHub(c) => offline::list_journal_days(app, c, owner, repo).await,
        Backend::Local(p) => Ok(local::journal::days(p)),
    };
}

/// その日の、人のノート（4-43 #340）
pub async fn get_journal_notes(app: &Host, b: &Backend, owner: &str, repo: &str, date: &str) -> Result<Vec<PersonNotes>, String> {
    return match b {
        Backend::GitHub(c) => offline::get_journal_notes(app, c, owner, repo, date).await,
        Backend::Local(p) => local::journal::list_notes(p, date),
    };
}

/// 自分のノートを保存する。返す content は保存したノート
pub async fn save_journal_notes(app: &Host, b: &Backend, owner: &str, repo: &str, date: &str, notes: String) -> Result<offline::JournalResult, String> {
    return match b {
        Backend::GitHub(c) => offline::save_journal_notes(app, c, owner, repo, date, notes).await,
        Backend::Local(p) => Ok(offline::JournalResult { content: local::journal::save_notes(p, date, &notes)?, pending: false }),
    };
}

// --- 送信待ち（ローカルのプロジェクトにはない） ---

/// 送信待ちの一覧（ローカルのプロジェクトは、いつも空）
pub fn offline_status(app: &Host, owner: &str, repo: &str) -> offline::OfflineStatus {
    if local::is_local(owner) {
        return offline::OfflineStatus { offline: false, pending: Vec::new(), conflicts: Vec::new() };
    }
    return offline::status(app, owner, repo);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    fn list_with(name: &str, path: &std::path::Path) -> String {
        return serde_json::json!([
            { "owner": "y0zrin", "repo": "LifeManager", "name": "Life Manager" },
            { "owner": "_local", "repo": name, "name": name, "kind": "local", "path": path.to_string_lossy() },
        ])
        .to_string();
    }

    // UT-25: _local は Local、ほかは GitHub。ローカルのフォルダが見つからなければ、直し方の文のエラー
    #[test]
    fn local_owner_opens_the_folder_from_the_list() {
        let s = Scratch::new("backend");
        let work = s.root.join("action-game");
        LocalProject::create(&work, "action-game", "y0zrin").unwrap();

        match choose("_local", "action-game", || list_with("action-game", &work), None).unwrap() {
            Backend::Local(project) => assert_eq!(project.root, work),
            Backend::GitHub(_) => panic!("ローカルのはず"),
        }
        let github = choose("y0zrin", "LifeManager", || panic!("GitHub のプロジェクトでは一覧を読まない"), Some(GitHubClient::new("t".to_string())));
        assert!(matches!(github, Ok(Backend::GitHub(_))));
        assert_eq!(choose("y0zrin", "LifeManager", String::new, None).err().as_deref(), Some("トークンが未設定です"));

        // 一覧にない・フォルダが動いた
        let missing = local::folder_missing("action-game");
        assert_eq!(choose("_local", "action-game", || "[]".to_string(), None).err(), Some(missing.clone()));
        assert_eq!(choose("_local", "action-game", || list_with("action-game", &s.root.join("moved")), None).err(), Some(missing));
        assert_eq!(choose("_local", "action-game", String::new, None).err(), Some(local::folder_missing("action-game")));
    }

    #[test]
    fn local_folder_is_looked_up_by_name() {
        let list = serde_json::json!([
            { "owner": "_local", "repo": "a", "path": "D:/games/a" },
            { "owner": "_local", "repo": "b", "path": "" },
            { "owner": "someone", "repo": "a", "path": "D:/elsewhere" },
        ])
        .to_string();
        assert_eq!(local_folder_of(&list, "a"), Some(PathBuf::from("D:/games/a")));
        assert_eq!(local_folder_of(&list, "b"), None);
        assert_eq!(local_folder_of(&list, "c"), None);
        assert_eq!(local_folder_of("壊れた", "a"), None);
    }

    // 4-7 #161: GitHub にしかないコマンドは、ローカルのプロジェクトを断る
    #[test]
    fn github_only_refuses_local() {
        assert_eq!(github_only("_local"), Err(not_for_local()));
        assert_eq!(github_only("y0zrin"), Ok(()));
        assert_eq!(github_only("local"), Ok(()));
    }
}
