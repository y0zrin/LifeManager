//! リポジトリの設定（config/*.yaml）: ルーチン・リマインダー・通知・ボード・保存した見方・見積もりの単位
use crate::cli::project::{parse, text_of, Project};
use crate::cli::spec::{many, one, required, usage, Args, Danger, Fail, Opt, Reply, Spec, REPO};
use crate::cli::{change, payload};
use crate::data;
use serde_json::{json, Map, Value};

const EVERY: Opt = required("--every", "daily|weekly|monthly", "毎日・毎週・毎月");
const DAYS: Opt = many("--days", "曜日", "毎日のときに、実行する曜日（mon,tue,wed,thu,fri,sat,sun。省略すると全部）");
const DAY: Opt = one("--day", "曜日か日", "毎週なら曜日（mon など）、毎月なら日（1〜31）");
const TIME: Opt = one("--time", "HH:MM", "時刻（省略すると 09:00）");
const CHANNEL: Opt = many("--channel", "os|discord", "通知する先（省略すると os）");

pub const TABLE: &[Spec] = &[
    Spec {
        name: "routine list",
        words: &[],
        about: "ルーチン（決まった日時にタスクを作る設定）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["get_routines"],
        run: |a| Box::pin(show(a, "routines")),
    },
    Spec {
        name: "routine add",
        words: &["名前"],
        about: "ルーチンを追加する（同じ名前があれば書き直す）。その時刻に Life Manager が開いている PC（トレイにあるときも）が、タスクを作る",
        opts: &[
            REPO,
            required("--title", "題", "作るタスクの題"),
            one("--body", "本文", "作るタスクの本文"),
            many("--label", "ラベル", "作るタスクのラベル（種別:ルーチン は自動で付く）"),
            EVERY,
            DAYS,
            DAY,
            TIME,
            one("--from", "YYYY-MM-DD", "この日から"),
            one("--until", "YYYY-MM-DD", "この日まで"),
            one("--auto-close", "HH:MM", "その日に作ったタスクを、この時刻に閉じる"),
        ],
        danger: Danger::Write,
        covers: &["save_routines"],
        run: |a| Box::pin(routine_add(a)),
    },
    Spec {
        name: "routine remove",
        words: &["名前"],
        about: "ルーチンを外す（もう作ったタスクは残る）",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(remove(a, "routines")),
    },
    Spec {
        name: "reminder list",
        words: &[],
        about: "リマインダーを表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["get_reminders"],
        run: |a| Box::pin(show(a, "reminders")),
    },
    Spec {
        name: "reminder add",
        words: &["番号"],
        about: "タスクのリマインダーを追加する",
        opts: &[REPO, required("--at", "YYYY-MM-DDTHH:MM", "通知する日時"), CHANNEL],
        danger: Danger::Write,
        covers: &["save_reminders"],
        run: |a| Box::pin(reminder_add(a)),
    },
    Spec {
        name: "reminder remove",
        words: &["番号"],
        about: "タスクのリマインダーを外す",
        opts: &[REPO, one("--at", "YYYY-MM-DDTHH:MM", "この日時の分だけ外す（省略すると、そのタスクの全部）")],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(reminder_remove(a)),
    },
    Spec {
        name: "notice list",
        words: &[],
        about: "決まった時刻に出す通知を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["get_notification_schedules"],
        run: |a| Box::pin(show(a, "notifications")),
    },
    Spec {
        name: "notice add",
        words: &["名前"],
        about: "決まった時刻に出す通知を追加する（同じ名前があれば書き直す）",
        opts: &[
            REPO,
            required("--type", "today_tasks|overdue|summary|custom", "今日のタスク・期限切れ・まとめ・決めた文"),
            one("--message", "文", "--type custom のときの文"),
            EVERY,
            DAYS,
            DAY,
            TIME,
            CHANNEL,
        ],
        danger: Danger::Write,
        covers: &["save_notification_schedules"],
        run: |a| Box::pin(notice_add(a)),
    },
    Spec {
        name: "notice remove",
        words: &["名前"],
        about: "決まった時刻に出す通知を外す",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(remove(a, "notifications")),
    },
    Spec {
        name: "notice on",
        words: &["名前"],
        about: "決まった時刻に出す通知をオンにする（オフにする前と同じ所に送る）",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(notice_switch(a, true)),
    },
    Spec {
        name: "notice off",
        words: &["名前"],
        about: "決まった時刻に出す通知をオフにする（設定は残る）",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(notice_switch(a, false)),
    },
    Spec {
        name: "notice send",
        words: &["名前"],
        about: "決まった時刻に出す通知を、今すぐチームの Discord に送る（題に「テスト」と付く。該当するタスクがなければ送らない）",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["send_notice_now"],
        run: |a| Box::pin(notice_send(a)),
    },
    Spec {
        name: "notice test",
        words: &[],
        about: "チームの Discord に、テストの通知を送る",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["test_discord_webhook"],
        run: |a| Box::pin(notice_test(a)),
    },
    Spec {
        name: "config show",
        words: &["名前"],
        about: "設定を JSON で表示する（名前は routines・reminders・notifications・event_notifications・board・views・estimate・nicknames）",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["get_event_notification_config", "get_board_config", "get_saved_views", "get_estimate_config"],
        run: |a| Box::pin(config_show(a)),
    },
    Spec {
        name: "config save",
        words: &["名前"],
        about: "設定を JSON で書き直す（config show の形。全部が入れ替わるので、先に config show で今の内容を読む。nicknames は team nickname で登録する）",
        opts: &[REPO, one("--json-text", "JSON", "設定の中身"), one("--file", "ファイル", "設定の中身を JSON のファイルから読む（- なら標準入力）")],
        danger: Danger::Write,
        covers: &["save_event_notification_config", "save_board_config", "save_saved_views", "save_estimate_config"],
        run: |a| Box::pin(config_save(a)),
    },
];

