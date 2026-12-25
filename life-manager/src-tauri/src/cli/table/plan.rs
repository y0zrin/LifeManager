//! ラベル・マイルストーン・テンプレート
use super::issue::milestone_of;
use crate::cli::project::{list, parse, text_of, Project};
use crate::cli::spec::{many, one, required, usage, Args, Danger, Fail, Opt, Reply, Spec, REPO};
use crate::cli::{change, payload, view};
use crate::github::templates::IssueTemplate;
use serde_json::{json, Value};

const COLOR: Opt = one("--color", "RRGGBB", "色（16 進の 6 桁）");
const DESCRIPTION: Opt = one("--description", "説明", "説明");
const MS_START: Opt = one("--start", "YYYY-MM-DD", "始まりの日（スプリントの進みの計算に使う。none で外す）");
const MS_DUE: Opt = one("--due", "YYYY-MM-DD", "期限（none で外す）");

pub const TABLE: &[Spec] = &[
    Spec {
        name: "label list",
        words: &[],
        about: "ラベルの一覧を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["list_labels"],
        run: |a| Box::pin(labels(a)),
    },
    Spec {
        name: "label create",
        words: &["名前"],
        about: "ラベルを作成する。リポジトリの持ち主に限る",
        opts: &[REPO, COLOR, DESCRIPTION],
        danger: Danger::Write,
        covers: &["create_label"],
        run: |a| Box::pin(label_create(a)),
    },
    Spec {
        name: "label edit",
        words: &["名前"],
        about: "ラベルの名前・色・説明を変更する（付いているタスクにも反映される）。リポジトリの持ち主に限る",
        opts: &[REPO, one("--name", "新しい名前", "新しい名前"), COLOR, DESCRIPTION],
        danger: Danger::Write,
        covers: &["update_label"],
        run: |a| Box::pin(label_edit(a)),
    },
    Spec {
        name: "label delete",
        words: &["名前"],
        about: "ラベルを削除する（付いている全部のタスクから外れる）。リポジトリの持ち主に限る",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["delete_label"],
        run: |a| Box::pin(label_delete(a)),
    },
    Spec {
        name: "label setup",
        words: &[],
        about: "アプリで使うラベル（優先 3 つ・セクション 4 つ）を作成する。もうあるものは変えない。リポジトリの持ち主に限る",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &["setup_labels"],
        run: |a| Box::pin(label_setup(a)),
    },
    Spec {
        name: "milestone list",
        words: &[],
        about: "マイルストーンの一覧を表示する",
        opts: &[REPO, one("--state", "open|closed|all", "開いているもの（省略したとき）・閉じたもの・全部")],
        danger: Danger::Read,
        covers: &["list_milestones", "list_closed_milestones"],
        run: |a| Box::pin(milestones(a)),
    },
    Spec {
        name: "milestone create",
        words: &["名前"],
        about: "マイルストーンを作成する",
        opts: &[REPO, DESCRIPTION, MS_START, MS_DUE],
        danger: Danger::Write,
        covers: &["create_milestone"],
        run: |a| Box::pin(milestone_create(a)),
    },
    Spec {
        name: "milestone edit",
        words: &["名前か番号"],
        about: "マイルストーンを変更する（指定した項目だけが変わる）",
        opts: &[REPO, one("--title", "名前", "新しい名前"), DESCRIPTION, MS_START, MS_DUE],
        danger: Danger::Write,
        covers: &["update_milestone"],
        run: |a| Box::pin(milestone_edit(a, None)),
    },
    Spec {
        name: "milestone close",
        words: &["名前か番号"],
        about: "マイルストーンを閉じる（タスクはそのまま残る）",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &["close_milestone"],
        run: |a| Box::pin(milestone_edit(a, Some("closed"))),
    },
    Spec {
        name: "milestone reopen",
        words: &["名前か番号"],
        about: "閉じたマイルストーンを開き直す",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(milestone_edit(a, Some("open"))),
    },
    Spec {
        name: "template list",
        words: &[],
        about: "タスクのテンプレートを表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["list_issue_templates"],
        run: |a| Box::pin(templates(a)),
    },
    Spec {
        name: "template add",
        words: &["ファイル名"],
        about: "タスクのテンプレートを追加する（GitHub では .github/ISSUE_TEMPLATE に 1 つのコミットで書く。同じファイル名があれば書き直す）",
        opts: &[
            REPO,
            required("--name", "名前", "選ぶときに表示する名前"),
            one("--about", "説明", "いつ使うか"),
            one("--title", "題の頭", "題の始めに付ける文字（[バグ] など）"),
            many("--label", "ラベル", "付けるラベル"),
            one("--body", "本文", "本文のひな形"),
            one("--body-file", "ファイル", "本文のひな形を UTF-8 のファイルから読む（- なら標準入力）"),
        ],
        danger: Danger::Write,
        covers: &["add_issue_templates"],
        run: |a| Box::pin(template_add(a)),
    },
];

