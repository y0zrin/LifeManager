//! 設定ファイル（config/*.yaml）の読み書き。画面とは、ファイルの「一部」を JSON でやりとりする。
//! notifications.yaml は「通知スケジュール」と「イベント通知」の 2 つに分けて扱う（片方を書き換えても、もう片方は今のファイルのものを残す）
use crate::scheduler::routine::{EventNotificationConfig, NotificationConfig, Reminder, ReminderConfig, Routine, RoutineConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub struct Kind {
    pub key: &'static str,
    pub path: &'static str,
    /// 画面に出す名前（「〜を保存しました」）
    pub label: &'static str,
    /// ファイルがないときの内容
    pub empty: &'static str,
    pub commit: &'static str,
}

pub const KINDS: [Kind; 7] = [
    Kind { key: "routines", path: "config/routines.yaml", label: "ルーチン設定", empty: "[]", commit: "ルーチン設定を更新" },
    Kind {
        key: "notifications",
        path: "config/notifications.yaml",
        label: "通知スケジュール",
        empty: "[]",
        commit: "通知スケジュール設定を更新",
    },
    Kind {
        key: "event_notifications",
        path: "config/notifications.yaml",
        label: "イベント通知設定",
        empty: "null",
        commit: "イベント通知設定を更新",
    },
    Kind { key: "reminders", path: "config/reminders.yaml", label: "リマインダー", empty: "[]", commit: "リマインダーを更新" },
    Kind { key: "board", path: "config/board.yaml", label: "ボード設定", empty: "null", commit: "ボード設定を更新" },
    // タスク一覧の「保存した見方」。チームで共有する（一覧そのままの形で書く）
    Kind { key: "views", path: "config/views.yaml", label: "保存した見方", empty: "[]", commit: "保存した見方を更新" },
    // 見積もりの単位（ポイント・時間・日・人月）。チームで一つ
    Kind { key: "estimate", path: "config/estimate.yaml", label: "見積もりの単位", empty: "null", commit: "見積もりの単位を更新" },
];

pub fn kind(key: &str) -> Result<&'static Kind, String> {
    KINDS.iter().find(|k| k.key == key).ok_or_else(|| format!("知らない設定です: {}", key))
}

fn yaml_error(e: serde_yaml::Error) -> String {
    format!("YAMLパースエラー: {}", e)
}

fn json_error(e: serde_json::Error) -> String {
    format!("JSONパースエラー: {}", e)
}

fn to_json(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}

fn to_yaml(value: &impl Serialize) -> Result<String, String> {
    serde_yaml::to_string(value).map_err(|e| format!("YAMLシリアライズエラー: {}", e))
}

/// 保存した見方の一つ。人が views.yaml を読んだときに分かりやすいよう、名前を先頭に書く（ほかの項目は画面が決める）
#[derive(Serialize, Deserialize)]
struct SavedView {
    name: String,
    #[serde(flatten)]
    rest: serde_json::Map<String, Value>,
}

fn notification_config(content: Option<&str>) -> NotificationConfig {
    content
        .and_then(|c| serde_yaml::from_str::<NotificationConfig>(c).ok())
        .unwrap_or(NotificationConfig { notifications: Vec::new(), event_notifications: None })
}

/// ファイルの中身（ないときは None）から、画面に渡す JSON を作る
pub fn read_part(kind: &Kind, content: Option<&str>) -> Result<String, String> {
    let Some(content) = content else { return Ok(kind.empty.to_string()) };
    match kind.key {
        "routines" => to_json(&serde_yaml::from_str::<RoutineConfig>(content).map_err(yaml_error)?.routines),
        "notifications" => to_json(&serde_yaml::from_str::<NotificationConfig>(content).map_err(yaml_error)?.notifications),
        "event_notifications" => {
            match serde_yaml::from_str::<NotificationConfig>(content).map_err(yaml_error)?.event_notifications {
                Some(events) => to_json(&events),
                None => Ok("null".to_string()),
            }
        }
        "reminders" => to_json(&serde_yaml::from_str::<ReminderConfig>(content).map_err(yaml_error)?.reminders),
        "views" => to_json(&serde_yaml::from_str::<Option<Vec<SavedView>>>(content).map_err(yaml_error)?.unwrap_or_default()),
        _ => to_json(&serde_yaml::from_str::<Value>(content).map_err(yaml_error)?),
    }
}