/// 設定の名前と、ないときの内容
const KEYS: [&str; 9] = ["routines", "reminders", "notifications", "event_notifications", "board", "views", "estimate", "nicknames", "discord_ids"];

fn explain(e: String) -> String {
    payload::describe_error(&e)
}

/// 設定を読む。画面用の読み方は、読めなかったときも空を返すので使わない（空だと思って書くと、今の設定が消える）
async fn load(p: &Project, key: &str) -> Result<Value, Fail> {
    let b = p.backend().await.map_err(explain)?;
    Ok(parse(&data::read_config_strict(&b, &p.owner, &p.repo, key).await.map_err(explain)?)?)
}

/// base は、変える前に読んだ一覧（同じころに、ほかのコマンドやアプリが変えた分も残す）。設定の全部を書き直すときは None
async fn save(p: &Project, key: &str, value: &Value, base: Option<&[Value]>) -> Result<Reply, Fail> {
    let b = p.backend().await.map_err(explain)?;
    let message = data::save_config(&p.host, &b, &p.owner, &p.repo, key, value.to_string(), base.map(|b| json!(b).to_string())).await.map_err(explain)?;
    Ok(Reply::json(value.clone()).note(format!("{}: {}", p.full(), message)))
}

async fn show(args: Args, key: &'static str) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    Ok(Reply::json(load(&p, key).await?))
}

fn key_of(args: &Args) -> Result<String, Fail> {
    let key = args.words[0].replace('-', "_");
    if !KEYS.contains(&key.as_str()) {
        return usage(format!("設定の名前は {} のどれかです（{} はありません）", KEYS.join("・"), key));
    }
    Ok(key)
}

/// config save にそのまま渡せる JSON
fn as_file(v: Value) -> Reply {
    let text = serde_json::to_string_pretty(&v).unwrap_or_default();
    Reply::json(v).text(text)
}

async fn config_show(args: Args) -> Result<Reply, Fail> {
    let key = key_of(&args)?;
    let p = Project::open(&args)?;
    let now = load(&p, &key).await?;
    if now.is_null() {
        return Ok(as_file(default_of(&key)).note("まだ設定がないので、アプリの初めの値を表示しています"));
    }
    Ok(as_file(now))
}

