//! チーム（権限・招待）・アクティビティ・ヒストリー（コミット）・タスクの成果物
use super::issue::explain;
use super::project::folder_for;
use crate::cli::project::{account_session, list, parse, Project};
use crate::cli::spec::{flag, one, required, usage, Args, Danger, Fail, Reply, Spec, REPO};
use crate::cli::view;
use crate::github::{actions, artifacts, pulls, releases, teamwork};
use crate::data;
use crate::offline::config::{clean_discord_id, clean_nickname};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use tauri::ipc::{InvokeResponseBody, IpcResponse, Response};

pub const TABLE: &[Spec] = &[
    Spec {
        name: "team show",
        words: &[],
        about: "自分の権限・メンバーの権限とニックネーム・送った招待を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["team_overview"],
        run: |a| Box::pin(team(a)),
    },
    Spec {
        name: "team nickname",
        words: &["[ニックネーム]"],
        about: "自分のニックネームを登録する（チームの全員に表示される。リポジトリに保存するので、公開リポジトリでは誰でも読める）。何も付けなければ、登録されているニックネームを表示する",
        opts: &[REPO, flag("--clear", "自分のニックネームを外す")],
        danger: Danger::Write,
        covers: &["get_nicknames", "save_nickname"],
        run: |a| Box::pin(nickname(a)),
    },
    Spec {
        name: "team discord-id",
        words: &["[ID]"],
        about: "自分の Discord のユーザー ID（17〜20 桁の数字）を登録する。担当・返事・レビューの通知で、@ で呼ばれる（リポジトリに保存するので、公開リポジトリでは誰でも読める）。何も付けなければ、登録している人を表示する",
        opts: &[REPO, flag("--clear", "自分の ID を外す")],
        danger: Danger::Write,
        covers: &["get_discord_ids", "save_discord_id"],
        run: |a| Box::pin(discord_id(a)),
    },
    Spec {
        name: "team totals",
        words: &[],
        about: "これまでのチームの合計（コミット・完了したタスク・マージしたプルリク・コメント・リリース）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["team_totals"],
        run: |a| Box::pin(totals(a)),
    },
    Spec {
        name: "team invite",
        words: &["名前…"],
        about: "GitHub の名前で、メンバーに招待する（管理者だけ）",
        opts: &[REPO, one("--permission", "pull|triage|push|maintain|admin", "権限（組織のリポジトリのときだけ。省略すると push）")],
        danger: Danger::Confirm,
        covers: &["invite_member"],
        run: |a| Box::pin(invite(a)),
    },
    Spec {
        name: "team cancel-invitation",
        words: &["名前"],
        about: "送った招待を取り消す（管理者だけ）",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["cancel_invitation"],
        run: |a| Box::pin(cancel_invitation(a)),
    },
    Spec {
        name: "team remove",
        words: &["名前"],
        about: "メンバーを外す（管理者だけ。外した人は、リポジトリに書き込めなくなる）",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["remove_member"],
        run: |a| Box::pin(remove(a)),
    },
    Spec {
        name: "team invitations",
        words: &[],
        about: "自分に届いている招待を表示する",
        opts: &[],
        danger: Danger::Read,
        covers: &["list_my_invitations"],
        run: |_| Box::pin(invitations()),
    },
    Spec {
        name: "team accept",
        words: &["OWNER/REPO"],
        about: "自分に届いているリポジトリへの招待を受ける",
        opts: &[],
        danger: Danger::Confirm,
        covers: &["answer_invitation"],
        run: |a| Box::pin(answer(a, true)),
    },
    Spec {
        name: "team decline",
        words: &["OWNER/REPO"],
        about: "自分に届いているリポジトリへの招待を断る",
        opts: &[],
        danger: Danger::Confirm,
        covers: &[],
        run: |a| Box::pin(answer(a, false)),
    },
    Spec {
        name: "activity list",
        words: &[],
        about: "リポジトリで起きたことを、新しい順に表示する（最近の 100 件と、14 日以内のコメント）",
        opts: &[REPO, one("--by", "名前", "この人がしたこと（@me は自分）"), one("--since", "YYYY-MM-DD", "この日からのもの"), one("--limit", "数", "表示する数（省略すると 30）")],
        danger: Danger::Read,
        covers: &["activity_feed"],
        run: |a| Box::pin(activity(a)),
    },
    Spec {
        name: "activity todo",
        words: &[],
        about: "自分がすること（頼まれたレビュー・期限の近い担当のタスク・失敗したチェック・🆘・名前を呼ばれたコメント・担当のタスクや自分のプルリクに付いたコメントなど）を、急ぐ順に表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &[],
        run: |a| Box::pin(todo(a)),
    },
    Spec {
        name: "history list",
        words: &[],
        about: "GitHub のコミットの履歴を、新しい順に表示する（全部のブランチ）",
        opts: &[REPO, one("--limit", "数", "表示する数（省略すると 30）")],
        danger: Danger::Read,
        covers: &["github_history"],
        run: |a| Box::pin(history(a)),
    },
    Spec {
        name: "history show",
        words: &["コミット"],
        about: "GitHub のコミットの内容（メッセージと差分）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["github_commit_detail"],
        run: |a| Box::pin(commit(a)),
    },
    Spec {
        name: "history save-file",
        words: &["コミット", "パス"],
        about: "コミットの時点のファイルを、この PC に保存する（画像・音・3D などの成果物を取り出すとき）",
        opts: &[REPO, required("--out", "ファイル", "保存する先（もうあるファイルには書かない）")],
        danger: Danger::Write,
        covers: &["media_read_github", "media_read_commit"],
        run: |a| Box::pin(save_file(a)),
    },
    Spec {
        name: "issue files",
        words: &["番号"],
        about: "タスクの成果物（つながるコミットとプルリクで変更したファイル）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["issue_artifacts"],
        run: |a| Box::pin(files(a)),
    },
];

