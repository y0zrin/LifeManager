//! コマンドで使う Life Manager（lifemanager・lm。#308）。
//! ターミナルや Claude Code のセッションから、タスクの作成・コメントの追加・タスクを閉じる、を行う。
//! ログインはアプリと別に持つ（tokens::Slot::CLI）ので、アプリで選んでいるアカウントとは関係しない。
//! 結果は標準出力に、案内とエラーは標準エラー出力に出す。終了コードは、成功 0・失敗 1・使い方の誤り 2。
//! つながらないときは送信待ちにしない（エラーで終わる）
mod args;
mod payload;

use crate::credential::CredentialEntry as Entry;
use crate::github::auth::{self, Poll};
use crate::github::client::{is_network_error, GitHubClient};
use crate::tokens::{self, Slot};
use args::{Body, CloseReason, Command, Repo};
use serde_json::{json, Value};
use std::io::{IsTerminal, Read};
use std::time::{Duration, Instant};

/// ログインしたアカウントの名前（鍵とは別にしまう。status と結果に出す）
const ACCOUNT_KEY: &str = "cli-account";
const NOT_LOGGED_IN: &str = "ログインしていません。lifemanager login でログインしてください";
const LOGIN_EXPIRED: &str = "ログインの期限が切れたため、ログアウトしました。lifemanager login でログインし直してください";

const HELP: &str = "lifemanager — Life Manager をコマンドで使う（別名: lm）

使い方:
  lifemanager login                    ログインする（表示されたコードをブラウザで入力する）
  lifemanager logout                   ログアウトする（アプリのログインはそのまま）
  lifemanager status [--refresh]       ログインしているアカウントと、鍵の期限を表示する
                                       --refresh: 今すぐ鍵を更新する
  lifemanager issue create --repo OWNER/REPO --title 題 [オプション]
      --body 本文 | --body-file ファイル（- なら標準入力）
      --type 種別（イシュー・バグ・メモ など。省略するとイシュー）
      --label ラベル（何回でも）
      --assignee 名前（@me は自分。何回でも）
      --milestone 名前か番号
  lifemanager issue comment 番号 --repo OWNER/REPO (--body 本文 | --body-file ファイル)
  lifemanager issue close 番号 --repo OWNER/REPO [--reason completed | not-planned]

共通:
  --json       結果を JSON で出力する
  --help       この説明を表示する
  --version    バージョンを表示する

本文はファイルの字のまま送る（先頭の BOM だけを外す）。
PowerShell のパイプで本文を渡すと、Windows PowerShell 5.1 では日本語などが ? に変わり、どの版でも末尾に改行が 1 つ足される。
PowerShell では、--body-file にファイルの名前を渡す
終了コード: 0 成功、1 失敗、2 使い方の誤り
";

/// lifemanager.exe（lm.exe）の入口。終了コードを返す
pub fn main() -> i32 {
    let mut argv = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(a) => argv.push(a),
            Err(_) => {
                eprintln!("引数に、文字として読めないものがあります");
                return 2;
            }
        }
    }
    let invocation = match args::parse(&argv) {
        Ok(i) => i,
        Err(message) => {
            eprintln!("{}\n使い方は lifemanager --help で表示します", message);
            return 2;
        }
    };
    match invocation.command {
        Command::Help => {
            print!("{}", HELP);
            return 0;
        }
        Command::Version => {
            println!("lifemanager {}", env!("CARGO_PKG_VERSION"));
            return 0;
        }
        _ => {}
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("始められませんでした: {}", e);
            return 1;
        }
    };
    match runtime.block_on(run(invocation.command, invocation.json)) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{}", message);
            1
        }
    }
}

