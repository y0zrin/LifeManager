//! 日誌（人ごとのノート・明日の予定）と日報
use crate::cli::project::{body_of, list, Project};
use crate::cli::spec::{flag, many, number_of, one, required, usage, Args, Danger, Fail, Opt, Reply, Spec, BODY_FILE, REPO};
use crate::cli::{change, payload};
use crate::journal::notes::{self, Day, Item};
use serde_json::{json, Value};

const DATE: Opt = one("--date", "YYYY-MM-DD", "日付（省略すると今日）");
const PERSON: Opt = one("--person", "名前", "だれの日誌か（省略すると自分）");

pub const TABLE: &[Spec] = &[
    Spec {
        name: "journal days",
        words: &[],
        about: "日誌を書いた日と人を表示する",
        opts: &[REPO, one("--month", "YYYY-MM", "この月だけ")],
        danger: Danger::Read,
        covers: &["list_journal_days"],
        run: |a| Box::pin(days(a)),
    },
    Spec {
        name: "journal show",
        words: &[],
        about: "その日の日誌（ノート・明日の予定・終えたタスク・作ったメモ）を表示する",
        opts: &[REPO, DATE, PERSON, flag("--all", "ノートを書いた全員の分")],
        danger: Danger::Read,
        covers: &["get_journal_notes"],
        run: |a| Box::pin(show(a)),
    },
    Spec {
        name: "journal write",
        words: &[],
        about: "自分の日誌を書く（指定しなかった方〔ノート・明日の予定〕は、そのまま残る。GitHub のプロジェクトでは、既定のブランチにすぐコミットする）",
        opts: &[
            REPO,
            DATE,
            one("--body", "本文", "ノートを書き直す（今のノートは消えるので、足すときは --append も付ける）"),
            BODY_FILE,
            flag("--append", "今のノートの後ろに追加する"),
            many("--plan", "番号", "明日の予定にするタスク（全部を書き直す。none で空にする）"),
        ],
        danger: Danger::Write,
        covers: &["save_journal_notes"],
        run: |a| Box::pin(write(a)),
    },
    Spec {
        name: "journal report",
        words: &[],
        about: "日報の文（ノート・終えたタスク・明日の予定など）を表示する",
        opts: &[REPO, DATE],
        danger: Danger::Read,
        covers: &[],
        run: |a| Box::pin(report(a)),
    },
    Spec {
        name: "journal send",
        words: &[],
        about: "日報を、チームの Discord に送る（送る文は journal report で確認できる）",
        opts: &[REPO, DATE],
        danger: Danger::Confirm,
        covers: &["send_daily_report"],
        run: |a| Box::pin(send(a)),
    },
    Spec {
        name: "journal export",
        words: &[],
        about: "日誌を Markdown のファイルに書き出す",
        opts: &[REPO, DATE, PERSON, required("--file", "ファイル", "書き出す先（もうあるファイルには書かない）")],
        danger: Danger::Write,
        covers: &["export_journal_markdown"],
        run: |a| Box::pin(export(a)),
    },
];

fn explain(e: String) -> String {
    payload::describe_error(&e)
}

fn date_of(args: &Args) -> Result<String, Fail> {
    match args.get("--date") {
        Some(d) => change::date("--date", &d),
        None => Ok(chrono::Local::now().format("%Y-%m-%d").to_string()),
    }
}

async fn days(args: Args) -> Result<Reply, Fail> {
    let month = args.get("--month").unwrap_or_default();
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let mut all = crate::list_journal_days(h, s, o, r).await.map_err(explain)?;
    all.retain(|d| d.date.starts_with(&month));
    all.sort_by(|a, b| (&a.date, &a.person).cmp(&(&b.date, &b.person)));
    let text: Vec<String> = all.iter().map(|d| format!("{} {}", d.date, d.person)).collect();
    Ok(Reply::json(json!(all.iter().map(|d| json!({ "date": d.date, "person": d.person })).collect::<Vec<_>>())).text(text.join("\n")))
}

/// 開いているタスクと閉じたタスクの全部
async fn all_issues(p: &Project) -> Result<Vec<Value>, Fail> {
    let (h, s, o, r) = p.parts();
    Ok(list(&crate::list_issues(h, s, o, r, Some("all".into()), Some(false)).await.map_err(explain)?)?)
}

/// 1 人の 1 日を組み立てる
fn day_of(p: &Project, date: &str, person: &str, body: &str, issues: &[Value]) -> Day {
    let (note, plan) = notes::split(body);
    // ローカルのみのプロジェクトは使う人が 1 人で、担当を付けないことが多いので、人で絞らない（画面と同じ）
    let (done, memos, in_progress) = notes::member_day(issues, if p.is_local() { None } else { Some(person) }, date);
    Day { date: date.into(), person: person.into(), note, plan, done, memos, in_progress }
}