// --- チーム ---

const ROLES: [(&str, &str); 5] = [("admin", "管理者"), ("maintain", "メンテナー"), ("push", "書き込み"), ("triage", "整理"), ("pull", "読むだけ")];

/// GitHub の権限の並び（{"push": true, …}）の、いちばん強いもの
fn role(v: &Value) -> &'static str {
    ROLES.iter().find(|(k, _)| v["permissions"][*k] == true).map(|(k, _)| *k).unwrap_or("pull")
}

fn role_name(key: &str) -> &str {
    ROLES.iter().find(|(k, _)| *k == key).map(|(_, n)| *n).unwrap_or(key)
}

fn invitation(i: &Value) -> Value {
    let who = if i["invitee"].is_null() { &i["email"] } else { &i["invitee"]["login"] };
    json!({ "id": i["id"], "login": who, "permission": i["permissions"], "invited_by": i["inviter"]["login"], "created_at": i["created_at"], "expired": i["expired"] })
}

async fn overview(p: &Project) -> Result<Value, Fail> {
    let (h, s, o, r) = p.parts();
    Ok(parse(&crate::team_overview(h, s, o, r).await.map_err(explain)?)?)
}

/// 登録されているニックネーム（{"ログイン名":"ニックネーム"}）
async fn nicknames(p: &Project) -> Result<Map<String, Value>, Fail> {
    per_person(p, "nicknames").await
}

async fn per_person(p: &Project, key: &str) -> Result<Map<String, Value>, Fail> {
    let b = p.backend().await.map_err(explain)?;
    let got = parse(&data::read_config_strict(&b, &p.owner, &p.repo, key).await.map_err(explain)?)?;
    Ok(got.as_object().cloned().unwrap_or_default())
}

/// その人のニックネーム（GitHub のユーザー名は、大文字と小文字を区別しない）
fn nickname_of<'a>(names: &'a Map<String, Value>, login: &str) -> Option<&'a str> {
    names.iter().find(|(k, _)| k.eq_ignore_ascii_case(login)).and_then(|(_, v)| v.as_str())
}

async fn nickname(args: Args) -> Result<Reply, Fail> {
    let (name, clear) = (args.words.first().cloned(), args.has("--clear"));
    if name.is_some() && clear {
        return usage("ニックネームと --clear は、どちらかだけを指定してください");
    }
    let name = name.map(|n| clean_nickname(&n));
    if name.as_deref() == Some("") {
        return usage("ニックネームが空です（外すときは --clear）");
    }
    let p = Project::open(&args)?;
    if name.is_none() && !clear {
        let names = nicknames(&p).await?;
        let mut lines: Vec<String> = names.iter().map(|(login, name)| format!("{}: {}", login, name.as_str().unwrap_or(""))).collect();
        if lines.is_empty() {
            lines.push("登録されているニックネームはありません".into());
        }
        return Ok(Reply::json(json!({ "nicknames": names })).text(lines.join("\n")));
    }
    let (h, s, o, r) = p.parts();
    let message = crate::save_nickname(h, s, o, r, name.clone().unwrap_or_default()).await.map_err(explain)?;
    Ok(Reply::json(json!({ "repo": p.full(), "nickname": name })).text(name.unwrap_or_default()).note(format!("{}: {}", p.full(), message)))
}

async fn discord_id(args: Args) -> Result<Reply, Fail> {
    let (id, clear) = (args.words.first().cloned(), args.has("--clear"));
    if id.is_some() && clear {
        return usage("ID と --clear は、どちらかだけを指定してください");
    }
    let id = id.map(|i| clean_discord_id(&i));
    if id.as_deref() == Some("") {
        return usage("Discord のユーザー ID は、17〜20 桁の数字です（外すときは --clear）");
    }
    let p = Project::open(&args)?;
    if id.is_none() && !clear {
        let ids = per_person(&p, "discord_ids").await?;
        let mut lines: Vec<String> = ids.iter().map(|(login, id)| format!("{}: {}", login, id.as_str().unwrap_or(""))).collect();
        if lines.is_empty() {
            lines.push("登録している人はいません".into());
        }
        return Ok(Reply::json(json!({ "discord_ids": ids })).text(lines.join("\n")));
    }
    let (h, s, o, r) = p.parts();
    let message = crate::save_discord_id(h, s, o, r, id.clone().unwrap_or_default()).await.map_err(explain)?;
    Ok(Reply::json(json!({ "repo": p.full(), "discord_id": id })).text(id.unwrap_or_default()).note(format!("{}: {}", p.full(), message)))
}

