use crate::host::Host;
use chrono::{Datelike, Local, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::time;

use crate::data::{self, Backend};
use crate::github::client::GitHubClient;
use crate::notify::{card::NoticeCard, discord};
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
    pub channels: Vec<String>,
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

fn should_run(routine: &Routine, hour: u32, minute: u32, weekday: Weekday, month_day: u32) -> bool {
    // 期間チェック
    let today = Local::now().format("%Y-%m-%d").to_string();
    if let Some(start) = &routine.schedule.start_date {
        if today < *start {
            return false;
        }
    }
    if let Some(end) = &routine.schedule.end_date {
        if today > *end {
            return false;
        }
    }

    // 時刻チェック
    let time_parts: Vec<&str> = routine.schedule.time.split(':').collect();
    let target_hour: u32 = time_parts
        .first()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let target_min: u32 = time_parts
        .get(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    if hour != target_hour || minute != target_min {
        return false;
    }

    match routine.schedule.frequency.as_str() {
        "daily" => {
            if let Some(days) = &routine.schedule.days {
                if days.is_empty() {
                    return true;
                }
                let wd = weekday_str(weekday);
                return days.iter().any(|d| d == wd);
            }
            return true;
        }
        "weekly" => {
            if let Some(day_val) = &routine.schedule.day {
                let current = weekday_str(weekday);
                if let Some(target) = day_val.as_str() {
                    return current == target;
                }
            }
            return false;
        }
        "monthly" => {
            if let Some(day_val) = &routine.schedule.day {
                if let Some(target) = day_val.as_u64() {
                    return month_day == target as u32;
                }
            }
            return false;
        }
        _ => return false,
    }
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
        }

        // 設定リフレッシュ（毎分 or 強制リフレッシュ時）。
        // つながらないときは最後に読んだ内容を使う（リマインダーや通知スケジュールの OS 通知は、オフラインでも出せる）
        if force_refresh || last_config_fetch.elapsed() > Duration::from_secs(60) {
            force_refresh = false;
            if let Some(routines) = read_config_as::<Vec<Routine>>(&app, b, &owner, &repo, "routines").await {
                cached_config = Some(RoutineConfig { routines });
            }
            if let Some(reminders) = read_config_as::<Vec<Reminder>>(&app, b, &owner, &repo, "reminders").await {
                cached_reminder_config = Some(ReminderConfig { reminders });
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

        // 通知スケジュール評価
        if let Some(notif_config) = &cached_notif_config {
            for notif in &notif_config.notifications {
                // Schedule構造体を再利用してshould_runで評価するためのダミーRoutineは使わず直接評価
                let time_parts: Vec<&str> = notif.schedule.time.split(':').collect();
                let target_hour: u32 = time_parts.first().and_then(|s| s.parse().ok()).unwrap_or(99);
                let target_min: u32 = time_parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(99);

                if now.hour() != target_hour || now.minute() != target_min {
                    continue;
                }

                // 曜日・日付チェック（Schedule評価を再利用）
                let dummy_routine = Routine {
                    name: notif.name.clone(),
                    schedule: notif.schedule.clone(),
                    issue: IssueTemplate {
                        title: String::new(),
                        labels: vec![],
                        body: None,
                    },
                    auto_close: None,
                };
                if !should_run(&dummy_routine, now.hour(), now.minute(), now.weekday(), now.day()) {
                    continue;
                }

                // 通知内容を生成
                let message = build_notification_message(&app, b, &owner, &repo, &notif.notify_type, notif.message.as_deref(), &now).await;
                if message.is_empty() {
                    continue;
                }

                // チャンネルに応じて送信
                if notif.channels.contains(&"os".to_string()) {
                    send_os_notification(&app, &notif.name, &message);
                }
                if notif.channels.contains(&"discord".to_string()) {
                    discord::send_text(&app, &owner, &repo, &format!("**{}**\n{}", notif.name, message));
                }
            }
        }

        // リマインダー評価（時刻が来たら通知し、発火済みを削除）
        if let Some(ref mut reminder_config) = cached_reminder_config {
            let now_str = now.format("%Y-%m-%dT%H:%M").to_string();
            let mut fired = false;

            for reminder in &reminder_config.reminders {
                if reminder.datetime <= now_str {
                    // 通知を送信
                    let message = format!("{} {}", offline::issue_ref(reminder.issue_number), reminder.title);
                    if reminder.channels.contains(&"os".to_string()) {
                        send_os_notification(&app, "リマインダー", &message);
                    }
                    if reminder.channels.contains(&"discord".to_string()) {
                        discord::send_text(&app, &owner, &repo, &format!("🔔 **リマインダー**\n{}", message));
                    }
                    fired = true;
                }
            }

            if fired {
                // 発火済みリマインダーを除去して保存（読んだあとに足されたものは残す）
                let base = serde_json::to_string(&reminder_config.reminders).ok();
                let remaining: Vec<Reminder> = reminder_config
                    .reminders
                    .iter()
                    .filter(|r| r.datetime > now_str)
                    .cloned()
                    .collect();
                reminder_config.reminders = remaining.clone();

                // つながらないときは送信待ちに並べる（そのあいだも、発火したものはもう出さない）
                if let Ok(json) = serde_json::to_string(&remaining) {
                    if let Err(e) = data::save_config(&app, b, &owner, &repo, "reminders", json, base).await {
                        eprintln!("発火済みリマインダーを削除できませんでした: {}", e);
                    }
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
            if should_run(
                routine,
                now.hour(),
                now.minute(),
                now.weekday(),
                now.day(),
            ) {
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

// --- 通知メッセージ生成 ---

/// 本文の <!-- gantt:開始/終了 --> の終了日（YYYY-MM-DD）。前後が逆なら遅いほう（画面の parseGanttDates と同じ）
fn gantt_end(body: &str) -> Option<String> {
    let is_date = |s: &str| {
        let b = s.as_bytes();
        b.len() == 10
            && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
    };
    let mut rest = body;
    while let Some(open) = rest.find("<!--") {
        let after = &rest[open + 4..];
        let Some(close) = after.find("-->") else { break };
        let inner = after[..close].trim();
        if let Some(dates) = inner.strip_prefix("gantt:") {
            if let Some((a, b)) = dates.trim().split_once('/') {
                if is_date(a) && is_date(b) {
                    return Some(if a <= b { b } else { a }.to_string());
                }
            }
        }
        rest = &after[close + 3..];
    }
    return None;
}

/// Issue の期限（YYYY-MM-DD）。画面（src/lib/due.ts の dueOf）と同じ決まり: ガントの終了日、なければマイルストーンの期限
fn due_of(issue: &serde_json::Value) -> Option<String> {
    if let Some(end) = issue["body"].as_str().and_then(gantt_end) {
        return Some(end);
    }
    return issue["milestone"]["due_on"]
        .as_str()
        .filter(|d| d.len() >= 10 && d.is_char_boundary(10))
        .map(|d| d[..10].to_string());
}

async fn build_notification_message(
    app: &Host,
    b: &Backend,
    owner: &str,
    repo: &str,
    notify_type: &str,
    custom_message: Option<&str>,
    now: &chrono::DateTime<Local>,
) -> String {
    match notify_type {
        "today_tasks" => {
            // 今日の未完了タスク一覧
            let issues_json = match data::list_issues(app, b, owner, repo, "open", false).await {
                Ok(json) => json,
                Err(_) => return String::new(),
            };
            let issues: Vec<serde_json::Value> = match serde_json::from_str(&issues_json) {
                Ok(v) => v,
                Err(_) => return String::new(),
            };

            // 進行中のタスクを抽出
            let active: Vec<String> = issues
                .iter()
                .filter(|i| {
                    i["labels"]
                        .as_array()
                        .map(|ls| {
                            ls.iter()
                                .any(|l| l["name"].as_str() == Some("状態:進行中"))
                        })
                        .unwrap_or(false)
                })
                .map(|i| {
                    format!(
                        "{} {}",
                        offline::issue_ref(i["number"].as_i64().unwrap_or(0)),
                        i["title"].as_str().unwrap_or("(無題)")
                    )
                })
                .collect();

            if active.is_empty() {
                return "進行中のタスクはありません".to_string();
            }
            return format!("進行中: {}件\n{}", active.len(), active.join("\n"));
        }
        "overdue" => {
            // 期限超過のタスク
            let today_str = now.format("%Y-%m-%d").to_string();
            let issues_json = match data::list_issues(app, b, owner, repo, "open", false).await {
                Ok(json) => json,
                Err(_) => return String::new(),
            };
            let issues: Vec<serde_json::Value> = match serde_json::from_str(&issues_json) {
                Ok(v) => v,
                Err(_) => return String::new(),
            };

            // 期限は画面と同じ決まり（ガントの終了日、なければマイルストーンの期限）
            let overdue: Vec<String> = issues
                .iter()
                .filter(|i| due_of(i).map(|due| due.as_str() < today_str.as_str()).unwrap_or(false))
                .map(|i| {
                    format!(
                        "{} {}",
                        offline::issue_ref(i["number"].as_i64().unwrap_or(0)),
                        i["title"].as_str().unwrap_or("(無題)")
                    )
                })
                .collect();

            if overdue.is_empty() {
                return String::new(); // 期限超過なしなら通知しない
            }
            return format!("期限超過: {}件\n{}", overdue.len(), overdue.join("\n"));
        }
        "summary" => {
            // 全体サマリー
            let issues_json = match data::list_issues(app, b, owner, repo, "open", false).await {
                Ok(json) => json,
                Err(_) => return String::new(),
            };
            let issues: Vec<serde_json::Value> = match serde_json::from_str(&issues_json) {
                Ok(v) => v,
                Err(_) => return String::new(),
            };
            let total = issues.len();
            let in_progress = issues
                .iter()
                .filter(|i| {
                    i["labels"]
                        .as_array()
                        .map(|ls| {
                            ls.iter()
                                .any(|l| l["name"].as_str() == Some("状態:進行中"))
                        })
                        .unwrap_or(false)
                })
                .count();
            let blocked = issues
                .iter()
                .filter(|i| {
                    i["labels"]
                        .as_array()
                        .map(|ls| {
                            ls.iter()
                                .any(|l| l["name"].as_str() == Some("状態:ブロック"))
                        })
                        .unwrap_or(false)
                })
                .count();
            return format!(
                "オープン: {}件 / 進行中: {}件 / ブロック: {}件",
                total, in_progress, blocked
            );
        }
        "custom" => {
            // カスタムメッセージ
            return custom_message.unwrap_or("").to_string();
        }
        _ => return String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn due_follows_the_screen_rule() {
        let ms = serde_json::json!({ "due_on": "2026-10-08T00:00:00Z" });
        // ガントの日程があれば、その終了日（マイルストーンの期限より先に見る）
        let i = serde_json::json!({ "body": "本文
<!-- gantt:2026-10-01/2026-10-03 -->
<!-- depends:#5 -->", "milestone": ms });
        assert_eq!(due_of(&i).as_deref(), Some("2026-10-03"));
        // 前後が逆でも遅いほう
        let i = serde_json::json!({ "body": "<!--gantt:2026-10-05/2026-10-02-->", "milestone": null });
        assert_eq!(due_of(&i).as_deref(), Some("2026-10-05"));
        // ガントの日程がなければマイルストーンの期限
        let i = serde_json::json!({ "body": "<!-- depends:#5 -->", "milestone": ms });
        assert_eq!(due_of(&i).as_deref(), Some("2026-10-08"));
        // どちらもなければ期限なし。形の崩れた印は読まない
        let i = serde_json::json!({ "body": "<!-- gantt:2026-10/2026-10-03 -->", "milestone": null });
        assert_eq!(due_of(&i), None);
        let i = serde_json::json!({ "body": null, "milestone": null });
        assert_eq!(due_of(&i), None);
    }
}