/// 設定がないときに、アプリが使う値（画面の board.ts・estimate.ts・shared.ts と同じ）
fn default_of(key: &str) -> Value {
    match key {
        "estimate" => json!({ "unit": "pt" }),
        "board" => {
            let columns = ["📥", "📋", "🔥", "🚧", "👀", "🧪", "✅", "💭"].iter().zip(change::STATUSES).map(|(emoji, name)| {
                let genre = match name {
                    "未整理" | "未着手" | "いつか" => "triage",
                    "チェック待ち" | "動作確認" | "完了承認待ち" => "review",
                    _ => "doing",
                };
                json!({ "key": format!("状態:{}", name), "title": name, "emoji": emoji, "genre": genre })
            });
            json!({ "boards": 3, "columns": columns.collect::<Vec<_>>() })
        }
        "event_notifications" => {
            let events = ["issue_created", "routine_created", "issue_closed", "issue_reopened", "status_changed", "comment_added", "todo_toggled", "issue_promoted", "issue_updated"];
            let one = |e: &str| json!({ "enabled": true, "channels": if e == "routine_created" { json!(["os", "discord"]) } else { json!(["discord"]) } });
            json!({ "enabled": true, "os_for_own_actions": false, "events": events.iter().map(|e| (e.to_string(), one(e))).collect::<Map<_, _>>() })
        }
        "nicknames" | "discord_ids" => json!({}),
        _ => json!([]),
    }
}

async fn config_save(args: Args) -> Result<Reply, Fail> {
    let key = key_of(&args)?;
    if key == "nicknames" {
        return usage("ニックネームは、自分の分だけを team nickname で登録します");
    }
    if key == "discord_ids" {
        return usage("Discord のユーザー ID は、自分の分だけを team discord-id で登録します");
    }
    let Some(text) = text_of(&args, "--json-text", "--file")? else {
        return usage("--file か --json-text で、設定の中身を指定してください");
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| Fail::Usage(format!("JSON として読めませんでした: {}", e)))?;
    check_shape(&key, &value)?;
    let p = Project::open(&args)?;
    save(&p, &key, &value, None).await
}

/// 形を確認する（ルーチン・リマインダー・通知・見方は、保存の処理が型で確認する。ボードと見積もりは、ここで見る）
fn check_shape(key: &str, v: &Value) -> Result<(), Fail> {
    let ok = match key {
        "estimate" => matches!(v["unit"].as_str(), Some("pt" | "hour" | "day" | "person_month")),
        "board" => v["columns"].as_array().is_some_and(|c| {
            !c.is_empty() && c.iter().all(|c| ["key", "title", "emoji"].iter().all(|k| c[*k].is_string()) && matches!(c["genre"].as_str(), None | Some("triage" | "doing" | "review")))
        }),
        _ => true,
    };
    if ok {
        return Ok(());
    }
    usage(match key {
        "estimate" => "見積もりの単位は {\"unit\":\"pt\"} の形で、pt・hour・day・person_month のどれかを指定してください",
        _ => "ボードは {\"boards\":3,\"columns\":[{\"key\":\"状態:進行中\",\"title\":\"進行中\",\"emoji\":\"🔥\",\"genre\":\"doing\"}]} の形で指定してください（genre は triage・doing・review）",
    })
}

/// 名前が同じものを入れ替える（なければ後ろに足す）
fn put(list: &mut Vec<Value>, item: Value) {
    match list.iter_mut().find(|x| x["name"] == item["name"]) {
        Some(x) => *x = item,
        None => list.push(item),
    }
}