async fn team(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let got = overview(&p).await?;
    let (names, names_error) = match nicknames(&p).await {
        Ok(names) => (names, None),
        Err(_) => (Map::new(), Some("ニックネームを読めませんでした")),
    };
    let mine = if got["admin"] == true { "admin" } else if got["push"] == true { "push" } else { "pull" };
    let members: Vec<Value> = got["members"].as_array().into_iter().flatten().map(|m| json!({ "login": m["login"], "nickname": nickname_of(&names, m["login"].as_str().unwrap_or("")), "permission": role(m) })).collect();
    let invited: Vec<Value> = got["invitations"].as_array().into_iter().flatten().map(invitation).collect();
    let word = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_string();
    let mut lines = vec![format!("自分の権限: {}{}", role_name(mine), if got["organization"] == true { "（組織のリポジトリ）" } else { "" })];
    lines.extend(members.iter().map(|m| {
        let name = m["nickname"].as_str().map(|n| format!("{}・", n)).unwrap_or_default();
        format!("メンバー: {}（{}{}）", word(m, "login"), name, role_name(&word(m, "permission")))
    }));
    lines.extend(invited.iter().map(|i| format!("招待中: {}（{}{}）", word(i, "login"), view::time(&i["created_at"]), if i["expired"] == true { "・期限切れ" } else { "" })));
    let mut reply = Reply::json(json!({ "my_permission": mine, "organization": got["organization"], "members": members, "invitations": invited })).text(lines.join("\n"));
    if mine == "pull" {
        reply = reply.note("メンバーと招待は、書き込めるメンバーにだけ表示されます");
    }
    if let Some(why) = names_error {
        reply = reply.note(why);
    }
    for key in ["members_error", "invitations_error"] {
        if let Some(why) = got[key].as_str() {
            reply = reply.note(why);
        }
    }
    Ok(reply)
}

async fn totals(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let got = teamwork::team_totals(h, s, o, r).await.map_err(explain)?;
    let lines: Vec<String> = [("commits", "コミット"), ("done", "完了したタスク"), ("merged", "マージしたプルリク"), ("comments", "コメント"), ("releases", "リリース")]
        .iter()
        .map(|(k, name)| format!("{}: {}", name, got[*k].as_u64().map(|n| n.to_string()).unwrap_or_else(|| "読めませんでした".into())))
        .collect();
    Ok(Reply::json(got).text(lines.join("\n")))
}

async fn invite(args: Args) -> Result<Reply, Fail> {
    let permission = args.get("--permission");
    if let Some(p) = permission.as_ref().filter(|p| !ROLES.iter().any(|(k, _)| k == p)) {
        return usage(format!("--permission は pull・triage・push・maintain・admin のどれかです（{} は使えません）", p));
    }
    let p = Project::open(&args)?;
    if permission.is_some() && overview(&p).await?["organization"] != true {
        return usage("--permission は、組織のリポジトリでだけ使えます（個人のリポジトリのメンバーは、全員が書き込めます）");
    }
    let (mut out, mut lines, mut failed) = (Vec::new(), Vec::new(), false);
    for name in &args.words {
        let (_, s, o, r) = p.parts();
        let name = name.trim_start_matches('@').to_string();
        let (status, message) = match crate::invite_member(s, o, r, name.clone(), permission.clone()).await {
            Ok(got) => (got.status, got.message),
            Err(e) => ("failed", Some(explain(e))),
        };
        failed |= !["invited", "already"].contains(&status);
        let what = match status {
            "invited" => "招待しました".to_string(),
            "already" => "もうメンバーです".to_string(),
            "no_user" => "その名前の人は GitHub にいません".to_string(),
            _ => message.clone().unwrap_or_else(|| "招待できませんでした".into()),
        };
        lines.push(format!("{}: {}", name, what));
        out.push(json!({ "login": name, "status": status, "message": message }));
    }
    if failed {
        return Err(Fail::Failed(lines.join("\n")));
    }
    Ok(Reply::json(json!({ "repo": p.full(), "invited": out })).text(lines.join("\n")))
}

async fn cancel_invitation(args: Args) -> Result<Reply, Fail> {
    let name = args.words[0].trim_start_matches('@').to_string();
    let p = Project::open(&args)?;
    let got = overview(&p).await?;
    let all: Vec<Value> = got["invitations"].as_array().into_iter().flatten().map(invitation).collect();
    let Some(found) = all.iter().find(|i| i["login"].as_str().is_some_and(|l| l.eq_ignore_ascii_case(&name))) else {
        let names: Vec<&str> = all.iter().filter_map(|i| i["login"].as_str()).collect();
        return Err(format!("{} への招待がありません（招待中: {}）", name, if names.is_empty() { "なし".into() } else { names.join("・") }).into());
    };
    let (_, s, o, r) = p.parts();
    crate::cancel_invitation(s, o, r, found["id"].as_u64().unwrap_or(0)).await.map_err(explain)?;
    Ok(Reply::json(json!({ "repo": p.full(), "login": name })).text(&name).note(format!("{} への招待を取り消しました（{}）", name, p.full())))
}

async fn remove(args: Args) -> Result<Reply, Fail> {
    let name = args.words[0].trim_start_matches('@').to_string();
    let p = Project::open(&args)?;
    // GitHub は、メンバーでない人を外しても成功を返す
    let members = overview(&p).await?["members"].as_array().cloned().unwrap_or_default();
    if !members.iter().any(|m| m["login"].as_str().is_some_and(|l| l.eq_ignore_ascii_case(&name))) {
        return Err(format!("{} は、{} のメンバーではありません", name, p.full()).into());
    }
    let (_, s, o, r) = p.parts();
    crate::remove_member(s, o, r, name.clone()).await.map_err(explain)?;
    Ok(Reply::json(json!({ "repo": p.full(), "login": name })).text(&name).note(format!("{} を {} のメンバーから外しました", name, p.full())))
}

async fn my_invitations() -> Result<(Vec<Value>, Vec<Value>), Fail> {
    let got = parse(&crate::list_my_invitations(account_session()?).await.map_err(explain)?)?;
    let repos = got["repos"].as_array().into_iter().flatten();
    let orgs = got["orgs"].as_array().into_iter().flatten();
    Ok((
        repos.map(|i| json!({ "id": i["id"], "repo": i["repository"]["full_name"], "invited_by": i["inviter"]["login"], "permission": i["permissions"], "created_at": i["created_at"] })).collect(),
        orgs.map(|i| json!({ "organization": i["organization"]["login"], "role": i["role"] })).collect(),
    ))
}

