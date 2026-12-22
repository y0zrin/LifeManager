//! status・guide・commands
use crate::cli::project::{parse, Project, NOT_LOGGED_IN};
use crate::cli::spec::{describe, flag, one, Args, Danger, Fail, Reply, Spec};
use crate::cli::{payload, GUIDE};
use crate::tokens;
use serde_json::{json, Value};

pub const TABLE: &[Spec] = &[
    Spec {
        name: "guide",
        words: &[],
        about: "AI がこのコマンドを使うときの手順を表示する",
        opts: &[],
        danger: Danger::Read,
        covers: &[],
        run: |_| Box::pin(async { Ok(Reply::json(json!({ "guide": *GUIDE })).text(GUIDE.trim_end())) }),
    },
    Spec {
        name: "commands",
        words: &[],
        about: "全部のコマンドを表示する（--json なら、引数の説明も入る）",
        opts: &[],
        danger: Danger::Read,
        covers: &[],
        run: |_| Box::pin(commands()),
    },
    Spec {
        name: "status",
        words: &[],
        about: "ログインしているアカウントと、鍵の期限を表示する",
        opts: &[
            one("--repo", "OWNER/REPO", "このプロジェクトで使うトークンとアカウントを見る"),
            flag("--refresh", "ログインの鍵を今すぐ更新する"),
        ],
        danger: Danger::Read,
        covers: &["login_status", "refresh_login_now", "get_current_user", "has_project_token", "list_accounts", "check_token", "token_overview"],
        run: |a| Box::pin(status(a)),
    },
];

async fn commands() -> Result<Reply, Fail> {
    let table = super::all();
    let lines: Vec<String> = table.iter().map(|s| format!("{:<22} {}", s.name, s.about)).collect();
    Ok(Reply::json(describe(&table)).text(lines.join("\n")))
}

async fn status(args: Args) -> Result<Reply, Fail> {
    if args.has("--refresh") {
        let note = tokens::refresh_login_now().await?;
        if note.result != "ok" {
            return Err(format!("鍵を更新できませんでした（{}）{}", note.result, note.message.map(|m| format!(": {}", m)).unwrap_or_default()).into());
        }
    }
    // --repo があれば、そのプロジェクトで使うトークン。なければ、いつものログイン
    let (login, dedicated) = match args.get("--repo") {
        Some(_) => {
            let p = Project::open(&args)?;
            (p.login().await.map_err(|e| payload::describe_error(&e))?, tokens::project_token(&p.owner, &p.repo).is_some())
        }
        None => {
            let session = crate::cli::project::account_session()?;
            let client = session.lock().await.clone().ok_or(NOT_LOGGED_IN)?;
            let user = client.get_authenticated_user().await.map_err(|e| payload::describe_error(&e))?;
            (parse(&user)?["login"].as_str().unwrap_or_default().to_string(), false)
        }
    };
    let s = tokens::login_status();
    let mut text = format!("{} で使えます{}", login, if dedicated { "（このプロジェクト専用のトークン）" } else { "" });
    if let Some(at) = s.expires_at.and_then(local).filter(|_| !dedicated) {
        text.push_str(&format!("\nログインの鍵の期限: {}（{}）", at, payload::expiry_note(tokens::now(), s.expires_at, s.refresh_expires_at)));
    }
    let json = json!({
        "login": login,
        "project_token": dedicated,
        "expires_at": s.expires_at.and_then(iso),
        "refresh_expires_at": s.refresh_expires_at.and_then(iso),
        "last_refresh": s.last_refresh,
        "accounts": tokens::saved_accounts().into_iter().map(|a| Value::String(a.login)).collect::<Vec<_>>(),
    });
    Ok(Reply::json(json).text(text))
}

fn iso(secs: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.to_rfc3339())
}

fn local(secs: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
}