fn items(v: Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

async fn remove(args: Args, key: &'static str) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let was = items(load(&p, key).await?);
    let mut all = was.clone();
    let before = all.len();
    all.retain(|x| x["name"].as_str() != Some(&args.words[0]));
    if all.len() == before {
        let names: Vec<&str> = all.iter().filter_map(|x| x["name"].as_str()).collect();
        return Err(format!("「{}」がありません（あるもの: {}）", args.words[0], if names.is_empty() { "なし".into() } else { names.join("・") }).into());
    }
    save(&p, key, &Value::Array(all), Some(&was)).await
}

fn time(name: &str, value: &str) -> Result<String, Fail> {
    match chrono::NaiveTime::parse_from_str(value, "%H:%M") {
        Ok(t) => Ok(t.format("%H:%M").to_string()),
        Err(_) => usage(format!("{} は 09:00 のような形で指定してください（{} は使えません）", name, value)),
    }
}

const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

fn weekday(value: &str) -> Result<String, Fail> {
    if WEEK.contains(&value) {
        return Ok(value.to_string());
    }
    usage(format!("曜日は {} のどれかです（{} は使えません）", WEEK.join("・"), value))
}

/// いつ実行するか（画面で作るときと同じ形）
fn schedule(args: &Args) -> Result<Value, Fail> {
    let mut out = Map::new();
    let every = args.need("--every");
    let days = args.all("--days").iter().flat_map(|d| d.split(',')).map(|d| weekday(d.trim())).collect::<Result<Vec<_>, Fail>>()?;
    let day = args.get("--day");
    match (every.as_str(), day) {
        ("daily", None) if !days.is_empty() => {
            out.insert("days".into(), json!(days));
        }
        ("daily", None) => {}
        ("weekly", Some(d)) if days.is_empty() => {
            out.insert("day".into(), json!(weekday(&d)?));
        }
        ("monthly", Some(d)) if days.is_empty() => match d.parse::<u32>() {
            Ok(n) if (1..=31).contains(&n) => {
                out.insert("day".into(), json!(n));
            }
            _ => return usage(format!("毎月の --day は 1〜31 で指定してください（{} は使えません）", d)),
        },
        ("daily", _) => return usage("毎日のときの曜日は --days で指定してください（--day は毎週・毎月のとき）"),
        ("weekly" | "monthly", _) => return usage("毎週・毎月のときは --day を指定してください（--days は毎日のとき）"),
        (other, _) => return usage(format!("--every は daily・weekly・monthly のどれかです（{} は使えません）", other)),
    }
    out.insert("frequency".into(), json!(every));
    out.insert("time".into(), json!(time("--time", &args.get("--time").unwrap_or_else(|| "09:00".into()))?));
    for (opt, key) in [("--from", "start_date"), ("--until", "end_date")] {
        if let Some(d) = args.get(opt) {
            out.insert(key.into(), json!(change::date(opt, &d)?));
        }
    }
    Ok(Value::Object(out))
}

fn channels(args: &Args) -> Result<Vec<String>, Fail> {
    let given: Vec<String> = args.all("--channel").iter().flat_map(|c| c.split(',')).map(|c| c.trim().to_string()).collect();
    if let Some(wrong) = given.iter().find(|c| *c != "os" && *c != "discord") {
        return usage(format!("--channel は os か discord です（{} は使えません）", wrong));
    }
    Ok(if given.is_empty() { vec!["os".into()] } else { given })
}

fn routine(args: &Args) -> Result<Value, Fail> {
    let mut labels = args.all("--label");
    if !labels.iter().any(|l| l.starts_with("種別:")) {
        labels.insert(0, "種別:ルーチン".into());
    }
    let mut out = json!({ "name": args.words[0], "schedule": schedule(args)?, "issue": { "title": args.need("--title"), "labels": labels } });
    if let Some(b) = args.get("--body") {
        out["issue"]["body"] = json!(b);
    }
    if let Some(t) = args.get("--auto-close") {
        out["auto_close"] = json!(time("--auto-close", &t)?);
    }
    Ok(out)
}

async fn routine_add(args: Args) -> Result<Reply, Fail> {
    let new = routine(&args)?;
    let p = Project::open(&args)?;
    let was = items(load(&p, "routines").await?);
    let mut all = was.clone();
    put(&mut all, new);
    save(&p, "routines", &Value::Array(all), Some(&was)).await
}

fn notice(args: &Args) -> Result<Value, Fail> {
    let kind = args.need("--type");
    if !["today_tasks", "overdue", "summary", "custom"].contains(&kind.as_str()) {
        return usage(format!("--type は today_tasks・overdue・summary・custom のどれかです（{} は使えません）", kind));
    }
    let message = args.get("--message");
    if (kind == "custom") != message.is_some() {
        return usage("--message は、--type custom のときに指定してください（custom のときは必須です）");
    }
    let mut out = json!({ "name": args.words[0], "schedule": schedule(args)?, "type": kind, "channels": channels(args)? });
    if let Some(m) = message {
        out["message"] = json!(m);
    }
    Ok(out)
}

async fn notice_add(args: Args) -> Result<Reply, Fail> {
    let new = notice(&args)?;
    let p = Project::open(&args)?;
    let was = items(load(&p, "notifications").await?);
    let mut all = was.clone();
    put(&mut all, new);
    save(&p, "notifications", &Value::Array(all), Some(&was)).await
}

/// オンとオフを替える。オフは、送り先を空にして、元の送り先を paused に残す（画面の lib/timedNotices.ts と同じ形）
fn switched(notice: &mut Value, on: bool) -> Result<(), Fail> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let (channels, paused) = (list(&notice["channels"]), list(&notice["paused"]));
    if on == !channels.is_empty() {
        return Ok(());
    }
    if on && paused.is_empty() {
        return Err("送り先が分かりません。notice add で --channel を付けて、書き直してください".into());
    }
    let Some(n) = notice.as_object_mut() else { return Err("通知の設定を読めませんでした".into()) };
    n.insert("channels".into(), json!(paused));
    n.remove("paused");
    if !on {
        n.insert("channels".into(), json!([]));
        n.insert("paused".into(), json!(channels));
    }
    Ok(())
}