async fn invitations() -> Result<Reply, Fail> {
    let (repos, orgs) = my_invitations().await?;
    let word = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_string();
    let mut lines: Vec<String> = repos.iter().map(|i| format!("{}  {} からの招待（{}）", word(i, "repo"), word(i, "invited_by"), view::time(&i["created_at"]))).collect();
    lines.extend(orgs.iter().map(|i| format!("組織 {}  https://github.com/orgs/{}/invitation で受ける", word(i, "organization"), word(i, "organization"))));
    if lines.is_empty() {
        lines.push("届いている招待はありません".into());
    }
    Ok(Reply::json(json!({ "repos": repos, "organizations": orgs })).text(lines.join("\n")))
}

async fn answer(args: Args, accept: bool) -> Result<Reply, Fail> {
    let wanted = &args.words[0];
    let (repos, _) = my_invitations().await?;
    let Some(found) = repos.iter().find(|i| i["repo"].as_str().is_some_and(|r| r.eq_ignore_ascii_case(wanted))) else {
        return Err(format!("{} からの招待は届いていません（届いているものは team invitations で表示します）", wanted).into());
    };
    crate::answer_invitation(account_session()?, found["id"].as_u64().unwrap_or(0), accept).await.map_err(explain)?;
    let what = if accept { "受けました（使うときは project add で一覧に追加します）" } else { "断りました" };
    Ok(Reply::json(json!({ "repo": found["repo"], "accepted": accept })).text(wanted).note(format!("{} への招待を{}", wanted, what)))
}

// --- アクティビティ ---

/// 起きたことを 1 行の文にする（画面のヒストリーに出さないものは None。src/lib/activity.ts の describe と同じ見分け方）
fn sentence(e: &Value) -> Option<String> {
    let word = |key: &str| e[key].as_str().unwrap_or("");
    let issue = || format!("#{} {}", e["number"], word("title")).trim_end().to_string();
    let title = if word("title").is_empty() { word("ref") } else { word("title") };
    let action = word("action");
    Some(match word("type") {
        "PushEvent" => match e["size"].as_u64().filter(|n| *n > 0) {
            Some(n) => format!("{} に {} コミットをプッシュ", word("ref"), n),
            None => format!("{} にプッシュ", word("ref")),
        },
        "PullRequestEvent" => match action {
            "opened" => format!("プルリク {} を作成", issue()),
            "merged" => format!("プルリク {} をマージ", issue()),
            "closed" if e["merged"] == true => format!("プルリク {} をマージ", issue()),
            "closed" => format!("プルリク {} を閉じた", issue()),
            "reopened" => format!("プルリク {} を開き直した", issue()),
            "ready_for_review" => format!("プルリク {} の下書きをやめた", issue()),
            _ => return None,
        },
        "PullRequestReviewEvent" => match word("review_state") {
            "approved" => format!("プルリク {} を承認", issue()),
            "changes_requested" => format!("プルリク {} に修正を依頼", issue()),
            _ => format!("プルリク {} をレビュー", issue()),
        },
        "PullRequestReviewCommentEvent" => format!("プルリク {} の行にコメント", issue()),
        "IssuesEvent" => match action {
            "opened" => format!("{} を作成", issue()),
            "closed" => match word("state_reason") {
                "not_planned" => format!("{} を閉じた（予定なし）", issue()),
                "duplicate" => format!("{} を閉じた（重複）", issue()),
                _ => format!("{} を完了", issue()),
            },
            "reopened" => format!("{} を開き直した", issue()),
            "assigned" if !word("assignee").is_empty() => format!("{} の担当を @{} にした", issue(), word("assignee")),
            _ => return None,
        },
        "IssueCommentEvent" if action == "created" => {
            if word("body").contains("<!-- lm:help -->") {
                format!("{} で助けを求めた（🆘）", issue())
            } else if word("body").contains("<!-- lm:help-done -->") {
                format!("{} の 🆘 を解決にした", issue())
            } else {
                format!("{} にコメント", issue())
            }
        }
        "CreateEvent" => match word("ref_type") {
            "branch" => format!("ブランチ {} を作成", word("ref")),
            "tag" => format!("タグ {} を作成", word("ref")),
            "repository" => "リポジトリを作成".into(),
            _ => return None,
        },
        "DeleteEvent" => format!("{} {} を削除", if word("ref_type") == "tag" { "タグ" } else { "ブランチ" }, word("ref")),
        "ReleaseEvent" if action == "published" => format!("リリース {} を公開", title),
        "MemberEvent" if action == "added" => format!("@{} をメンバーに追加", word("member")),
        "ForkEvent" => "フォーク".into(),
        _ => return None,
    })
}

async fn feed(p: &Project) -> Result<Value, Fail> {
    let (h, s, o, r) = p.parts();
    Ok(releases::activity_feed(h, s, o, r).await.map_err(explain)?)
}

