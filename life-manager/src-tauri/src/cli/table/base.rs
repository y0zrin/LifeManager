//! status・guide・commands・skill
use crate::cli::project::{parse, Project, NOT_LOGGED_IN};
use crate::cli::spec::{describe, flag, mark_of, one, Args, Danger, Fail, Reply, Spec};
use crate::cli::skill::{Now, Skill};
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
    Spec {
        name: "skill status",
        words: &[],
        about: "Claude Code のスキルが置いてあるかを表示する",
        opts: &[],
        danger: Danger::Read,
        covers: &[],
        run: |_| Box::pin(skill_status()),
    },
    Spec {
        name: "skill install",
        words: &[],
        about: "Claude Code のスキルを置くか、新しくする（自分で作ったものと、書き換えたものには触らない）",
        opts: &[flag("--auto", "インストーラーが使う（Claude Code がない PC と、前に削除した PC では、何もしない）")],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(skill_install(a)),
    },
    Spec {
        name: "skill remove",
        words: &[],
        about: "Life Manager が置いた Claude Code のスキルを削除する（このあと、アプリを更新しても置かない）",
        opts: &[flag("--uninstall", "アンインストーラーが使う（置いた記録も消す）")],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(skill_remove(a)),
    },
];

fn skill_word(now: Now) -> &'static str {
    match now {
        Now::NoClaude => "Claude Code のフォルダ（.claude）がありません",
        Now::Missing => "置いてありません（skill install で置けます）",
        Now::Placed => "置いてあります",
        Now::Old => "前のバージョンのものが置いてあります（skill install で新しくできます）",
        Now::Theirs => "自分で作ったか書き換えたスキルがあります（Life Manager は触りません）",
    }
}

fn skill_reply(skill: &Skill, now: Now, changed: bool, note: &str) -> Reply {
    let file = skill.file().display().to_string();
    let state = match now {
        Now::NoClaude => "no_claude",
        Now::Missing => "missing",
        Now::Placed => "placed",
        Now::Old => "old",
        Now::Theirs => "theirs",
    };
    Reply::json(json!({ "file": file, "state": state, "changed": changed })).text(file).note(note)
}

async fn skill_status() -> Result<Reply, Fail> {
    let skill = Skill::here()?;
    let now = skill.now()?;
    Ok(skill_reply(&skill, now, false, skill_word(now)))
}

async fn skill_install(args: Args) -> Result<Reply, Fail> {
    let skill = Skill::here()?;
    let (now, written) = skill.install(args.has("--auto"))?;
    if written {
        return Ok(skill_reply(&skill, Now::Placed, true, "スキルを置きました。次に始める Claude Code から使えます"));
    }
    if now == Now::Placed || args.has("--auto") {
        return Ok(skill_reply(&skill, now, false, skill_word(now)));
    }
    let more = if now == Now::Theirs { format!("。Life Manager のものにするときは、先に {} を削除するか、別の場所に移してください", skill.file().display()) } else { String::new() };
    Err(format!("{}{}", skill_word(now), more).into())
}

async fn skill_remove(args: Args) -> Result<Reply, Fail> {
    let skill = Skill::here()?;
    let (now, removed) = skill.remove(args.has("--uninstall"))?;
    let (now, note) = if removed { (Now::Missing, "スキルを削除しました") } else { (now, skill_word(now)) };
    Ok(skill_reply(&skill, now, removed, note))
}

async fn commands() -> Result<Reply, Fail> {
    let table = super::all();
    let lines: Vec<String> = table.iter().map(|s| format!("{:<22} {}{}", s.name, s.about, mark_of(s))).collect();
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
