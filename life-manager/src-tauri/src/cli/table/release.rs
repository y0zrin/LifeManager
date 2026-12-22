//! リリース。作成は下書きまでにし、公開は別のコマンド（release publish）で行う
use super::issue::explain;
use crate::cli::project::{text_of, Project};
use crate::cli::spec::{flag, one, usage, Args, Danger, Fail, Opt, Reply, Spec, REPO};
use crate::cli::{payload, view};
use crate::github::releases;
use serde_json::{json, Value};

const NOTES: Opt = one("--notes", "本文", "リリースノート");
const NOTES_FILE: Opt = one("--notes-file", "ファイル", "リリースノートを UTF-8 のファイルから読む（- なら標準入力）");
const FROM_MILESTONE: Opt = one("--milestone", "名前か番号", "このマイルストーンで完了したタスクから、リリースノートを作る");
const TARGET: Opt = one("--target", "ブランチ", "タグを付けるブランチ（省略すると既定のブランチ。タグがもうあれば使わない）");

pub const TABLE: &[Spec] = &[
    Spec {
        name: "release list",
        words: &[],
        about: "リリースの一覧を、新しい順に表示する（下書きは、書き込める人にだけ出る）",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["list_releases"],
        run: |a| Box::pin(release_list(a)),
    },
    Spec {
        name: "release show",
        words: &["タグ"],
        about: "リリースの中身（ノートと、添えたファイル）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &[],
        run: |a| Box::pin(show(a)),
    },
    Spec {
        name: "release notes",
        words: &[],
        about: "リリースノートの案を表示する（--milestone か --tag のどちらか。何も書き込まない）",
        opts: &[
            REPO,
            FROM_MILESTONE,
            one("--tag", "タグ", "前のリリースからこのタグまでにマージしたプルリクから、GitHub が作る"),
            TARGET,
            one("--previous", "タグ", "どのタグからの分か（--tag のとき。省略すると GitHub が決める）"),
        ],
        danger: Danger::Read,
        covers: &["release_milestones", "milestone_closed_issues", "generate_release_notes"],
        run: |a| Box::pin(notes(a)),
    },
    Spec {
        name: "release create",
        words: &["タグ"],
        about: "リリースを下書きで作成する（公開は release publish で行う）",
        opts: &[REPO, one("--name", "題", "題（省略するとタグと同じ）"), TARGET, NOTES, NOTES_FILE, FROM_MILESTONE, flag("--prerelease", "試用版にする")],
        danger: Danger::Write,
        covers: &["create_release"],
        run: |a| Box::pin(create(a)),
    },
    Spec {
        name: "release edit",
        words: &["タグ"],
        about: "リリースの題・ノート・試用版かどうかを変更する",
        opts: &[REPO, one("--name", "題", "新しい題"), NOTES, NOTES_FILE, one("--prerelease", "on|off", "試用版にする・やめる"), flag("--latest", "「最新」にする（公開してあるもの）")],
        danger: Danger::Write,
        covers: &["update_release"],
        run: |a| Box::pin(edit(a)),
    },
    Spec {
        name: "release upload",
        words: &["タグ", "ファイル…"],
        about: "リリースに、この PC のファイルを添える（1 つ 2 GB まで）",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &["upload_release_asset"],
        run: |a| Box::pin(upload(a)),
    },
    Spec {
        name: "release publish",
        words: &["タグ"],
        about: "下書きのリリースを公開する（タグが付き、見られる人に知らせが届く）",
        opts: &[REPO, flag("--not-latest", "「最新」にしない")],
        danger: Danger::Confirm,
        covers: &[],
        run: |a| Box::pin(publish(a)),
    },
];

/// タグに使えない名前（git の決まり。画面の src/lib/releases.ts の badTag と同じ）
fn check_tag(tag: &str) -> Result<(), Fail> {
    let wrong = tag.is_empty() || tag.contains(|c: char| c.is_whitespace() || "~^:?*[\\".contains(c)) || tag.contains("..") || tag.contains("@{") || tag.ends_with(['.', '/']) || tag.starts_with('-');
    if wrong {
        return usage(format!("「{}」は、タグの名前に使えません（空白や ~ ^ : ? * [ \\ などは入れられません）", tag));
    }
    Ok(())
}