async fn activity(args: Args) -> Result<Reply, Fail> {
    let limit = args.number_opt("--limit")?.unwrap_or(30) as usize;
    let since = args.get("--since").map(|d| crate::cli::change::date("--since", &d)).transpose()?;
    let p = Project::open(&args)?;
    let by = match args.get("--by").as_deref() {
        Some("@me") => Some(p.login().await.map_err(explain)?),
        other => other.map(|n| n.trim_start_matches('@').to_string()),
    };
    let got = feed(&p).await?;
    let mut out = Vec::new();
    for e in got["events"].as_array().into_iter().flatten() {
        let Some(what) = sentence(e) else { continue };
        let when = view::time(&e["at"]);
        let who = e["actor"].as_str().unwrap_or("");
        if by.as_ref().is_some_and(|b| !b.eq_ignore_ascii_case(who)) || since.as_ref().is_some_and(|d| when.as_str() < d.as_str()) {
            continue;
        }
        out.push((format!("{} @{}  {}", when, who, what), json!({ "at": e["at"], "actor": who, "what": what, "number": e["number"], "body": e["body"], "commits": e["commits"] })));
    }
    let total = out.len();
    out.truncate(limit);
    let (lines, items): (Vec<String>, Vec<Value>) = out.into_iter().unzip();
    let note = if lines.len() < total { format!("{} 件（{} 件のうち）", lines.len(), total) } else { format!("{} 件", total) };
    Ok(Reply::json(Value::Array(items.into_iter().map(view::lean).collect())).text(lines.join("\n")).note(note))
}

/// 「自分がすること」のもと
struct Work<'a> {
    me: &'a str,
    pulls: &'a [Value],
    verdicts: &'a HashMap<String, Value>,
    checks: &'a HashMap<String, Value>,
    /// view::issue の形
    issues: &'a [Value],
    events: &'a [Value],
    /// 失敗したままの実行
    failing: &'a [Value],
    now: chrono::DateTime<chrono::Local>,
}

/// 自分がすること（画面のアクティビティの「あなたがすること」と同じ見分け方と順。src/lib/activity.ts の buildTodos）
fn todos(w: &Work) -> Vec<Value> {
    let same = |v: &Value| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(w.me));
    let title = |v: &Value| format!("#{} {}", v["number"], v["title"].as_str().unwrap_or("")).trim_end().to_string();
    let mut out: Vec<(i64, Value)> = Vec::new();
    let mut push = |order: i64, kind: &str, what: String, number: &Value, at: &Value, more: Value| {
        out.push((order, view::lean(json!({ "kind": kind, "what": what, "number": number, "at": at, "detail": more }))));
    };
    for p in w.pulls {
        let (n, at) = (&p["number"], &p["updated_at"]);
        if !same(&p["user"]) {
            if p["requested_reviewers"].as_array().into_iter().flatten().any(same) {
                push(2, "review", format!("プルリク {} のレビューを頼まれている", title(p)), n, at, Value::Null);
            }
            continue;
        }
        let failed = w.checks.get(p["head_sha"].as_str().unwrap_or("")).and_then(|c| c["failure"].as_u64()).unwrap_or(0);
        if failed > 0 {
            push(0, "checks", format!("自分のプルリク {} のチェックが {} 件失敗している", title(p), failed), n, at, Value::Null);
        }
        let empty = Value::Null;
        let v = w.verdicts.get(&n.to_string()).unwrap_or(&empty);
        let (changes, approved) = (view::words(&v["changes_requested"]), view::words(&v["approved"]));
        if !changes.is_empty() {
            push(1, "changes", format!("プルリク {} で修正を頼まれている（{}）", title(p), changes.join("・")), n, at, Value::Null);
        } else if !approved.is_empty() && p["draft"] != true && failed == 0 {
            push(4, "approved", format!("プルリク {} が承認された（{}）。マージできる", title(p), approved.join("・")), n, at, Value::Null);
        }
    }
    for i in w.issues.iter().filter(|i| i["assignees"].as_array().into_iter().flatten().any(same)) {
        let Some(due) = i["due"].as_str().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else { continue };
        let left = (due - w.now.date_naive()).num_days();
        let when = match left {
            i64::MIN..=-1 => format!("の期限が {} 日過ぎている", -left),
            0 => "の期限が今日".to_string(),
            1..=3 => format!("の期限まであと {} 日", left),
            _ => continue,
        };
        push(if left < 0 { 1 } else { 3 }, "due", format!("担当の {} {}", title(i), when), &i["number"], &Value::Null, Value::Null);
    }
    for r in w.failing.iter().filter(|r| same(&r["actor"]) && r["pulls"].as_array().is_none_or(|p| p.is_empty())) {
        let word = |key: &str| r[key].as_str().unwrap_or("");
        push(5, "run", format!("{} の {} が失敗している（自分のプッシュ）", word("branch"), word("name")), &Value::Null, &r["created_at"], json!({ "run": r["id"], "url": r["url"] }));
    }

    let body = |e: &Value| e["body"].as_str().unwrap_or("").to_string();
    let is_comment = |e: &Value| {
        let written = match e["type"].as_str() {
            Some("IssueCommentEvent" | "PullRequestReviewCommentEvent") => true,
            Some("PullRequestReviewEvent") => e["review_state"] == "commented" && !body(e).is_empty(),
            _ => false,
        };
        written && (e["action"].is_null() || e["action"] == "created")
    };
    let solved = |e: &Value| {
        w.events.iter().any(|x| x["type"] == "IssueCommentEvent" && x["number"] == e["number"] && body(x).contains("<!-- lm:help-done -->") && x["at"].as_str() > e["at"].as_str())
    };
    // 作業の引き継ぎのコメント「@相手 さんに引き継ぎます。…」
    let handed = |e: &Value| {
        let text = body(e);
        text.trim().strip_prefix('@').and_then(|t| t.split_once(" さんに引き継ぎます。")).filter(|(who, _)| who.eq_ignore_ascii_case(w.me)).map(|(_, rest)| rest.trim().to_string())
    };
    let me = w.me.to_lowercase();
    let recent = |e: &&Value| {
        let at = e["at"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        !same(&e["actor"]) && !e["number"].is_null() && at.is_some_and(|t| w.now.signed_duration_since(t).num_days() < 14)
    };
    for e in w.events.iter().filter(recent) {
        let (who, n, at) = (e["actor"].as_str().unwrap_or(""), &e["number"], &e["at"]);
        if is_comment(e) && e["mentions"].as_array().into_iter().flatten().any(|m| *m == me) {
            let text = body(e);
            if text.contains("<!-- lm:help -->") {
                if !solved(e) {
                    push(-1, "help", format!("@{} が {} で助けを求めている（🆘）", who, title(e)), n, at, json!(text));
                }
            } else if text.contains("<!-- lm:help-done -->") {
                push(6, "helped", format!("@{} が {} の 🆘 を解決にした", who, title(e)), n, at, Value::Null);
            } else if let Some(rest) = handed(e) {
                push(6, "handover", format!("@{} が {} を引き継いだ（自分が担当）", who, title(e)), n, at, json!(rest));
            } else {
                push(6, "mention", format!("@{} が {} で自分の名前を出した", who, title(e)), n, at, json!(text));
            }
        }
        let handed_too = || w.events.iter().any(|x| x["number"] == e["number"] && x["actor"] == e["actor"] && handed(x).is_some());
        if e["type"] == "IssuesEvent" && e["action"] == "assigned" && same(&e["assignee"]) && !handed_too() {
            push(7, "assigned", format!("@{} が {} の担当を自分にした", who, title(e)), n, at, Value::Null);
        }
    }
    // 担当の Issue・自分のプルリクに付いたコメント（番号ごとに、いちばん新しい 1 つ）。自分が最後に書いた時・担当になった時より前のものは出さない
    let time = |e: &Value| e["at"].as_str().unwrap_or("").to_string();
    let assigned_to_me = |e: &Value| e["type"] == "IssuesEvent" && e["action"] == "assigned" && same(&e["assignee"]);
    let is_bot = |e: &Value| e["actor"].as_str().is_some_and(|a| a.to_lowercase().ends_with("[bot]"));
    let my_pulls = w.pulls.iter().filter(|p| same(&p["user"])).map(|p| (&p["number"], true));
    let my_issues = w.issues.iter().filter(|i| i["assignees"].as_array().into_iter().flatten().any(same)).map(|i| (&i["number"], false));
    for (n, pull) in my_pulls.chain(my_issues) {
        let here = || w.events.iter().filter(|e| e["number"] == *n);
        let after = here().filter(|e| if is_comment(e) { same(&e["actor"]) } else { assigned_to_me(e) }).map(time).max().unwrap_or_default();
        let Some(e) = here().filter(|e| is_comment(e) && !same(&e["actor"]) && !is_bot(e)).max_by_key(|e| time(e)) else { continue };
        let called = e["mentions"].as_array().into_iter().flatten().any(|m| *m == me);
        if called || time(e) <= after || !recent(&e) {
            continue;
        }
        let what = if pull { "自分のプルリク" } else { "担当の" };
        push(6, "comment", format!("@{} が{} {} にコメントした", e["actor"].as_str().unwrap_or(""), what, title(e)), n, &e["at"], json!(body(e)));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1["at"].as_str().unwrap_or("").cmp(a.1["at"].as_str().unwrap_or(""))));
    out.into_iter().map(|(_, v)| v).collect()
}