/// 名前で 1 つ選ぶ（なければ、ある名前を並べて返す）
fn named<'a>(all: &'a mut [Value], name: &str) -> Result<&'a mut Value, Fail> {
    let names: Vec<String> = all.iter().filter_map(|x| x["name"].as_str().map(|s| s.to_string())).collect();
    let missing = || format!("「{}」がありません（あるもの: {}）", name, if names.is_empty() { "なし".into() } else { names.join("・") }).into();
    all.iter_mut().find(|x| x["name"] == name).ok_or_else(missing)
}

async fn notice_switch(args: Args, on: bool) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let was = items(load(&p, "notifications").await?);
    let mut all = was.clone();
    switched(named(&mut all, &args.words[0])?, on)?;
    save(&p, "notifications", &Value::Array(all), Some(&was)).await
}

async fn notice_send(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    p.refresh_discord().await;
    let mut all = items(load(&p, "notifications").await?);
    let notice = named(&mut all, &args.words[0])?;
    // コマンドからは、Discord にだけ送る（PC の通知は、アプリが出す）
    notice["channels"] = json!(["discord"]);
    let (h, s, o, r) = p.parts();
    let message = crate::send_notice_now(h, s, o, r, notice.to_string()).await.map_err(explain)?;
    Ok(Reply::json(json!({ "sent": message == "通知を送りました" })).text(message))
}

async fn notice_test(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    p.refresh_discord().await;
    if crate::notify::discord::load_webhook_url_for_project(&p.owner, &p.repo).is_none() {
        return Err("このプロジェクトには Discord の Webhook が入っていません。アプリの 設定 → 通知 で入れてください".into());
    };
    crate::test_discord_webhook(p.owner.clone(), p.repo.clone()).await?;
    Ok(Reply::json(json!({ "sent": true })).text("テストの通知を Discord に送りました"))
}

fn date_time(value: &str) -> Result<String, Fail> {
    match chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M") {
        Ok(t) => Ok(t.format("%Y-%m-%dT%H:%M").to_string()),
        Err(_) => usage(format!("--at は 2026-12-24T09:00 のような形で指定してください（{} は使えません）", value)),
    }
}

async fn reminder_add(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let (at, channels) = (date_time(&args.need("--at"))?, channels(&args)?);
    if at.as_str() <= chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string().as_str() {
        return usage(format!("--at は、これからの日時を指定してください（{} は過ぎています）", at));
    }
    let p = Project::open(&args)?;
    let title = p.issue(number).await.map_err(explain)?["title"].clone();
    let was = items(load(&p, "reminders").await?);
    let mut all = was.clone();
    all.retain(|r| !(r["issue_number"] == number && r["datetime"] == at.as_str()));
    all.push(json!({ "issue_number": number, "title": title, "datetime": at, "channels": channels }));
    save(&p, "reminders", &Value::Array(all), Some(&was)).await
}