/// マイルストーンの、完了したタスクからリリースノートを作る（画面の src/lib/releases.ts の notesFromIssues と同じ）
fn notes_from(issues: &[Value], milestone: &str) -> String {
    let has = |i: &Value, wanted: &[&str]| view::words(&i["labels"]).iter().any(|l| wanted.contains(&l.as_str()));
    let mut all: Vec<&Value> = issues
        .iter()
        .filter(|i| i["state_reason"] != "not_planned" && i["state_reason"] != "duplicate" && !has(i, &["種別:メモ", "種別:ルーチン"]))
        .collect();
    all.sort_by_key(|i| i["number"].as_i64());
    let (features, rest): (Vec<&Value>, Vec<&Value>) = all.iter().partition(|i| has(i, &["種別:イシュー", "種別:機能", "enhancement", "feature"]));
    let (fixes, others): (Vec<&Value>, Vec<&Value>) = rest.into_iter().partition(|i| has(i, &["種別:バグ", "bug"]));
    let mut out = format!("## {}\n", milestone);
    for (title, items) in [("新しい機能", features), ("直した不具合", fixes), ("そのほか", others)] {
        if !items.is_empty() {
            let lines: Vec<String> = items.iter().map(|i| format!("- {} (#{})\n", i["title"].as_str().unwrap_or(""), i["number"])).collect();
            out.push_str(&format!("\n### {}\n{}", title, lines.concat()));
        }
    }
    let mut people: Vec<String> = Vec::new();
    for i in &all {
        let mut names = view::words(&i["assignees"]);
        if names.is_empty() {
            names.extend(view::text(i, "user"));
        }
        people.extend(names.into_iter().map(|n| format!("@{}", n)));
    }
    let mut seen = std::collections::HashSet::new();
    people.retain(|p| seen.insert(p.clone()));
    if !people.is_empty() {
        out.push_str(&format!("\nありがとう: {}\n", people.join("・")));
    }
    out
}

async fn milestone_notes(p: &Project, wanted: &str) -> Result<String, Fail> {
    let (_, s, o, r) = p.parts();
    let all = releases::release_milestones(s.clone(), o.clone(), r.clone()).await.map_err(explain)?;
    let number = payload::find_milestone(&all, wanted)?;
    let title = all.iter().find(|m| m["number"] == number).and_then(|m| view::text(m, "title")).unwrap_or_default();
    let issues = releases::milestone_closed_issues(s, o, r, number).await.map_err(explain)?;
    Ok(notes_from(&issues, &title))
}

async fn target_of(p: &Project, args: &Args) -> Result<String, Fail> {
    if let Some(t) = args.get("--target") {
        return Ok(t);
    }
    let (_, s, o, r) = p.parts();
    let info = crate::github::pulls::pull_repo_info(s, o, r).await.map_err(explain)?;
    Ok(view::text(&info, "default_branch").unwrap_or_else(|| "main".into()))
}

/// リリースノート（--notes・--notes-file・--milestone のどれか 1 つ）
async fn notes_of(p: &Project, args: &Args) -> Result<Option<String>, Fail> {
    let text = text_of(args, "--notes", "--notes-file")?;
    match (text, args.get("--milestone")) {
        (Some(_), Some(_)) => usage("--milestone と、--notes・--notes-file は、どちらかを指定してください"),
        (None, Some(m)) => milestone_notes(p, &m).await.map(Some),
        (text, None) => Ok(text),
    }
}

async fn all_releases(p: &Project) -> Result<Vec<Value>, Fail> {
    let (_, s, o, r) = p.parts();
    Ok(releases::list_releases(s, o, r).await.map_err(explain)?)
}

/// 名前（タグ）で 1 件を探す。作成したばかりの下書きは、GitHub の一覧に出るまで少しかかるので、なければ 1 回だけ読み直す
async fn find(p: &Project, tag: &str) -> Result<Value, Fail> {
    let mut all = all_releases(p).await?;
    if !all.iter().any(|r| r["tag_name"] == tag) {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        all = all_releases(p).await?;
    }
    if let Some(r) = all.iter().find(|r| r["tag_name"] == tag) {
        return Ok(r.clone());
    }
    let names: Vec<&str> = all.iter().take(10).filter_map(|r| r["tag_name"].as_str()).collect();
    Err(format!("タグ「{}」のリリースがありません（新しいもの: {}）", tag, if names.is_empty() { "なし".into() } else { names.join("・") }).into())
}