/// 今のファイルの中身（ないときは None）の一部を json で置き換えた、新しいファイルの中身
pub fn write_part(kind: &Kind, content: Option<&str>, json: &str) -> Result<String, String> {
    match kind.key {
        "routines" => {
            let routines: Vec<Routine> = serde_json::from_str(json).map_err(json_error)?;
            to_yaml(&RoutineConfig { routines })
        }
        "notifications" => {
            let mut config = notification_config(content);
            config.notifications = serde_json::from_str(json).map_err(json_error)?;
            to_yaml(&config)
        }
        "event_notifications" => {
            let mut config = notification_config(content);
            config.event_notifications = serde_json::from_str::<Option<EventNotificationConfig>>(json).map_err(json_error)?;
            to_yaml(&config)
        }
        "reminders" => {
            let reminders: Vec<Reminder> = serde_json::from_str(json).map_err(json_error)?;
            // GitHub に作れなかった Issue（仮の番号のまま）のリマインダーは書かない
            let reminders = reminders.into_iter().filter(|r| r.issue_number > 0).collect();
            to_yaml(&ReminderConfig { reminders })
        }
        "views" => to_yaml(&serde_json::from_str::<Vec<SavedView>>(json).map_err(json_error)?),
        _ => to_yaml(&serde_json::from_str::<Value>(json).map_err(json_error)?),
    }
}

/// まだ GitHub に作っていない Issue（仮の番号）のリマインダーがあるか
pub fn has_temporary_reminders(json: &str) -> bool {
    serde_json::from_str::<Vec<Value>>(json)
        .map(|list| list.iter().any(|r| r["issue_number"].as_i64().map_or(false, |n| n < 0)))
        .unwrap_or(false)
}

