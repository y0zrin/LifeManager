use crate::host::Host;
use chrono::{Datelike, Local, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::time;

use crate::data::{self, Backend};
use crate::github::client::GitHubClient;
use crate::notify::{card::NoticeCard, discord, once, timed};
use crate::offline::{self, store::Notice};
use crate::tokens;

/// 外部から設定リフレッシュを要求するためのハンドル
static REFRESH_NOTIFY: std::sync::OnceLock<Arc<Notify>> = std::sync::OnceLock::new();

/// スケジューラに即時リフレッシュを要求する
pub fn request_refresh() {
    if let Some(notify) = REFRESH_NOTIFY.get() {
        notify.notify_one();
    }
}

// --- データ構造 ---

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RoutineConfig {
    pub routines: Vec<Routine>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct NotificationConfig {
    #[serde(default)]
    pub notifications: Vec<NotificationSchedule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_notifications: Option<EventNotificationConfig>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct EventNotificationConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub os_for_own_actions: bool,
    #[serde(default)]
    pub events: HashMap<String, EventEntry>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct EventEntry {
    pub enabled: bool,
    pub channels: Vec<String>,
}

/// Discord に送るか・全員を呼ぶか（画面の lib/noticeLevels.ts の levelOf と同じ読み方。設定がなければ送る）
fn discord_level(config: Option<&EventNotificationConfig>, event: &str) -> (bool, bool) {
    let Some(config) = config else { return (true, false) };
    if !config.enabled {
        return (false, false);
    }
    let Some(entry) = config.events.get(event) else { return (true, false) };
    let on = |name: &str| entry.enabled && entry.channels.iter().any(|c| c == name);
    return (on("discord"), on("discord") && on("everyone"));
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct NotificationSchedule {
    pub name: String,
    pub schedule: Schedule,
    #[serde(rename = "type")]
    pub notify_type: String, // "today_tasks" | "overdue" | "summary" | "custom"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// 送る先。空ならオフ（前のバージョンのアプリでも、どこにも送らない。#590）
    pub channels: Vec<String>,
    /// オフにしている間の、元の送り先
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paused: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Routine {
    pub name: String,
    pub schedule: Schedule,
    pub issue: IssueTemplate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_close: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Schedule {
    pub frequency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<serde_json::Value>,
    pub time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct IssueTemplate {
    pub title: String,
    pub labels: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ReminderConfig {
    pub reminders: Vec<Reminder>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Reminder {
    /// まだ GitHub に作っていない Issue なら仮の番号（負の数）。GitHub のファイルには書かない
    pub issue_number: i64,
    pub title: String,
    pub datetime: String, // "YYYY-MM-DDTHH:mm"
    pub channels: Vec<String>,
}

// --- スケジュール評価 ---

fn weekday_str(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "mon",
        Weekday::Tue => "tue",
        Weekday::Wed => "wed",
        Weekday::Thu => "thu",
        Weekday::Fri => "fri",
        Weekday::Sat => "sat",
        Weekday::Sun => "sun",
    }
}

fn should_run(schedule: &Schedule, at: &chrono::DateTime<Local>) -> bool {
    let (hour, minute, weekday, month_day) = (at.hour(), at.minute(), at.weekday(), at.day());
    // 期間チェック
    let today = at.format("%Y-%m-%d").to_string();
    if let Some(start) = &schedule.start_date {
        if today < *start {
            return false;
        }
    }
    if let Some(end) = &schedule.end_date {
        if today > *end {
            return false;
        }
    }

    // 時刻チェック
    let time_parts: Vec<&str> = schedule.time.split(':').collect();
    let target_hour: u32 = time_parts
        .first()
        .and_then(|s| s.parse().ok())
        .unwrap_or(99);
    let target_min: u32 = time_parts
        .get(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(99);

    if hour != target_hour || minute != target_min {
        return false;
    }

    match schedule.frequency.as_str() {
        "daily" => {
            if let Some(days) = &schedule.days {
                if days.is_empty() {
                    return true;
                }
                let wd = weekday_str(weekday);
                return days.iter().any(|d| d == wd);
            }
            return true;
        }
        "weekly" => {
            if let Some(day_val) = &schedule.day {
                let current = weekday_str(weekday);
                if let Some(target) = day_val.as_str() {
                    return current == target;
                }
            }
            return false;
        }
        "monthly" => {
            if let Some(day_val) = &schedule.day {
                if let Some(target) = day_val.as_u64() {
                    return month_day == target as u32;
                }
            }
            return false;
        }
        _ => return false,
    }
}

/// 前に見た分の次から、今の分まで。長く止まっていた（スリープなど）後は、5 分前までにする
fn minutes_since(last: Option<chrono::DateTime<Local>>, now: chrono::DateTime<Local>) -> Vec<chrono::DateTime<Local>> {
    let minute = |t: &chrono::DateTime<Local>| t.timestamp().div_euclid(60);
    let back = last.map_or(0, |last| (minute(&now) - minute(&last) - 1).clamp(0, 5));
    return (0..=back).rev().map(|n| now - chrono::Duration::minutes(n)).collect();
}

// --- テンプレート展開 ---

fn expand_template(template: &str, now: &chrono::DateTime<Local>) -> String {
    let date_str = now.format("%Y-%m-%d").to_string();
    let week_str = format!("{}年第{}週", now.year(), now.iso_week().week());
    let month_str = now.format("%Y-%m").to_string();

    return template
        .replace("{{date}}", &date_str)
        .replace("{{week}}", &week_str)
        .replace("{{month}}", &month_str);
}

// --- OS通知送信ヘルパー ---

fn send_os_notification(app: &Host, title: &str, body: &str) {
    if let Err(e) = app.notify_os(title, body) {
        eprintln!("OS通知送信エラー: {}", e);
    }
}

// --- 決まった時刻の通知（#590） ---

/// 通知の中身。該当するタスクがない・タスクを読めない時は None
async fn notice_content(app: &Host, b: &Backend, owner: &str, repo: &str, notif: &NotificationSchedule, at: &chrono::DateTime<Local>) -> Option<timed::Content> {
    let issues: Vec<serde_json::Value> = if notif.notify_type == "custom" {
        vec![]
    } else {
        serde_json::from_str(&data::list_issues(app, b, owner, repo, "open", false).await.ok()?).ok()?
    };
    return timed::content(&notif.notify_type, notif.message.as_deref(), &issues, &at.format("%Y-%m-%d").to_string());
}

fn timed_card(name: &str, text: String) -> NoticeCard {
    return NoticeCard { event: "timed".into(), icon: "⏰".into(), title: name.to_string(), text, ..NoticeCard::default() };
}

/// Discord に、チームで 1 回だけ送る。ほかの PC と調整する間もスケジューラが止まらないように、別に進める
#[allow(clippy::too_many_arguments)]
fn send_once(app: &Host, b: &Backend, owner: &str, repo: &str, slot: String, what: String, card: NoticeCard, number: i64) {
    let Some(url) = discord::load_webhook_url_for_project(owner, repo) else { return };
    let link = offline::issue_link(owner, repo, number);
    let Backend::GitHub(client) = b else {
        // ローカルのプロジェクトは、この PC にしかない
        discord::send_card(app, owner, repo, &card, number, link);
        return;
    };
    let (app, client, owner, repo) = (app.clone(), client.clone(), owner.to_string(), repo.to_string());
    let own = crate::notify::share::shared_copy(&owner, &repo).is_none();
    tauri::async_runtime::spawn(async move {
        if once::claim(&client, &owner, &repo, &url, own, &slot, &what).await {
            discord::send_card(&app, &owner, &repo, &card, number, link);
        }
    });
}

/// 決まった時刻の通知を、今すぐ送る（設定の画面の「今すぐ送ってみる」・コマンドの notice send）。オフにしている物も送れる。
/// 該当するタスクがなくて送らなかったら false
pub async fn send_now(app: &Host, b: &Backend, owner: &str, repo: &str, notif: &NotificationSchedule) -> Result<bool, String> {
    let to = if notif.channels.is_empty() { &notif.paused } else { &notif.channels };
    let has = |name: &str| to.iter().any(|c| c == name);
    let url = discord::load_webhook_url_for_project(owner, repo);
    if has("discord") && url.is_none() {
        return Err(discord::NOT_CONNECTED.to_string());
    }
    let Some(content) = notice_content(app, b, owner, repo, notif, &Local::now()).await else {
        return Ok(false);
    };
    let name = format!("{}（テスト）", notif.name);
    if let Some(url) = url.filter(|_| has("discord")) {
        discord::send_card_now(&url, &timed_card(&name, content.linked(owner, repo)), repo).await?;
        discord::forget_error(owner, repo);
    }
    if has("os") {
        send_os_notification(app, &name, &content.plain());
    }
    return Ok(true);
}

// --- 外部公開用ヘルパー ---

pub fn send_os_notification_public(app: &Host, title: &str, body: &str) {
    send_os_notification(app, title, body);
}

// --- バックグラウンドスケジューラ ---

pub async fn start_scheduler(app: Host) {
    // リフレッシュ通知チャネルを登録
    let notify = Arc::new(Notify::new());
    let _ = REFRESH_NOTIFY.set(notify.clone());

    // プロジェクトが決まるまで待つ。GitHub のプロジェクトは、トークンも（ローカルのプロジェクトはトークンなしで回す。4-5 #160）
    while !ready_to_run() {
        time::sleep(Duration::from_secs(3)).await;
    }

    run_scheduler_loop(app, notify).await;
}

/// スケジューラを回し始めてよいか（プロジェクトが決まっていて、GitHub のプロジェクトならトークンもある）
fn ready_to_run() -> bool {
    return match tokens::active_project() {
        Some((owner, _)) if crate::local::is_local(&owner) => true,
        Some(_) => tokens::active_token().is_some(),
        None => false,
    };
}

/// 共有している Discord のつなぎ先を読み直す間隔
const SHARE_CHECK: Duration = Duration::from_secs(600);

async fn run_scheduler_loop(app: Host, refresh: Arc<Notify>) {
    // 使っているトークンと、そのクライアント（プロジェクトの切り替え・トークンの入れ替え・ログアウトに、毎回合わせる）
    let mut current: Option<(String, GitHubClient)> = None;
    let mut last_project: Option<(String, String)> = None;
    let mut interval = time::interval(Duration::from_secs(60));
    let mut cached_config: Option<RoutineConfig> = None;
    let mut cached_notif_config: Option<NotificationConfig> = None;
    let mut cached_reminder_config: Option<ReminderConfig> = None;
    let mut last_config_fetch = Instant::now() - Duration::from_secs(600);
    let mut last_share_check: Option<((String, String), Instant)> = None;
    let mut last_check_minute: Option<(u32, u32)> = None;
    let mut force_refresh = false;
    // 前に予定を見た時刻と、もう出した予定
    let mut last_checked: Option<chrono::DateTime<Local>> = None;
    let mut fired: HashSet<String> = HashSet::new();

    loop {
        // 60秒タイマー or 外部からの即時リフレッシュ要求を待つ
        tokio::select! {
            _ = interval.tick() => {}
            _ = refresh.notified() => {
                force_refresh = true;
            }
        }
        let now = Local::now();

        // 同じ分は再チェックしない（ただし強制リフレッシュ時は通過）
        let current_minute = (now.hour(), now.minute());
        if !force_refresh && last_check_minute == Some(current_minute) {
            continue;
        }
        last_check_minute = Some(current_minute);

        // アクティブプロジェクトと、そのプロジェクトで使うトークン（専用 → いつもの）。なければこの分は何もしない
        let Some((owner, repo)) = tokens::active_project() else { continue };
        // 置き場を選ぶ。ローカルのプロジェクトは、トークンなしで作品のフォルダのデータを読み書きする（4-5 #160）
        let backend = if crate::local::is_local(&owner) {
            match data::local_backend(&app, &repo) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("ローカルのプロジェクトを開けません: {}", e);
                    continue;
                }
            }
        } else {
            // ログインの鍵は 8 時間で切れるので、期限が近ければここで新しくする
            let Some(token) = tokens::fresh_token_for(&owner, &repo).await else { continue };
            if current.as_ref().map(|(t, _)| t.as_str()) != Some(token.as_str()) {
                current = Some((token.clone(), GitHubClient::new(token)));
            }
            Backend::GitHub(current.as_ref().expect("直前に入れた").1.clone())
        };
        let b = &backend;
        // プロジェクトが変わったら、前のプロジェクトの設定を使わないよう読み直す
        if last_project.as_ref() != Some(&(owner.clone(), repo.clone())) {
            last_project = Some((owner.clone(), repo.clone()));
            force_refresh = true;
            // 読めなかった時に、前のプロジェクトの予定を、このプロジェクトの物として出さない
            (cached_config, cached_notif_config, cached_reminder_config) = (None, None, None);
            last_checked = None;
        }

        // 設定リフレッシュ（毎分 or 強制リフレッシュ時）。
        // つながらないときは最後に読んだ内容を使う（リマインダーや通知スケジュールの OS 通知は、オフラインでも出せる）
        // 読み直す前のリマインダー。同じ分に、ほかの PC が先に出して設定から外していても、この PC の OS の通知は出す
        let mut reminders_before: Vec<Reminder> = Vec::new();
        if force_refresh || last_config_fetch.elapsed() > Duration::from_secs(60) {
            force_refresh = false;
            if let Some(routines) = read_config_as::<Vec<Routine>>(&app, b, &owner, &repo, "routines").await {
                cached_config = Some(RoutineConfig { routines });
            }
            if let Some(reminders) = read_config_as::<Vec<Reminder>>(&app, b, &owner, &repo, "reminders").await {
                let before = cached_reminder_config.replace(ReminderConfig { reminders });
                reminders_before = before.map(|c| c.reminders).unwrap_or_default();
            }
            if let Some(notifications) =
                read_config_as::<Vec<NotificationSchedule>>(&app, b, &owner, &repo, "notifications").await
            {
                let event_notifications =
                    read_config_as::<Option<EventNotificationConfig>>(&app, b, &owner, &repo, "event_notifications")
                        .await
                        .flatten();
                cached_notif_config = Some(NotificationConfig { notifications, event_notifications });
            }
            last_config_fetch = Instant::now();
        }

        // チームで共有している Discord のつなぎ先（リポジトリを公開に変えていないかも、ここで見る）
        if let Backend::GitHub(client) = b {
            if last_share_check.as_ref().map_or(true, |(project, at)| Some(project) != last_project.as_ref() || at.elapsed() > SHARE_CHECK) {
                crate::notify::share::refresh(client, &owner, &repo).await;
                last_share_check = last_project.clone().map(|project| (project, Instant::now()));
            }
        }

        // 決まった時刻の通知。前に見た分から今の分までの予定を出す（通信に時間がかかって、1 分を飛ばすことがある）
        let minutes = minutes_since(last_checked.take(), now);
        last_checked = Some(now);
        for notif in cached_notif_config.iter().flat_map(|c| &c.notifications).filter(|n| !n.channels.is_empty()) {
            for at in minutes.iter().filter(|at| should_run(&notif.schedule, at)) {
                let slot = at.format("%Y%m%d-%H%M").to_string();
                let what = format!("notice:{}", notif.name);
                // 設定を保存すると、同じ分にもう一度ここを通る
                if !fired.insert(format!("{}/{} {} {}", owner, repo, slot, what)) {
                    continue;
                }
                let Some(content) = notice_content(&app, b, &owner, &repo, notif, at).await else { continue };
                if notif.channels.iter().any(|c| c == "os") {
                    send_os_notification(&app, &notif.name, &content.plain());
                }
                if notif.channels.iter().any(|c| c == "discord") {
                    let card = timed_card(&notif.name, content.linked(&owner, &repo));
                    send_once(&app, b, &owner, &repo, slot, what, card, 0);
                }
            }
        }

        // リマインダー（時刻が来たら通知し、出した物を設定から外す）
        let now_str = now.format("%Y-%m-%dT%H:%M").to_string();
        let reminders = cached_reminder_config.as_ref().map_or(&[][..], |c| &c.reminders);
        for reminder in reminders.iter().chain(&reminders_before).filter(|r| r.datetime <= now_str) {
            let what = format!("reminder:{}", reminder.issue_number);
            let slot: String = reminder.datetime.chars().filter(|c| *c != ':' && *c != '-').map(|c| if c == 'T' { '-' } else { c }).collect();
            if !fired.insert(format!("{}/{} {} {}", owner, repo, slot, what)) {
                continue;
            }
            if reminder.channels.iter().any(|c| c == "os") {
                send_os_notification(&app, "リマインダー", &format!("{} {}", offline::issue_ref(reminder.issue_number), reminder.title));
            }
            if reminder.channels.iter().any(|c| c == "discord") {
                let card = NoticeCard { event: "reminder".into(), icon: "🔔".into(), title: reminder.title.clone(), text: "リマインダー".into(), ..NoticeCard::default() };
                send_once(&app, b, &owner, &repo, slot, what, card, reminder.issue_number);
            }
        }
        if let Some(reminder_config) = cached_reminder_config.as_mut().filter(|c| c.reminders.iter().any(|r| r.datetime <= now_str)) {
            // 出した物を除いて保存（読んだあとに足されたものは残す）
            let base = serde_json::to_string(&reminder_config.reminders).ok();
            reminder_config.reminders.retain(|r| r.datetime > now_str);

            // つながらないときは送信待ちに並べる（そのあいだも、発火したものはもう出さない）
            if let Ok(json) = serde_json::to_string(&reminder_config.reminders) {
                if let Err(e) = data::save_config(&app, b, &owner, &repo, "reminders", json, base).await {
                    eprintln!("発火済みリマインダーを削除できませんでした: {}", e);
                }
            }
        }

        // ルーチン評価
        let config = match &cached_config {
            Some(c) => c,
            None => continue,
        };

        for routine in &config.routines {
            // スケジュール一致チェック
            if should_run(&routine.schedule, &now) {
                let title = expand_template(&routine.issue.title, &now);

                // 重複チェック（同タイトルのIssueが既にあればスキップ。つながらないときは手元の写しと送信待ちで確かめる）
                if let Ok(existing) = data::list_issues(&app, b, &owner, &repo, "open", false).await {
                    if let Ok(issues) =
                        serde_json::from_str::<Vec<serde_json::Value>>(&existing)
                    {
                        if issues
                            .iter()
                            .any(|i| i["title"].as_str() == Some(&title))
                        {
                            continue;
                        }
                    }
                }

                let body = routine
                    .issue
                    .body
                    .as_ref()
                    .map(|b| expand_template(b, &now))
                    .unwrap_or_default();

                // Discord はイベント設定に従う
                let (send_discord, everyone) = discord_level(cached_notif_config.as_ref().and_then(|c| c.event_notifications.as_ref()), "routine_created");
                let message = format!("📋 ルーチンIssue作成: {}", title);
                // Discord への通知は、GitHub に作れたあとに出す（つながらないときは、つながって作れたとき）
                let notice = send_discord.then(|| Notice {
                    message: message.clone(),
                    channels: vec!["discord".to_string()],
                    card: Some(NoticeCard { event: "routine_created".into(), icon: "📋".into(), title: title.clone(), text: "ルーチンで作成しました".into(), everyone, ..NoticeCard::default() }),
                });

                // つながらないときは送信待ちに並べる（仮の番号で一覧に出る）
                match data::create_issue(&app, b, &owner, &repo, title, body, routine.issue.labels.clone(), None, None, notice).await {
                    Ok(_) => {
                        // ルーチンIssue作成 → 常にOS通知
                        send_os_notification(&app, "ルーチン", &message);
                    }
                    Err(e) => {
                        eprintln!("ルーチンIssue作成エラー: {}", e);
                    }
                }
            }

            // 自動クローズチェック
            if let Some(close_time) = &routine.auto_close {
                let time_parts: Vec<&str> = close_time.split(':').collect();
                let close_hour: u32 = time_parts
                    .first()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(99);
                let close_min: u32 = time_parts
                    .get(1)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(99);

                if now.hour() == close_hour && now.minute() == close_min {
                    let today_str = now.format("%Y-%m-%d").to_string();

                    if let Ok(existing) = data::list_issues(&app, b, &owner, &repo, "open", false).await {
                        if let Ok(issues) =
                            serde_json::from_str::<Vec<serde_json::Value>>(&existing)
                        {
                            for issue in &issues {
                                let issue_title = issue["title"].as_str().unwrap_or("");
                                let has_routine_label = issue["labels"]
                                    .as_array()
                                    .map(|ls| {
                                        ls.iter()
                                            .any(|l| l["name"].as_str() == Some("種別:ルーチン"))
                                    })
                                    .unwrap_or(false);

                                if has_routine_label && issue_title.contains(&today_str) {
                                    if let Some(num) = issue["number"].as_i64() {
                                        let changes = offline::store::Changes {
                                            state: Some("closed".to_string()),
                                            ..Default::default()
                                        };
                                        let _ = data::update_issue(&app, b, &owner, &repo, num, changes, None).await;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

    }
}

/// 設定を読む（offline::read_config）。読めなかったり形が違ったりしたら None（前に読んだものを使い続ける）
async fn read_config_as<T: serde::de::DeserializeOwned>(
    app: &Host,
    b: &Backend,
    owner: &str,
    repo: &str,
    key: &str,
) -> Option<T> {
    match data::read_config(app, b, owner, repo, key).await {
        Ok(json) => match serde_json::from_str(&json) {
            Ok(value) => Some(value),
            Err(e) => {
                eprintln!("{} の設定を読めませんでした: {}", key, e);
                None
            }
        },
        Err(e) => {
            eprintln!("{} の設定を読めませんでした: {}", key, e);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 前に見た分の続きから。通信が遅くて 1 分を飛ばしても、その分の予定を出す
    #[test]
    fn a_skipped_minute_is_still_checked() {
        let at = |text: &str| chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap().and_local_timezone(Local).unwrap();
        let of = |last: Option<&str>, now: &str| minutes_since(last.map(at), at(now)).iter().map(|t| t.format("%H:%M").to_string()).collect::<Vec<_>>().join(" ");
        assert_eq!(of(None, "2026-12-25 09:00:10"), "09:00");
        assert_eq!(of(Some("2026-12-25 08:59:59"), "2026-12-25 09:00:10"), "09:00");
        assert_eq!(of(Some("2026-12-25 08:58:40"), "2026-12-25 09:01:05"), "08:59 09:00 09:01");
        assert_eq!(of(Some("2026-12-25 09:00:01"), "2026-12-25 09:00:59"), "09:00");
        assert_eq!(of(Some("2026-12-25 01:00:00"), "2026-12-25 09:00:00"), "08:55 08:56 08:57 08:58 08:59 09:00");
        // 時計が戻った時
        assert_eq!(of(Some("2026-12-25 09:10:00"), "2026-12-25 09:00:00"), "09:00");

        let read = |json: serde_json::Value| serde_json::from_value::<Schedule>(json).unwrap();
        let weekdays = read(serde_json::json!({ "frequency": "daily", "time": "09:00", "days": ["mon", "fri"] }));
        assert!(should_run(&weekdays, &at("2026-12-25 09:00:30")) && !should_run(&weekdays, &at("2026-12-26 09:00:30")) && !should_run(&weekdays, &at("2026-12-25 09:01:00")));
        // 時刻を読めない設定は、0 時に出さない
        assert!(!should_run(&read(serde_json::json!({ "frequency": "daily", "time": "" })), &at("2026-12-25 00:00:00")));
    }

    // オフ（送り先が空）は、前のバージョンが保存し直しても、オフのまま
    #[test]
    fn a_paused_notice_keeps_where_it_was_sent() {
        let yaml = "name: 朝\nschedule: { frequency: daily, time: '09:00' }\ntype: today_tasks\nchannels: []\npaused: [discord]\n";
        let notif: NotificationSchedule = serde_yaml::from_str(yaml).unwrap();
        assert_eq!((notif.channels.len(), notif.paused.as_slice()), (0, &["discord".to_string()][..]));
        assert!(serde_yaml::to_string(&notif).unwrap().contains("paused:"));
        let on = NotificationSchedule { channels: vec!["os".into()], paused: vec![], ..notif };
        assert!(!serde_yaml::to_string(&on).unwrap().contains("paused"));
    }

    #[test]
    fn the_event_level_is_read_like_the_screen() {
        assert_eq!(discord_level(None, "routine_created"), (true, false));
        let read = |json: serde_json::Value| discord_level(Some(&serde_json::from_value(json).unwrap()), "routine_created");
        let entry = |enabled: bool, channels: &[&str]| serde_json::json!({ "events": { "routine_created": { "enabled": enabled, "channels": channels } } });
        assert_eq!(read(serde_json::json!({})), (true, false));
        assert_eq!(read(serde_json::json!({ "enabled": false })), (false, false));
        assert_eq!(read(entry(true, &["os", "discord"])), (true, false));
        assert_eq!(read(entry(true, &["discord", "everyone"])), (true, true));
        assert_eq!(read(entry(false, &["discord", "everyone"])), (false, false));
        assert_eq!(read(entry(true, &["os"])), (false, false));
    }
}