fn line(r: &Value) -> String {
    let word = |key: &str| r[key].as_str().unwrap_or("");
    let marks: Vec<&str> = [("draft", "下書き"), ("prerelease", "試用版"), ("latest", "最新")].iter().filter(|(k, _)| r[*k] == true).map(|(_, n)| *n).collect();
    let mark = if marks.is_empty() { String::new() } else { format!(" [{}]", marks.join("・")) };
    let when = if r["published_at"].is_null() { &r["created_at"] } else { &r["published_at"] };
    format!("{}{}  {}  {}", word("tag_name"), mark, word("name"), view::time(when))
}

/// 結果の形（id は、アプリの中でだけ使うので外す）
fn shape(r: &Value) -> Value {
    let mut out = view::lean(r.clone());
    if let Some(map) = out.as_object_mut() {
        map.remove("id");
        if let Some(tag) = map.remove("tag_name") {
            map.insert("tag".into(), tag);
        }
    }
    out
}

async fn release_list(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let all = all_releases(&p).await?;
    let text = all.iter().map(line).collect::<Vec<_>>().join("\n");
    let mut out: Vec<Value> = all.iter().map(shape).collect();
    for r in out.iter_mut().filter_map(|r| r.as_object_mut()) {
        r.remove("body");
    }
    Ok(Reply::json(Value::Array(out)).text(text).note(format!("{} 件", all.len())))
}

async fn show(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let r = find(&p, &args.words[0]).await?;
    let mut text = format!("{}\n{}\n\n{}\n", line(&r), r["html_url"].as_str().unwrap_or(""), r["body"].as_str().unwrap_or("").trim_end());
    for a in r["assets"].as_array().into_iter().flatten() {
        text.push_str(&format!("\n{}  {} バイト・{} 回ダウンロード  {}", a["name"].as_str().unwrap_or(""), a["size"], a["download_count"], a["browser_download_url"].as_str().unwrap_or("")));
    }
    Ok(Reply::json(shape(&r)).text(text.trim_end()))
}

async fn notes(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let body = match (args.get("--milestone"), args.get("--tag")) {
        (Some(m), None) => milestone_notes(&p, &m).await?,
        (None, Some(tag)) => {
            check_tag(&tag)?;
            let target = target_of(&p, &args).await?;
            let (_, s, o, r) = p.parts();
            let got = releases::generate_release_notes(s, o, r, tag, target, args.get("--previous")).await.map_err(explain)?;
            view::text(&got, "body").unwrap_or_default()
        }
        _ => return usage("--milestone か --tag の、どちらか 1 つを指定してください"),
    };
    Ok(Reply::json(json!({ "body": body })).text(body.trim_end()))
}

/// 書き込んだリリースの結果
async fn wrote(p: &Project, release: &Value, note: String) -> Result<Reply, Fail> {
    let url = release["html_url"].as_str().unwrap_or("").to_string();
    let json = json!({ "login": p.login().await.unwrap_or_default(), "repo": p.full(), "tag": release["tag_name"], "url": url, "release": shape(release) });
    Ok(Reply::json(json).text(format!("{} {}", release["tag_name"].as_str().unwrap_or(""), url)).note(note))
}

async fn create(args: Args) -> Result<Reply, Fail> {
    let tag = args.words[0].trim().to_string();
    check_tag(&tag)?;
    let p = Project::open(&args)?;
    // 下書きは、GitHub では同じタグで何個でも作れるので、先に見る
    if all_releases(&p).await?.iter().any(|r| r["tag_name"] == tag) {
        return Err(format!("タグ「{}」のリリースは、もうあります（変更は release edit で行います）", tag).into());
    }
    let body = notes_of(&p, &args).await?.unwrap_or_default();
    let target = target_of(&p, &args).await?;
    let name = args.get("--name").unwrap_or_else(|| tag.clone());
    let (_, s, o, r) = p.parts();
    let made = releases::create_release(s, o, r, tag.clone(), target, name, body, true, args.has("--prerelease"), false).await.map_err(explain)?;
    wrote(&p, &made, format!("{} にリリース {} を下書きで作成しました（公開するときは release publish {}）", p.full(), tag, tag)).await
}