async fn todo(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let me = p.login().await.map_err(explain)?;
    let got = feed(&p).await?;
    let all = |key: &str| got[key].as_array().cloned().unwrap_or_default();
    let (events, open) = (all("events"), all("pulls"));
    let mine: Vec<&Value> = open.iter().filter(|x| x["user"].as_str().is_some_and(|u| u.eq_ignore_ascii_case(&me))).collect();
    let numbers = mine.iter().filter_map(|x| x["number"].as_u64()).collect();
    let shas = mine.iter().filter_map(|x| view::text(x, "head_sha")).collect();
    let (h, s, o, r) = p.parts();
    let (verdicts, checks, issues, overview) = tokio::join!(
        pulls::pull_verdicts(s.clone(), o.clone(), r.clone(), numbers),
        actions::commits_checks(s.clone(), o.clone(), r.clone(), shas),
        crate::list_issues(h, s.clone(), o.clone(), r.clone(), Some("open".into()), None),
        actions::actions_overview(s, o, r),
    );
    // Actions の権限がなければ、実行の分は出さない
    let runs = overview.ok().map(view::lean).and_then(|v| v["runs"].as_array().cloned()).unwrap_or_default();
    let issues: Vec<Value> = list(&issues.map_err(explain)?)?.iter().map(view::issue).collect();
    let (verdicts, checks) = (verdicts.unwrap_or_default(), checks.unwrap_or_default());
    let found = todos(&Work { me: &me, pulls: &open, verdicts: &verdicts, checks: &checks, issues: &issues, events: &events, failing: &super::actions::failing(&runs), now: chrono::Local::now() });
    let mut lines: Vec<&str> = found.iter().filter_map(|t| t["what"].as_str()).collect();
    if lines.is_empty() {
        lines.push("今、することはありません");
    }
    Ok(Reply::json(json!(found)).text(lines.join("\n")))
}

// --- ヒストリーと成果物 ---

async fn history(args: Args) -> Result<Reply, Fail> {
    let limit = args.number_opt("--limit")?.unwrap_or(30) as usize;
    let p = Project::open(&args)?;
    crate::data::github_only(&p.owner)?;
    let (_, s, o, r) = p.parts();
    Ok(commits(json!(crate::github_history(s, o, r).await.map_err(explain)?), limit))
}