async fn run(command: Command, json: bool) -> Result<(), String> {
    match command {
        Command::Help | Command::Version => Ok(()),
        Command::Login => login(json).await,
        Command::Logout => logout(json),
        Command::Status { refresh } => status(refresh, json).await,
        Command::Create { repo, title, body, kind, labels, assignees, milestone } => {
            let text = read_body(&body)?.unwrap_or_default();
            let (client, login) = client().await?;
            let labels = payload::task_labels(kind.as_deref(), &labels);
            let assignees: Vec<String> = assignees.into_iter().map(|a| if a == "@me" { login.clone() } else { a }).collect();
            let milestone = match milestone {
                Some(wanted) => Some(milestone_number(&client, &repo, &wanted).await?),
                None => None,
            };
            let wanted_labels = labels.clone();
            let wanted_assignees = assignees.clone();
            let assignees = if assignees.is_empty() { None } else { Some(assignees) };
            let created = client
                .create_issue(&repo.owner, &repo.name, &title, &text, labels, milestone, assignees)
                .await
                .map_err(|e| payload::describe_error(&e))?;
            let issue = parse_json(&created)?;
            let number = issue["number"].as_u64().unwrap_or(0);
            let url = issue["html_url"].as_str().unwrap_or("");
            eprintln!("{} として {} にタスク #{} を作成しました", login, repo.full(), number);
            let dropped = payload::dropped_fields(&wanted_labels, &wanted_assignees, milestone, &issue);
            if !dropped.is_empty() {
                eprintln!(
                    "注意: GitHub は {} を付けませんでした。リポジトリに書き込む権限と、担当者がリポジトリのメンバーかを確認してください",
                    dropped.join("・")
                );
            }
            print_result(
                json,
                json!({ "login": login, "repo": repo.full(), "number": number, "url": url, "dropped": dropped }),
                format!("#{} {}", number, url),
            );
            Ok(())
        }
        Command::Comment { repo, number, body } => {
            let text = read_body(&body)?.unwrap_or_default();
            let (client, login) = client().await?;
            let created = client.create_comment(&repo.owner, &repo.name, number, &text).await.map_err(|e| payload::describe_error(&e))?;
            let comment = parse_json(&created)?;
            let url = comment["html_url"].as_str().unwrap_or("");
            eprintln!("{} として {} の #{} にコメントを追加しました", login, repo.full(), number);
            print_result(
                json,
                json!({ "login": login, "repo": repo.full(), "number": number, "url": url, "comment_id": comment["id"] }),
                format!("#{} {}", number, url),
            );
            Ok(())
        }
        Command::Close { repo, number, reason } => {
            let (client, login) = client().await?;
            // 状態のラベルは、アプリで閉じるときと同じく、同じ書き込みで外す（7-26）
            let current = parse_json(&client.get_issue(&repo.owner, &repo.name, number).await.map_err(|e| payload::describe_error(&e))?)?;
            let labels = payload::labels_on_close(&current);
            let updated = client
                .update_issue(&repo.owner, &repo.name, number, None, None, Some("closed".into()), labels, None, None, Some(reason.api().into()), None)
                .await
                .map_err(|e| payload::describe_error(&e))?;
            let issue = parse_json(&updated)?;
            let url = issue["html_url"].as_str().unwrap_or("");
            let how = match reason {
                CloseReason::Completed => "完了",
                CloseReason::NotPlanned => "予定なし",
            };
            eprintln!("{} として {} の #{} を閉じました（{}）", login, repo.full(), number, how);
            print_result(
                json,
                json!({ "login": login, "repo": repo.full(), "number": number, "url": url, "state": "closed", "state_reason": reason.api() }),
                format!("#{} {}", number, url),
            );
            Ok(())
        }
    }
}

/// ログインする（アプリと同じ Life Manager App のデバイスフロー）
async fn login(json: bool) -> Result<(), String> {
    let code = auth::start().await?;
    eprintln!(
        "ブラウザで {} を開き、コード {} を入力して許可してください（{} 分以内）",
        code.verification_uri,
        code.user_code,
        code.expires_in / 60
    );
    let deadline = Instant::now() + Duration::from_secs(code.expires_in);
    let mut interval = code.interval.max(1);
    let tokens = loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if Instant::now() >= deadline {
            return Err("コードの期限が切れました。もう一度 lifemanager login を実行してください".into());
        }
        let (poll, tokens) = match auth::poll(&code.device_code).await {
            Ok(answer) => answer,
            // 通信が一度切れただけなら、期限まで待ち続ける
            Err(e) if is_network_error(&e) => continue,
            Err(e) => return Err(e),
        };
        match poll {
            Poll::Pending => {}
            Poll::SlowDown { interval: i } => interval = i,
            Poll::Expired => return Err("コードの期限が切れました。もう一度 lifemanager login を実行してください".into()),
            Poll::Denied => return Err("GitHub の画面で許可されませんでした".into()),
            Poll::Failed { message } => return Err(message),
            Poll::Done => break tokens.ok_or("GitHub の返事を読めませんでした")?,
        }
    };
    let user = GitHubClient::new(tokens.access_token.clone()).get_authenticated_user().await.map_err(|e| payload::describe_error(&e))?;
    let login = parse_json(&user)?["login"].as_str().map(String::from).ok_or("ログインしたアカウントの名前を読めませんでした")?;
    tokens::save_login_in(Slot::CLI, &tokens, None)?;
    Entry::new("life-manager", ACCOUNT_KEY)?.set_password(&login)?;
    eprintln!("{} でログインしました", login);
    if json {
        println!("{}", json!({ "login": login }));
    }
    Ok(())
}