async fn reminder_remove(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let at = args.get("--at").map(|v| date_time(&v)).transpose()?;
    let p = Project::open(&args)?;
    let was = items(load(&p, "reminders").await?);
    let mut all = was.clone();
    let before = all.len();
    all.retain(|r| !(r["issue_number"] == number && at.as_ref().is_none_or(|a| r["datetime"] == a.as_str())));
    if all.len() == before {
        return Err(format!("#{} のリマインダーはありません", number).into());
    }
    save(&p, "reminders", &Value::Array(all), Some(&was)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::spec::{parse as read, Parsed};

    fn args(line: &str) -> Args {
        let table: Vec<&Spec> = TABLE.iter().collect();
        let argv: Vec<String> = format!("{} --repo o/r", line).split_whitespace().map(String::from).collect();
        match read(&table, &argv) {
            Ok(Parsed::Run(_, a, _)) => a,
            other => panic!("{:?}", other),
        }
    }

    // UT-141（1.1 単体テスト仕様書）: ルーチンと通知を、画面で作るときと同じ形にする。保存の処理が読める（変更 23）
    #[test]
    fn a_notice_is_switched_without_losing_where_it_goes() {
        let first = json!({ "name": "朝", "type": "today_tasks", "channels": ["discord", "os"] });
        let mut n = first.clone();
        switched(&mut n, true).unwrap();
        assert_eq!(n, first);
        switched(&mut n, false).unwrap();
        assert_eq!((&n["channels"], &n["paused"]), (&json!([]), &json!(["discord", "os"])));
        switched(&mut n, false).unwrap();
        assert_eq!(n["paused"], json!(["discord", "os"]));
        switched(&mut n, true).unwrap();
        assert_eq!(n, first);
        // 前のバージョンが保存し直して、元の送り先が消えた物
        assert!(switched(&mut json!({ "name": "朝", "channels": [] }), true).is_err());
        let mut all = vec![first];
        assert!(named(&mut all, "朝").is_ok() && named(&mut all, "夜").is_err());
    }

    #[test]
    fn builds_routines_and_notices_like_the_screen_does() {
        let r = routine(&args("routine add 朝会 --title 朝会 --every daily --days mon,wed --time 9:05 --from 2026-12-01 --auto-close 18:00")).unwrap();
        assert_eq!(
            r,
            json!({ "name": "朝会", "schedule": { "frequency": "daily", "days": ["mon", "wed"], "time": "09:05", "start_date": "2026-12-01" },
                "issue": { "title": "朝会", "labels": ["種別:ルーチン"] }, "auto_close": "18:00" })
        );
        assert_eq!(routine(&args("routine add x --title x --every monthly --day 31")).unwrap()["schedule"], json!({ "frequency": "monthly", "day": 31, "time": "09:00" }));
        assert_eq!(routine(&args("routine add x --title x --every weekly --day fri")).unwrap()["schedule"]["day"], "fri");
        let n = notice(&args("notice add 朝 --type custom --message おはよう --every daily --channel os,discord")).unwrap();
        assert_eq!((&n["type"], &n["message"], &n["channels"]), (&json!("custom"), &json!("おはよう"), &json!(["os", "discord"])));
        // 保存の処理の型で読める
        let write = |key: &str, v: Value| crate::offline::config::write_part(crate::offline::config::kind(key).unwrap(), None, &v.to_string());
        assert!(write("routines", json!([r])).is_ok() && write("notifications", json!([n])).is_ok());
        for wrong in ["--every daily --day mon", "--every weekly", "--every weekly --day 3", "--every monthly --day 32", "--every hourly", "--every daily --days xyz", "--every daily --time 25:00"] {
            assert!(schedule(&args(&format!("routine add x --title x {}", wrong))).is_err(), "{}", wrong);
        }
        assert!(notice(&args("notice add x --type custom --every daily")).is_err() && notice(&args("notice add x --type today_tasks --message m --every daily")).is_err());
    }

    #[test]
    fn checks_the_shape_before_saving() {
        assert!(check_shape("estimate", &json!({ "unit": "hour" })).is_ok() && check_shape("estimate", &json!({ "unit": "week" })).is_err());
        let board = |genre: &str| json!({ "boards": 3, "columns": [{ "key": "状態:相談中", "title": "相談中", "emoji": "💬", "genre": genre }] });
        assert!(check_shape("board", &board("doing")).is_ok() && check_shape("board", &board("x")).is_err() && check_shape("board", &json!({ "columns": [] })).is_err());
        let mut list = vec![json!({ "name": "a", "n": 1 }), json!({ "name": "b" })];
        // 初めの値は、そのまま保存できる形
        assert!(check_shape("board", &default_of("board")).is_ok() && check_shape("estimate", &default_of("estimate")).is_ok());
        assert!(crate::offline::config::write_part(crate::offline::config::kind("event_notifications").unwrap(), None, &default_of("event_notifications").to_string()).is_ok());
        put(&mut list, json!({ "name": "a", "n": 2 }));
        put(&mut list, json!({ "name": "c" }));
        assert_eq!(list, [json!({ "name": "a", "n": 2 }), json!({ "name": "b" }), json!({ "name": "c" })]);
    }
}