/// 履歴（GitHub のものと、この PC の git のもの）を、新しい順に limit 件表示する
pub fn commits(got: Value, limit: usize) -> Reply {
    let mut at: HashMap<&str, Vec<&str>> = HashMap::new();
    for f in got["refs"].as_array().into_iter().flatten() {
        at.entry(f["hash"].as_str().unwrap_or("")).or_default().push(f["name"].as_str().unwrap_or(""));
    }
    let all = got["commits"].as_array().cloned().unwrap_or_default();
    let (mut lines, mut out) = (Vec::new(), Vec::new());
    for c in all.iter().take(limit) {
        let hash = c["hash"].as_str().unwrap_or("");
        let refs = at.get(hash).cloned().unwrap_or_default();
        let short: String = hash.chars().take(7).collect();
        let names = if refs.is_empty() { String::new() } else { format!("  ({})", refs.join(", ")) };
        lines.push(format!("{} {} {}  {}{}", short, view::time(&c["date"]), c["author"].as_str().unwrap_or(""), c["subject"].as_str().unwrap_or(""), names));
        out.push(view::lean(json!({ "sha": hash, "date": c["date"], "author": c["author"], "subject": c["subject"], "parents": c["parents"], "refs": refs })));
    }
    let count = format!("{} 件（{} 件{}のうち）", out.len(), all.len(), if got["truncated"] == true { "以上" } else { "" });
    Reply::json(Value::Array(out)).text(lines.join("\n")).note(count)
}

async fn commit(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    crate::data::github_only(&p.owner)?;
    let (_, s, o, r) = p.parts();
    let got = crate::github_commit_detail(s, o, r, args.words[0].clone()).await.map_err(explain)?;
    Ok(Reply::json(json!({ "output": got.output })).text(got.output.trim_end()))
}

fn bytes_of(response: Response) -> Result<Vec<u8>, Fail> {
    match response.body().map_err(|e| e.to_string())? {
        InvokeResponseBody::Raw(bytes) => Ok(bytes),
        InvokeResponseBody::Json(text) => Ok(text.into_bytes()),
    }
}

async fn save_file(args: Args) -> Result<Reply, Fail> {
    let (sha, file) = (args.words[0].clone(), args.words[1].replace('\\', "/"));
    let out = std::path::absolute(args.need("--out")).map_err(|e| format!("{} を読めませんでした: {}", args.need("--out"), e))?;
    if out.exists() {
        return Err(format!("{} は、もうあります。別の名前を指定してください", out.display()).into());
    }
    let p = Project::open(&args)?;
    // この PC の作業フォルダにコミットがあれば、そこから読む（まだプッシュしていないコミットと、Git LFS のファイルも読める）
    let local = match folder_for(&p)? {
        Some(folder) => crate::git::media::media_read_commit(folder, sha.clone(), file.clone()).await,
        None => Err("作業フォルダが決まっていません".to_string()),
    };
    let bytes = match local {
        Ok(got) => bytes_of(got)?,
        Err(e) if p.is_local() => return Err(e.into()),
        Err(_) => {
            let (_, s, o, r) = p.parts();
            let got = artifacts::media_read_github(s, o, r, sha.clone(), file.clone()).await;
            bytes_of(got.map_err(|e| if e.starts_with("HTTP 404") { format!("コミット {} に {} がありません", sha, file) } else { explain(e) })?)?
        }
    };
    // 確認したあとに同じ名前のファイルができていても、上書きしない
    let made = std::fs::File::create_new(&out).and_then(|mut f| std::io::Write::write_all(&mut f, &bytes));
    made.map_err(|e| format!("{} に保存できませんでした: {}", out.display(), e))?;
    let path = out.display().to_string();
    Ok(Reply::json(json!({ "sha": sha, "path": file, "out": path, "size": bytes.len() })).text(&path).note(format!("{} を保存しました（{} バイト）", file, bytes.len())))
}