fn logout(json: bool) -> Result<(), String> {
    let login = account();
    tokens::clear(Slot::CLI);
    if let Ok(entry) = Entry::new("life-manager", ACCOUNT_KEY) {
        let _ = entry.delete_credential();
    }
    match &login {
        Some(l) => eprintln!("{} からログアウトしました（アプリのログインはそのままです）", l),
        None => eprintln!("ログインしていませんでした"),
    }
    if json {
        println!("{}", json!({ "logged_out": login }));
    }
    Ok(())
}

async fn status(refresh: bool, json: bool) -> Result<(), String> {
    let (Some(login), true) = (account(), Slot::CLI.token().is_some()) else {
        return Err(NOT_LOGGED_IN.into());
    };
    if refresh {
        let note = tokens::refresh_login_now_in(Slot::CLI).await?;
        if note.result != "ok" {
            return Err(format!("鍵を更新できませんでした（{}）{}", note.result, note.message.map(|m| format!(": {}", m)).unwrap_or_default()));
        }
    }
    let s = tokens::login_status_in(Slot::CLI);
    if json {
        println!(
            "{}",
            json!({
                "login": login,
                "expires_at": s.expires_at.and_then(iso),
                "refresh_expires_at": s.refresh_expires_at.and_then(iso),
                "last_refresh": s.last_refresh,
            })
        );
        return Ok(());
    }
    println!("{} でログインしています", login);
    if let Some(at) = s.expires_at.and_then(local) {
        println!("鍵の期限: {}（{}）", at, payload::expiry_note(tokens::now(), s.expires_at, s.refresh_expires_at));
    }
    if let Some(at) = s.refresh_expires_at.and_then(local) {
        println!("更新の鍵の期限: {}", at);
    }
    if let Some(note) = s.last_refresh.filter(|n| n.result != "ok") {
        println!("最後に更新できなかったわけ: {}{}", note.result, note.message.map(|m| format!(": {}", m)).unwrap_or_default());
    }
    Ok(())
}

/// コマンドの鍵を使うクライアントと、ログインしたアカウントの名前
async fn client() -> Result<(GitHubClient, String), String> {
    let had_login = tokens::login_status_in(Slot::CLI).login;
    let Some(token) = tokens::fresh_in(Slot::CLI).await else {
        return Err(if had_login { LOGIN_EXPIRED } else { NOT_LOGGED_IN }.into());
    };
    let login = account().ok_or(NOT_LOGGED_IN)?;
    Ok((GitHubClient::following(Slot::CLI, token), login))
}

fn account() -> Option<String> {
    Entry::new("life-manager", ACCOUNT_KEY).ok()?.get_password().ok().filter(|l| !l.is_empty())
}

/// 本文を受け取る（指定がなければ None）。送る前に読むので、読めなければ GitHub には何も送らない
fn read_body(body: &Body) -> Result<Option<String>, String> {
    let bytes = match body {
        Body::None => return Ok(None),
        Body::Text(text) => return Ok(Some(text.clone())),
        Body::File(path) => std::fs::read(path).map_err(|e| format!("{} を読めませんでした: {}", path.display(), e))?,
        Body::Stdin => {
            let mut stdin = std::io::stdin().lock();
            if stdin.is_terminal() {
                return Err("--body-file - は、本文をパイプかリダイレクトで渡すときに使います".into());
            }
            let mut buf = Vec::new();
            stdin.read_to_end(&mut buf).map_err(|e| format!("標準入力を読めませんでした: {}", e))?;
            buf
        }
    };
    payload::read_body(bytes).map(Some)
}

/// マイルストーンの名前か番号から、番号を決める（開いているものを全部と、閉じたものも含めた 100 件から探す）
async fn milestone_number(client: &GitHubClient, repo: &Repo, wanted: &str) -> Result<u32, String> {
    let mut list: Vec<Value> = Vec::new();
    for read in [client.list_milestones(&repo.owner, &repo.name).await, client.list_all_milestones(&repo.owner, &repo.name).await] {
        let text = read.map_err(|e| payload::describe_error(&e))?;
        list.extend(parse_json(&text)?.as_array().cloned().unwrap_or_default());
    }
    payload::find_milestone(&list, wanted)
}

fn parse_json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("GitHub の返事を読めませんでした: {}", e))
}

fn print_result(json: bool, value: Value, text: String) {
    if json {
        println!("{}", value);
    } else {
        println!("{}", text);
    }
}

fn iso(secs: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.to_rfc3339())
}

fn local(secs: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
}
