//! ヒストリーの「チームの仕事」: これまでの合計（減らない数）。コミット（既定のブランチ）・終えたタスク（閉じた Issue）・
//! マージしたプルリク・コメント（Issue とプルリクの会話）・リリースを、GitHub に 5 回問い合わせて数える。読めなかったものは null
use super::client::GitHubClient;
use serde_json::{json, Value};
use tokio::sync::Mutex;

type ClientState<'a> = tauri::State<'a, Mutex<Option<GitHubClient>>>;

async fn client_of(state: &ClientState<'_>) -> Result<GitHubClient, String> {
    let guard = state.lock().await;
    return Ok(guard.as_ref().ok_or("トークンが未設定です")?.clone());
}

/// つながらないときは、前に読んだ数（cached_at に読んだ時刻。#275）
#[tauri::command]
pub async fn team_totals(app: tauri::AppHandle, state: ClientState<'_>, owner: String, repo: String) -> Result<Value, String> {
    crate::data::github_only(&owner)?;
    let client = client_of(&state).await?;
    let fetch = async { count_totals(&client, &owner, &repo).await.map(|v| v.to_string()) };
    let (json, cached_at) = crate::offline::read_through_at(&app, &owner, &repo, "team_totals", fetch).await?;
    return crate::offline::with_cached_at(&json, cached_at);
}

async fn count_totals(client: &GitHubClient, owner: &str, repo: &str) -> Result<Value, String> {
    let (owner, repo) = (owner.to_string(), repo.to_string());
    let done_query = format!("repo:{}/{} is:issue is:closed", owner, repo);
    let merged_query = format!("repo:{}/{} is:pr is:merged", owner, repo);
    let (commits, done, merged, comments, releases) = tokio::join!(
        client.count_repo_list(&owner, &repo, "commits"),
        client.search_issue_count(&done_query),
        client.search_issue_count(&merged_query),
        client.count_repo_list(&owner, &repo, "issues/comments"),
        client.count_repo_list(&owner, &repo, "releases"),
    );
    // どれも読めなければ、わけを返す（つながらない・許可がない）
    if commits.is_err() && done.is_err() && merged.is_err() && comments.is_err() && releases.is_err() {
        return Err(commits.err().unwrap_or_default());
    }
    Ok(json!({
        "commits": commits.ok(),
        "done": done.ok(),
        "merged": merged.ok(),
        "comments": comments.ok(),
        "releases": releases.ok(),
    }))
}