async fn files(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let folder = folder_for(&p)?;
    let (_, s, o, r) = p.parts();
    let got = view::lean(json!(artifacts::issue_artifacts(s, o, r, number as u32, folder).await.map_err(explain)?));
    let mut lines = Vec::new();
    for f in got["files"].as_array().into_iter().flatten() {
        let sha: String = f["sha"].as_str().unwrap_or("").chars().take(7).collect();
        let count = f["additions"].as_u64().map(|a| format!("  +{} −{}", a, f["deletions"].as_u64().unwrap_or(0))).unwrap_or_default();
        lines.push(format!("{} {} [{}]{}", sha, f["path"].as_str().unwrap_or(""), f["status"].as_str().unwrap_or(""), count));
    }
    if lines.is_empty() {
        lines.push("成果物はまだありません（コミットのメッセージに #番号 を書くと、つながります）".into());
    }
    Ok(Reply::json(got).text(lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-148（1.1 単体テスト仕様書）: 自分がすること（画面の「あなたがすること」と同じ見分け方。変更 23）
    #[test]
    fn collects_what_i_have_to_do() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 22).unwrap().and_hms_opt(12, 0, 0).unwrap().and_local_timezone(chrono::Local).unwrap();
        let at = |days: i64, hour: i64| (now - chrono::Duration::days(days) + chrono::Duration::hours(hour)).to_rfc3339();
        let pulls = vec![
            json!({ "number": 1, "title": "見て", "user": "a", "requested_reviewers": ["Me"], "head_sha": "x" }),
            json!({ "number": 2, "title": "自分の", "user": "me", "requested_reviewers": [], "head_sha": "s2", "draft": false }),
            json!({ "number": 3, "title": "通った", "user": "me", "requested_reviewers": [], "head_sha": "s3", "draft": false }),
        ];
        let verdicts = HashMap::from([("2".to_string(), json!({ "approved": ["b"], "changes_requested": ["a"] })), ("3".to_string(), json!({ "approved": ["b"], "changes_requested": [] }))]);
        let checks = HashMap::from([("s2".to_string(), json!({ "failure": 1 }))]);
        let issue = |n: i64, due: &str, who: &str| json!({ "number": n, "title": "仕事", "due": due, "assignees": [who] });
        let issues = vec![issue(10, "2026-12-20", "me"), issue(11, "2026-12-25", "me"), issue(12, "2026-12-26", "me"), issue(13, "2026-12-20", "a")];
        let comment = |n: i64, who: &str, when: String, body: &str, mentions: &[&str]| json!({ "type": "IssueCommentEvent", "action": "created", "number": n, "title": "t", "actor": who, "at": when, "body": body, "mentions": mentions });
        let assigned = |n: i64| json!({ "type": "IssuesEvent", "action": "assigned", "number": n, "title": "t", "actor": "a", "assignee": "me", "at": at(1, 0) });
        let events = vec![
            comment(20, "a", at(1, 0), "助けて\n<!-- lm:help -->", &["me"]),
            comment(21, "a", at(2, 0), "助けて\n<!-- lm:help -->", &["me"]),
            comment(21, "a", at(1, 0), "ok\n<!-- lm:help-done -->", &[]),
            comment(22, "a", at(1, 0), "@me さんに引き継ぎます。あとはこれ", &["me"]),
            assigned(22),
            assigned(23),
            comment(24, "a", at(3, 0), "@me どう？", &["me"]),
            comment(25, "a", at(15, 0), "@me 古い", &["me"]),
            comment(26, "me", at(1, 0), "@me 自分", &["me"]),
            // 担当の #10: 続いたコメントは新しい 1 つ。ボットは数えない
            comment(10, "a", at(4, 1), "どうする？", &[]),
            comment(10, "b", at(4, 2), "こうする？", &[]),
            comment(10, "github-actions[bot]", at(4, 3), "通った", &[]),
            // 担当の #11: 自分が返事を書いた後。#12: 担当になる前。#13: ほかの人の担当
            comment(11, "a", at(2, 1), "どうする？", &[]),
            comment(11, "me", at(2, 2), "こうする", &[]),
            comment(12, "a", at(2, 1), "だれか", &[]),
            json!({ "type": "IssuesEvent", "action": "assigned", "number": 12, "title": "t", "actor": "me", "assignee": "me", "at": at(1, 0) }),
            comment(13, "a", at(2, 1), "どうする？", &[]),
            // 自分のプルリク #2: 本文のあるレビューのコメント。#3: 承認は、コメントとしては出さない
            json!({ "type": "PullRequestReviewEvent", "action": "created", "review_state": "commented", "number": 2, "title": "t", "actor": "b", "at": at(5, 0), "body": "全体は", "mentions": [] }),
            json!({ "type": "PullRequestReviewEvent", "action": "created", "review_state": "approved", "number": 3, "title": "t", "actor": "b", "at": at(5, 0), "body": "よい", "mentions": [] }),
        ];
        let failing = vec![json!({ "id": 9, "name": "ビルド", "branch": "dev", "actor": "me", "created_at": at(1, 0) }), json!({ "id": 8, "name": "x", "branch": "y", "actor": "me", "pulls": [2] })];
        let got = todos(&Work { me: "me", pulls: &pulls, verdicts: &verdicts, checks: &checks, issues: &issues, events: &events, failing: &failing, now });
        let kinds: Vec<String> = got.iter().map(|t| format!("{} {}", t["kind"].as_str().unwrap(), t["number"])).collect();
        assert_eq!(kinds, ["help 20", "checks 2", "changes 2", "due 10", "review 1", "due 11", "approved 3", "run null", "handover 22", "mention 24", "comment 10", "comment 2", "assigned 23"]);
        assert_eq!(got[3]["what"], "担当の #10 仕事 の期限が 2 日過ぎている");
        assert_eq!(got[10]["what"], "@b が担当の #10 t にコメントした");
        assert_eq!(got[10]["detail"], "こうする？");
        assert_eq!(got[11]["what"], "@b が自分のプルリク #2 t にコメントした");
    }

    #[test]
    fn describes_what_happened() {
        let what = |v: Value| sentence(&v);
        assert_eq!(what(json!({ "type": "PullRequestEvent", "action": "closed", "merged": true, "number": 3, "title": "題" })).as_deref(), Some("プルリク #3 題 をマージ"));
        assert_eq!(what(json!({ "type": "IssuesEvent", "action": "closed", "number": 3, "title": "題", "state_reason": "not_planned" })).as_deref(), Some("#3 題 を閉じた（予定なし）"));
        assert_eq!(what(json!({ "type": "PushEvent", "ref": "main", "size": null })).as_deref(), Some("main にプッシュ"));
        assert_eq!(what(json!({ "type": "ReleaseEvent", "action": "published", "title": null, "ref": "1.0" })).as_deref(), Some("リリース 1.0 を公開"));
        assert_eq!(what(json!({ "type": "IssuesEvent", "action": "labeled", "number": 3 })), None);
        assert_eq!(what(json!({ "type": "WatchEvent" })), None);
    }

    #[test]
    fn shows_the_strongest_permission() {
        assert_eq!(role(&json!({ "permissions": { "pull": true, "push": true, "admin": false } })), "push");
        assert_eq!(role(&json!({ "permissions": { "pull": true, "push": true, "admin": true } })), "admin");
        assert_eq!(role(&json!({})), "pull");
    }
}