/// その日の、選んだ人の日誌
async fn read(p: &Project, args: &Args) -> Result<Vec<Day>, Fail> {
    let date = date_of(args)?;
    let (h, s, o, r) = p.parts();
    let written = crate::get_journal_notes(h, s, o, r, date.clone()).await.map_err(explain)?;
    let issues = all_issues(p).await?;
    if args.has("--all") {
        return Ok(written.iter().map(|n| day_of(p, &date, &n.person, &n.body, &issues)).collect());
    }
    let person = match args.get("--person") {
        Some(x) if x != "@me" => x,
        _ => p.login().await.map_err(explain)?,
    };
    let body = written.iter().find(|n| n.person.eq_ignore_ascii_case(&person)).map(|n| n.body.as_str()).unwrap_or("");
    Ok(vec![day_of(p, &date, &person, body, &issues)])
}

async fn show(args: Args) -> Result<Reply, Fail> {
    if args.has("--all") && args.get("--person").is_some() {
        return usage("--all と --person は、どちらか 1 つを指定してください");
    }
    let p = Project::open(&args)?;
    let days = read(&p, &args).await?;
    let text: Vec<String> = days.iter().map(|d| d.markdown().trim_end().to_string()).collect();
    let json = if args.has("--all") { Value::Array(days.iter().map(Day::json).collect()) } else { days.first().map(Day::json).unwrap_or_default() };
    Ok(Reply::json(json).text(text.join("\n\n")))
}

async fn write(args: Args) -> Result<Reply, Fail> {
    let text = body_of(&args)?;
    let plan = args.all("--plan");
    if text.is_none() && plan.is_empty() {
        return usage("--body・--body-file・--plan のどれかを指定してください");
    }
    let date = date_of(&args)?;
    let numbers = if plan == ["none"] { Vec::new() } else { plan.iter().flat_map(|v| v.split(',')).map(|v| number_of(v.trim())).collect::<Result<Vec<i64>, Fail>>()? };
    let p = Project::open(&args)?;
    let me = p.login().await.map_err(explain)?;
    let (h, s, o, r) = p.parts();
    let written = crate::get_journal_notes(h.clone(), s.clone(), o.clone(), r.clone(), date.clone()).await.map_err(explain)?;
    let now = written.iter().find(|n| n.person.eq_ignore_ascii_case(&me)).map(|n| n.body.as_str()).unwrap_or("");
    let (old_note, old_plan) = notes::split(now);
    let note = match text {
        None => old_note,
        Some(t) if args.has("--append") && !old_note.is_empty() => format!("{}\n\n{}", old_note, t.trim()),
        Some(t) => t,
    };
    let items = if plan.is_empty() {
        old_plan
    } else {
        let mut items = Vec::new();
        for n in numbers {
            items.push(Item::new(n, p.issue(n).await.map_err(explain)?["title"].as_str().unwrap_or("")));
        }
        items
    };
    let saved = crate::save_journal_notes(h, s, o, r, date.clone(), notes::build(&note, &items)).await.map_err(explain)?;
    let (note, plan) = notes::split(&saved.content);
    let json = json!({ "repo": p.full(), "date": date, "person": me, "note": note, "plan": plan.iter().map(Item::json).collect::<Vec<_>>() });
    Ok(Reply::json(json).text(saved.content).note(format!("{} の {} の日誌を保存しました", me, date)))
}

/// 自分の日報の文
async fn my_report(p: &Project, args: &Args) -> Result<String, Fail> {
    Ok(read(p, args).await?.first().map(Day::report).unwrap_or_default())
}

async fn report(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let text = my_report(&p, &args).await?;
    Ok(Reply::json(json!({ "report": text })).text(text))
}

async fn send(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let text = my_report(&p, &args).await?;
    p.refresh_discord().await;
    let done = crate::send_daily_report(p.owner.clone(), p.repo.clone(), text.clone()).await?;
    Ok(Reply::json(json!({ "sent": true, "report": text })).text(text).note(done))
}

async fn export(args: Args) -> Result<Reply, Fail> {
    let file = std::path::PathBuf::from(args.need("--file"));
    if file.exists() {
        return Err(format!("{} は、もうあります。ほかの名前を指定してください", file.display()).into());
    }
    let p = Project::open(&args)?;
    let text = read(&p, &args).await?.first().map(Day::markdown).unwrap_or_default();
    std::fs::write(&file, &text).map_err(|e| format!("{} に書き出せませんでした: {}", file.display(), e))?;
    Ok(Reply::json(json!({ "file": file.display().to_string() })).text(file.display().to_string()).note("日誌を書き出しました"))
}