async fn edit(args: Args) -> Result<Reply, Fail> {
    let body = text_of(&args, "--notes", "--notes-file")?;
    let prerelease = match args.get("--prerelease").as_deref() {
        None => None,
        Some("on") => Some(true),
        Some("off") => Some(false),
        Some(other) => return usage(format!("--prerelease は on か off です（{} は使えません）", other)),
    };
    let latest = args.has("--latest").then_some(true);
    let name = args.get("--name");
    if name.is_none() && body.is_none() && prerelease.is_none() && latest.is_none() {
        return usage("変更する項目を指定してください（--name・--notes・--notes-file・--prerelease・--latest）");
    }
    let p = Project::open(&args)?;
    let now = find(&p, &args.words[0]).await?;
    if latest.is_some() && (now["draft"] == true || prerelease.unwrap_or(now["prerelease"] == true)) {
        return Err("下書きと試用版は「最新」にできません".into());
    }
    let (_, s, o, r) = p.parts();
    let done = releases::update_release(s, o, r, now["id"].as_u64().unwrap_or(0), name, body, None, prerelease, latest).await.map_err(explain)?;
    wrote(&p, &done, format!("{} のリリース {} を変更しました", p.full(), args.words[0])).await
}

async fn upload(args: Args) -> Result<Reply, Fail> {
    let files = &args.words[1..];
    if let Some(missing) = files.iter().find(|f| !std::path::Path::new(f).is_file()) {
        return Err(format!("ファイル {} がありません", missing).into());
    }
    let p = Project::open(&args)?;
    let release = find(&p, &args.words[0]).await?;
    let mut done: Vec<Value> = Vec::new();
    for f in files {
        let (_, s, o, r) = p.parts();
        match releases::upload_release_asset(s, o, r, release["id"].as_u64().unwrap_or(0), f.clone()).await {
            Ok(a) => done.push(json!({ "name": a["name"], "size": a["size"], "url": a["browser_download_url"] })),
            Err(e) => {
                let ok: Vec<&str> = done.iter().filter_map(|a| a["name"].as_str()).collect();
                return Err(format!("{}\n添え終わったファイル: {}", explain(e), if ok.is_empty() { "なし".into() } else { ok.join("・") }).into());
            }
        }
    }
    let text: Vec<String> = done.iter().map(|a| format!("{} {}", a["name"].as_str().unwrap_or(""), a["url"].as_str().unwrap_or(""))).collect();
    let note = format!("{} のリリース {} に、ファイルを {} 件添えました", p.full(), args.words[0], done.len());
    Ok(Reply::json(json!({ "repo": p.full(), "tag": args.words[0], "assets": done })).text(text.join("\n")).note(note))
}

async fn publish(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let now = find(&p, &args.words[0]).await?;
    if now["draft"] != true {
        return Err(format!("リリース {} は、もう公開してあります", args.words[0]).into());
    }
    let latest = !args.has("--not-latest") && now["prerelease"] != true;
    let (_, s, o, r) = p.parts();
    let done = releases::update_release(s, o, r, now["id"].as_u64().unwrap_or(0), None, None, Some(false), None, Some(latest)).await.map_err(explain)?;
    wrote(&p, &done, format!("{} のリリース {} を公開しました{}", p.full(), args.words[0], if latest { "（最新）" } else { "" })).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-147（1.1 単体テスト仕様書）: マイルストーンから作るリリースノートと、タグの名前（変更 23）
    #[test]
    fn writes_notes_from_a_milestone() {
        let issue = |n: i64, title: &str, label: &str, reason: &str, who: &[&str]| json!({ "number": n, "title": title, "labels": [label], "state_reason": reason, "assignees": who, "user": "me" });
        let issues = vec![
            issue(5, "直す", "種別:バグ", "completed", &["b"]),
            issue(2, "作る", "種別:イシュー", "completed", &[]),
            issue(3, "やめた", "種別:イシュー", "not_planned", &["c"]),
            issue(4, "メモ", "種別:メモ", "completed", &["c"]),
            issue(6, "ほか", "bugs", "completed", &["me", "b"]),
        ];
        assert_eq!(
            notes_from(&issues, "1.1"),
            "## 1.1\n\n### 新しい機能\n- 作る (#2)\n\n### 直した不具合\n- 直す (#5)\n\n### そのほか\n- ほか (#6)\n\nありがとう: @me・@b\n"
        );
        assert_eq!(notes_from(&[], "1.1"), "## 1.1\n");
    }

    #[test]
    fn refuses_a_bad_tag() {
        for ok in ["1.1.0", "v1.0-beta.1", "版/1"] {
            assert!(check_tag(ok).is_ok(), "{}", ok);
        }
        for wrong in ["", "a b", "a..b", "-a", "a.", "a/", "a:b", "a@{b"] {
            assert!(check_tag(wrong).is_err(), "{}", wrong);
        }
    }
}