/// JSON として同じ内容か（空白や並びの書き方の違いは気にしない）
pub fn same_json(a: &str, b: &str) -> bool {
    match (serde_json::from_str::<Value>(a), serde_json::from_str::<Value>(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// 一覧（JSON の配列）を、足したもの・外したものだけ当ててまとめる（どちらの変更も残る）。
/// 名前のあるもの（ルーチン・通知・見方）を両方で書き換えていたら、local のほうにする（同じ名前のものを 2 つにしない。7-43）
pub fn merge_lists(base: &str, local: &str, remote: &str) -> Option<String> {
    let parse = |s: &str| serde_json::from_str::<Vec<Value>>(s).ok();
    let (base, local, remote) = (parse(base)?, parse(local)?, parse(remote)?);
    let mut merged: Vec<Value> = remote.into_iter().filter(|r| !(base.contains(r) && !local.contains(r))).collect();
    for added in local.iter().filter(|l| !base.contains(l)) {
        if merged.contains(added) {
            continue;
        }
        let same = |x: &Value| x["name"].is_string() && x["name"] == added["name"];
        match merged.iter_mut().find(|m| same(m) && !base.contains(m) && base.iter().any(same)) {
            Some(theirs) => *theirs = added.clone(),
            None => merged.push(added.clone()),
        }
    }
    serde_json::to_string(&merged).ok()
}

/// 保存する一覧に、画面が読んだあとでコマンドやほかの人が変えた分を当てはめる（7-40 #508）。
/// base は画面が読んだときの一覧（None なら当てはめない）、content は今のファイル
pub fn keep_others(kind: &Kind, content: Option<&str>, base: Option<&str>, json: &str) -> Result<String, String> {
    let Some(base) = base else { return Ok(json.to_string()) };
    // 書いて読み直した形にそろえて比べる（画面で作ったばかりのものは、省いた項目の書き方が違う）
    let form = |s: &str| write_part(kind, None, s).and_then(|yaml| read_part(kind, Some(&yaml)));
    // 今のファイルが壊れていれば、これまでどおり書き直す
    let Ok(now) = read_part(kind, content) else { return Ok(json.to_string()) };
    let base = form(base)?;
    if same_json(&base, &now) {
        return Ok(json.to_string());
    }
    Ok(merge_lists(&base, &form(json)?, &now).unwrap_or_else(|| json.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-162: アプリを開いているあいだにコマンドが足したルーチンは、アプリで保存しても残る（7-40）
    #[test]
    fn saving_a_list_keeps_what_others_changed() {
        let routines = kind("routines").unwrap();
        let one = |name: &str, more: &str| format!(r#"{{"name":"{}","schedule":{{"frequency":"daily","time":"09:00"{}}},"issue":{{"title":"{}","labels":[]}}}}"#, name, more, name);
        let list = |all: &[&String]| format!("[{}]", all.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","));
        let file = |json: &str| write_part(routines, None, json).unwrap();
        let names = |json: &str| serde_json::from_str::<Vec<Value>>(json).unwrap().iter().map(|r| r["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let (a, b, cli) = (one("a", ""), one("b", ""), one("cli", ""));
        // 画面は [a] を読んだ。そのあとコマンドが cli を足した
        let now = file(&list(&[&a, &cli]));
        assert_eq!(names(&keep_others(routines, Some(&now), Some(&list(&[&a])), &list(&[&a, &b])).unwrap()), ["a", "cli", "b"]);
        // a を外す・a を書き換える
        assert_eq!(names(&keep_others(routines, Some(&now), Some(&list(&[&a])), "[]").unwrap()), ["cli"]);
        let later = one("a", r#","days":["mon"]"#);
        let changed = keep_others(routines, Some(&now), Some(&list(&[&a])), &list(&[&later])).unwrap();
        assert!(names(&changed) == ["cli", "a"] && changed.contains("mon"));
        // 両方で同じ a を書き換えていたら、保存するほうの 1 つにする（7-43）
        let theirs = file(&list(&[&one("a", r#","days":["fri"]"#), &cli]));
        let both = keep_others(routines, Some(&theirs), Some(&list(&[&a])), &list(&[&later])).unwrap();
        assert!(names(&both) == ["a", "cli"] && both.contains("mon") && !both.contains("fri"), "{}", both);
        // だれも変えていなければ、並びもそのまま。base がなければ、全部を書き直す
        assert_eq!(names(&keep_others(routines, Some(&file(&list(&[&a, &b]))), Some(&list(&[&a, &b])), &list(&[&b, &a])).unwrap()), ["b", "a"]);
        assert_eq!(names(&keep_others(routines, Some(&now), None, &list(&[&b])).unwrap()), ["b"]);
        // 画面で作ったばかりのもの（null の項目がある）も、同じものだと分かる
        let fresh = one("a", r#","days":null,"start_date":null"#);
        assert_eq!(names(&keep_others(routines, Some(&now), Some(&list(&[&fresh])), "[]").unwrap()), ["cli"]);
        // ファイルがない・壊れている
        assert_eq!(names(&keep_others(routines, None, Some("[]"), &list(&[&a])).unwrap()), ["a"]);
        assert_eq!(names(&keep_others(routines, Some("routines: ["), Some("[]"), &list(&[&a])).unwrap()), ["a"]);
    }

    #[test]
    fn changing_schedules_keeps_event_settings_in_the_same_file() {
        let file = "notifications:\n- name: 朝\n  schedule:\n    frequency: daily\n    time: '08:00'\n  type: today_tasks\n  channels: [os]\nevent_notifications:\n  enabled: true\n  os_for_own_actions: false\n  events: {}\n";
        let schedules = kind("notifications").unwrap();
        let events = kind("event_notifications").unwrap();
        let written = write_part(schedules, Some(file), "[]").unwrap();
        assert_eq!(read_part(schedules, Some(&written)).unwrap(), "[]");
        assert!(same_json(&read_part(events, Some(&written)).unwrap(), &read_part(events, Some(file)).unwrap()));
        // ファイルがないときは空
        assert_eq!(read_part(events, None).unwrap(), "null");
    }

    #[test]
    fn saved_views_are_written_as_a_plain_list_and_merged() {
        let views = kind("views").unwrap();
        let mine = r#"{"name":"今週やること","filters":{"状態:":{"values":["状態:進行中"],"mode":"any"}},"assignee":"@me","state":"open","sort":"due","group":"state","mode":"table"}"#;
        let yaml = write_part(views, None, &format!("[{}]", mine)).unwrap();
        // 手で読めるよう、一覧をそのまま YAML にする
        assert!(yaml.starts_with("- name: 今週やること"), "{}", yaml);
        assert!(same_json(&read_part(views, Some(&yaml)).unwrap(), &format!("[{}]", mine)));
        // ファイルがないときは空の一覧
        assert_eq!(read_part(views, None).unwrap(), "[]");
        // 二人が同時に足した見方は、どちらも残る
        let other = r#"{"name":"不具合だけ","filters":{},"assignee":"","state":"open","sort":"priority","group":"none","mode":"card"}"#;
        let merged = merge_lists("[]", &format!("[{}]", mine), &format!("[{}]", other)).unwrap();
        assert!(same_json(&merged, &format!("[{},{}]", other, mine)));
    }

    #[test]
    fn reminders_added_on_both_sides_are_all_kept() {
        let a = r#"{"issue_number":1,"title":"a","datetime":"2026-10-01T09:00","channels":["os"]}"#;
        let b = r#"{"issue_number":2,"title":"b","datetime":"2026-10-02T09:00","channels":["os"]}"#;
        let c = r#"{"issue_number":3,"title":"c","datetime":"2026-10-03T09:00","channels":["os"]}"#;
        // 手元: b を足した。GitHub: a が済んで消え、c が足された
        let merged = merge_lists(&format!("[{}]", a), &format!("[{},{}]", a, b), &format!("[{}]", c)).unwrap();
        assert!(same_json(&merged, &format!("[{},{}]", c, b)));
        // 仮の番号のリマインダーは GitHub に書かない
        let reminders = kind("reminders").unwrap();
        let yaml = write_part(reminders, None, &format!("[{},{}]", a, a.replace("\"issue_number\":1", "\"issue_number\":-1"))).unwrap();
        assert_eq!(serde_yaml::from_str::<ReminderConfig>(&yaml).unwrap().reminders.len(), 1);
    }
}
