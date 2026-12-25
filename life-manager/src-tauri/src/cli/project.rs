//! コマンドが使うプロジェクト（--repo）を開く。アプリの処理の関数に渡す Host・Session もここで用意する
use super::payload;
use super::spec::{usage, Args, Fail};
use crate::data::{self, Backend};
use crate::host::{Host, Session};
use crate::local;
use serde_json::Value;
use std::io::{IsTerminal, Read};

pub const NOT_LOGGED_IN: &str = "ログインしていません。Life Manager を開いて、GitHub でログインしてください（コマンドは、アプリのログインを使います）";

/// --repo の値を、持ち主と名前に分ける。ローカルのみのプロジェクトは「_local/名前」
pub fn parse_repo(full: &str) -> Result<(String, String), Fail> {
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    match full.split_once('/') {
        Some((owner, name)) if local::is_local(owner) && !name.trim().is_empty() => Ok((owner.into(), name.into())),
        Some((owner, name)) if ok(owner) && ok(name) => Ok((owner.into(), name.into())),
        _ => usage(format!("--repo は OWNER/REPO の形で指定してください（{} は使えません）", super::folder::hide_secret(full))),
    }
}

/// ログインの鍵を使うクライアント（リポジトリによらない処理用）
pub fn account_session() -> Result<Session, Fail> {
    crate::tokens::default_token().map(|t| Session::with(crate::github::client::GitHubClient::following_default(t))).ok_or_else(|| NOT_LOGGED_IN.into())
}

/// アプリの処理が画面に出す知らせのうち、時間のかかる処理の進みを標準エラー出力に出す
pub fn on_event(event: &str, payload: &Value) {
    if event == "migrate-progress" {
        let step = match payload["step"].as_str().unwrap_or("") {
            "labels" => "ラベル",
            "milestones" => "マイルストーン",
            "tasks" => "タスク",
            "numbers" => "番号の書き換え",
            "links" => "親子と閉じ方",
            "files" => "日誌と設定",
            other => other,
        };
        super::warn(&format!("{} {}/{}", step, payload["done"], payload["total"]));
    }
}

pub struct Project {
    pub host: Host,
    pub session: Session,
    pub owner: String,
    pub repo: String,
}

impl Project {
    pub fn open(args: &Args) -> Result<Project, Fail> {
        let (owner, repo) = parse_repo(&args.need("--repo"))?;
        let session = if local::is_local(&owner) {
            Session::default()
        } else {
            // アプリと同じ選び方（プロジェクト専用のトークン → いつものログイン）
            crate::client_for(&owner, &repo).map(Session::with).ok_or(NOT_LOGGED_IN)?
        };
        Ok(Project { host: Host::headless(on_event), session, owner, repo })
    }

    pub fn full(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    /// チームで共有している Discord のつなぎ先を読み直す（送る前に呼ぶ。アプリを起動していない間に変わっていることがある）
    pub async fn refresh_discord(&self) {
        if let Some(client) = crate::project_client(&self.session, &self.owner).await {
            crate::notify::share::refresh(&client, &self.owner, &self.repo).await;
        }
    }

    pub async fn backend(&self) -> Result<Backend, String> {
        data::backend_for(&self.host, &self.session, &self.owner, &self.repo).await
    }

    /// ログインしているアカウント（ローカルのみのプロジェクトでは、使う人の名前）
    pub async fn login(&self) -> Result<String, String> {
        let b = self.backend().await?;
        let user = data::get_current_user(&self.host, &b, Some(&self.owner), Some(&self.repo)).await?;
        parse(&user)?["login"].as_str().map(String::from).ok_or_else(|| "ログインしているアカウントの名前を読めませんでした".to_string())
    }

    pub async fn issue(&self, number: i64) -> Result<Value, String> {
        let b = self.backend().await?;
        parse(&data::get_issue(&b, &self.owner, &self.repo, number).await?)
    }

    pub fn is_local(&self) -> bool {
        local::is_local(&self.owner)
    }

    /// アプリの処理の関数に渡す、先頭の 4 つの引数
    pub fn parts(&self) -> (Host, Session, String, String) {
        (self.host.clone(), self.session.clone(), self.owner.clone(), self.repo.clone())
    }
}

pub fn parse(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("GitHub の返事を読めませんでした: {}", e))
}

pub fn list(text: &str) -> Result<Vec<Value>, String> {
    Ok(parse(text)?.as_array().cloned().unwrap_or_default())
}

/// 本文（--body か --body-file）。どちらもなければ None。
/// 送る前に読むので、読めなければ何も書き込まない
pub fn body_of(args: &Args) -> Result<Option<String>, Fail> {
    text_of(args, "--body", "--body-file")
}

/// 文のオプションと、ファイルで渡すオプションの組を読む
pub fn text_of(args: &Args, inline: &str, file: &str) -> Result<Option<String>, Fail> {
    let bytes = match (args.get(inline), args.get(file)) {
        (Some(_), Some(_)) => return usage(format!("{} と {} は、どちらか 1 つを指定してください", inline, file)),
        (Some(text), None) => return Ok(Some(text)),
        (None, None) => return Ok(None),
        (None, Some(path)) if path == "-" => {
            let mut stdin = std::io::stdin().lock();
            if stdin.is_terminal() {
                return usage(format!("{} - は、本文をパイプかリダイレクトで渡すときに使います", file));
            }
            let mut buf = Vec::new();
            stdin.read_to_end(&mut buf).map_err(|e| format!("標準入力を読めませんでした: {}", e))?;
            buf
        }
        (None, Some(path)) => std::fs::read(&path).map_err(|e| format!("{} を読めませんでした: {}", path, e))?,
    };
    Ok(Some(payload::read_body(bytes)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-132（1.1 単体テスト仕様書）: --repo の書き方（変更 23）
    #[test]
    fn reads_the_project_name() {
        assert_eq!(parse_repo("o/r.x"), Ok(("o".into(), "r.x".into())));
        // UT-165: 鍵の入った URL を渡しても、断る文に鍵を出さない（7-42）
        match parse_repo("https://u:secret@github.com/o/r") {
            Err(Fail::Usage(message)) => assert!(message.contains("***@github.com") && !message.contains("secret"), "{}", message),
            other => panic!("{:?}", other),
        }
        assert_eq!(parse_repo("_local/横スクロール ゲーム"), Ok(("_local".into(), "横スクロール ゲーム".into())));
        for wrong in ["o", "o/", "/r", "o/r/x", "o/日本語", "_local/", "https://github.com/o/r"] {
            assert!(matches!(parse_repo(wrong), Err(Fail::Usage(_))), "{}", wrong);
        }
    }
}