async fn labels(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let all: Vec<Value> = list(&crate::list_labels(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?)?.iter().map(view::label).collect();
    let lines: Vec<String> = all.iter().filter_map(|l| view::text(l, "name")).collect();
    Ok(Reply::json(Value::Array(all)).text(lines.join("\n")))
}

async fn milestones(args: Args) -> Result<Reply, Fail> {
    let state = args.get("--state").unwrap_or_else(|| "open".into());
    if !["open", "closed", "all"].contains(&state.as_str()) {
        return usage(format!("--state は open・closed・all のどれかです（{} は使えません）", state));
    }
    let p = Project::open(&args)?;
    let mut all: Vec<Value> = Vec::new();
    if state != "closed" {
        let (h, s, o, r) = p.parts();
        all.extend(list(&crate::list_milestones(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?)?);
    }
    if state != "open" {
        let (h, s, o, r) = p.parts();
        all.extend(list(&crate::list_closed_milestones(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?)?);
    }
    let all: Vec<Value> = all.iter().map(view::milestone).collect();
    let lines: Vec<String> = all
        .iter()
        .map(|m| {
            let count = |k: &str| m[k].as_u64().unwrap_or(0);
            let due = view::text(m, "due").map(|d| format!("  〜{}", d)).unwrap_or_default();
            format!("{} {}  {}/{} 件完了{}", m["number"], m["title"].as_str().unwrap_or(""), count("closed_issues"), count("closed_issues") + count("open_issues"), due)
        })
        .collect();
    Ok(Reply::json(Value::Array(all)).text(lines.join("\n")))
}

async fn templates(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let all = crate::list_issue_templates(h, s, o, r).await.map_err(|e| payload::describe_error(&e))?;
    let lines: Vec<String> = all.iter().map(|t| format!("{}  {}", t.file, t.name)).collect();
    Ok(Reply::json(json!(all)).text(lines.join("\n")))
}

fn explain(e: String) -> String {
    payload::describe_error(&e)
}

/// 色「#RRGGBB」「RRGGBB」。省略したときは灰色（GitHub の、色を決めていないラベルと同じ）
fn color_of(args: &Args, default: &str) -> Result<String, Fail> {
    let color = args.get("--color").unwrap_or_else(|| default.into());
    let hex = color.trim_start_matches('#').to_uppercase();
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return usage(format!("--color は 1D76DB のような 16 進の 6 桁で指定してください（{} は使えません）", color));
    }
    Ok(hex)
}

async fn find_label(p: &Project, name: &str) -> Result<Value, Fail> {
    let (h, s, o, r) = p.parts();
    let all = list(&crate::list_labels(h, s, o, r).await.map_err(explain)?)?;
    all.iter().find(|l| l["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).map(view::label).ok_or_else(|| format!("ラベル「{}」がありません", name).into())
}

/// ラベルを作る・変える・消すのは、アプリと同じく、リポジトリの持ち主（管理者）に限る（#270）。
/// タスクに付ける・外すのと、見積もりを付けたときに「見積:」のラベルができるのは、だれでもできる
async fn owner_only(p: &Project) -> Result<(), Fail> {
    if p.is_local() {
        return Ok(());
    }
    let (_, s, o, r) = p.parts();
    let info = crate::github::pulls::pull_repo_info(s, o, r).await.map_err(explain)?;
    can_change_labels(&info)
}

fn can_change_labels(info: &Value) -> Result<(), Fail> {
    if info["is_admin"] == true {
        return Ok(());
    }
    Err("ラベルを作成・変更・削除できるのは、リポジトリの持ち主（管理者）に限ります。タスクにラベルを付ける・外すのは issue edit でできます".into())
}

async fn label_create(args: Args) -> Result<Reply, Fail> {
    let color = color_of(&args, "EDEDED")?;
    let p = Project::open(&args)?;
    owner_only(&p).await?;
    let name = args.words[0].clone();
    if find_label(&p, &name).await.is_ok() {
        return Err(format!("ラベル「{}」は、もうあります", name).into());
    }
    let (h, s, o, r) = p.parts();
    crate::create_label(h, s, o, r, name.clone(), color, args.get("--description").unwrap_or_default()).await.map_err(explain)?;
    Ok(Reply::json(find_label(&p, &name).await?).text(name.clone()).note(format!("{} にラベル「{}」を作成しました", p.full(), name)))
}

async fn label_edit(args: Args) -> Result<Reply, Fail> {
    if !args.any_value_except(&["--repo"]) {
        return usage("--name・--color・--description のどれかを指定してください");
    }
    let p = Project::open(&args)?;
    owner_only(&p).await?;
    let now = find_label(&p, &args.words[0]).await?;
    let color = color_of(&args, now["color"].as_str().unwrap_or("EDEDED"))?;
    let old = now["name"].as_str().unwrap_or_default().to_string();
    let name = args.get("--name").unwrap_or_else(|| old.clone());
    let description = args.get("--description").unwrap_or_else(|| now["description"].as_str().unwrap_or("").to_string());
    let (h, s, o, r) = p.parts();
    crate::update_label(h, s, o, r, old.clone(), name.clone(), color, description).await.map_err(explain)?;
    Ok(Reply::json(find_label(&p, &name).await?).text(name).note(format!("{} のラベル「{}」を変更しました", p.full(), old)))
}

async fn label_delete(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    owner_only(&p).await?;
    let found = find_label(&p, &args.words[0]).await?;
    let name = found["name"].as_str().unwrap_or_default().to_string();
    let (h, s, o, r) = p.parts();
    crate::delete_label(h, s, o, r, name.clone()).await.map_err(explain)?;
    Ok(Reply::json(json!({ "deleted": found })).text(name.clone()).note(format!("{} のラベル「{}」を削除しました", p.full(), name)))
}

async fn label_setup(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    owner_only(&p).await?;
    let (h, s, o, r) = p.parts();
    let message = crate::setup_labels(h, s, o, r).await.map_err(explain)?;
    Ok(Reply::json(json!({ "message": message })).text(message))
}

/// マイルストーンの始まりの日は、説明の「開始: YYYY-MM-DD」の行に書く（画面の src/lib/sprint.ts と同じ）
fn with_start(description: &str, start: Option<&str>) -> String {
    let text = description.lines().filter(|l| view::start_line(l).is_none()).collect::<Vec<_>>().join("\n").trim().to_string();
    match start {
        None => text,
        Some(d) if text.is_empty() => format!("開始: {}", d),
        Some(d) => format!("{}\n開始: {}", text, d),
    }
}

/// 日付のオプション。none なら Some(None)
fn day(args: &Args, name: &str) -> Result<Option<Option<String>>, Fail> {
    match args.get(name) {
        None => Ok(None),
        Some(v) if v == "none" => Ok(Some(None)),
        Some(v) => Ok(Some(Some(change::date(name, &v)?))),
    }
}

async fn milestone_create(args: Args) -> Result<Reply, Fail> {
    let (start, due) = (day(&args, "--start")?.flatten(), day(&args, "--due")?.flatten());
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let description = with_start(&args.get("--description").unwrap_or_default(), start.as_deref());
    let title = args.words[0].clone();
    let made = parse(&crate::create_milestone(h, s, o, r, title.clone(), description, due.map(|d| format!("{}T00:00:00Z", d))).await.map_err(explain)?)?;
    let made = view::milestone(&made);
    Ok(Reply::json(made.clone()).text(format!("{} {}", made["number"], title)).note(format!("{} にマイルストーン「{}」を作成しました", p.full(), title)))
}

async fn milestone_edit(args: Args, state: Option<&'static str>) -> Result<Reply, Fail> {
    if state.is_none() && !args.any_value_except(&["--repo"]) {
        return usage("変更する項目（--title・--description・--start・--due）を指定してください");
    }
    let (start, due) = (day(&args, "--start")?, day(&args, "--due")?);
    let p = Project::open(&args)?;
    let number = milestone_of(&p, &args.words[0]).await?;
    let description = if start.is_some() || args.get("--description").is_some() {
        let now = current_milestone(&p, number).await?["description"].as_str().unwrap_or("").to_string();
        let kept = now.lines().find_map(view::start_line).map(String::from);
        Some(with_start(&args.get("--description").unwrap_or(now), start.unwrap_or(kept).as_deref()))
    } else {
        None
    };
    let (h, s, o, r) = p.parts();
    // 期限の空の文字は「外す」
    let due = due.map(|d| d.map(|d| format!("{}T00:00:00Z", d)).unwrap_or_default());
    let done = parse(&crate::update_milestone(h, s, o, r, number, args.get("--title"), description, due, state.map(String::from)).await.map_err(explain)?)?;
    let done = view::milestone(&done);
    let what = match state {
        Some("closed") => "閉じました",
        Some(_) => "開き直しました",
        None => "変更しました",
    };
    let title = done["title"].as_str().unwrap_or("").to_string();
    Ok(Reply::json(done).text(format!("{} {}", number, title)).note(format!("{} のマイルストーン「{}」を{}", p.full(), title, what)))
}

async fn current_milestone(p: &Project, number: i64) -> Result<Value, Fail> {
    let (h, s, o, r) = p.parts();
    let mut all = list(&crate::list_milestones(h.clone(), s.clone(), o.clone(), r.clone()).await.map_err(explain)?)?;
    all.extend(list(&crate::list_closed_milestones(h, s, o, r).await.map_err(explain)?)?);
    all.into_iter().find(|m| m["number"] == number).ok_or_else(|| "マイルストーンが見つかりません".into())
}

async fn template_add(args: Args) -> Result<Reply, Fail> {
    let file = args.words[0].clone();
    if !file.ends_with(".md") || file.contains(['/', '\\']) {
        return usage(format!("ファイル名は bug.md のような形で指定してください（{} は使えません）", file));
    }
    let template = IssueTemplate {
        file,
        name: args.need("--name"),
        about: args.get("--about").unwrap_or_default(),
        title: args.get("--title").unwrap_or_default(),
        labels: args.all("--label"),
        body: text_of(&args, "--body", "--body-file")?.unwrap_or_default(),
    };
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let name = template.name.clone();
    // 先に今のテンプレートを読んでおく（アプリの処理は、前に読んだ一覧に、追加したものを足して返す）
    crate::list_issue_templates(h.clone(), s.clone(), o.clone(), r.clone()).await.map_err(explain)?;
    let all = crate::add_issue_templates(h, s, o, r, vec![template], format!("Issue テンプレートを追加（{}）", name)).await.map_err(explain)?;
    Ok(Reply::json(json!(all)).text(all.iter().map(|t| t.file.clone()).collect::<Vec<_>>().join("\n")).note(format!("{} にテンプレート「{}」を追加しました", p.full(), name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // #270: ラベルを変えられるのは、リポジトリの管理者に限る（権限を読めないときも断る）
    #[test]
    fn only_the_owner_can_change_labels() {
        assert!(can_change_labels(&json!({ "is_admin": true, "can_push": true })).is_ok());
        assert!(can_change_labels(&json!({ "is_admin": false, "can_push": true })).is_err());
        assert!(can_change_labels(&json!({})).is_err());
    }

    // UT-139（1.1 単体テスト仕様書）: マイルストーンの始まりの日は、説明の「開始:」の行に書く（変更 23。画面の sprint.ts と同じ）
    #[test]
    fn writes_the_start_date_in_the_description() {
        assert_eq!(with_start("α版", Some("2026-12-01")), "α版\n開始: 2026-12-01");
        assert_eq!(with_start("α版\n開始: 2026-11-01", Some("2026-12-01")), "α版\n開始: 2026-12-01");
        assert_eq!(with_start("α版\r\n開始：2026-11-01", None), "α版");
        assert_eq!(with_start("", Some("2026-12-01")), "開始: 2026-12-01");
        let m = view::milestone(&json!({ "number": 1, "title": "α", "description": "遊べる\n開始: 2026-12-01", "due_on": "2026-12-31T00:00:00Z" }));
        assert_eq!((&m["start"], &m["due"], &m["description"]), (&json!("2026-12-01"), &json!("2026-12-31"), &json!("遊べる")));
    }
}
