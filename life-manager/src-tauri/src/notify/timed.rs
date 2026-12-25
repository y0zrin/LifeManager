//! 決まった時刻の通知の中身（今日のタスク・期限を過ぎたタスク・全体のまとめ・自由な文）。送るのは scheduler/routine.rs
use serde_json::Value;

/// Discord のカードに入れる字数（card.rs の TEXT_MAX より少し短くして、リンクの途中で切れないように）
const DISCORD_MAX: usize = 1400;
/// OS の通知に出す字数
const OS_MAX: usize = 300;

enum Row {
    Text(String),
    Task(i64, String),
}

/// 通知の中身。task を除けば、どこに送っても同じ文
pub struct Content(Vec<Row>);

impl Content {
    /// OS の通知に出す文
    pub fn plain(&self) -> String {
        return self.write(OS_MAX, |number, title| format!("{} {}", crate::offline::issue_ref(number), title));
    }

    /// Discord に送る文。番号を、タスクへのリンクにする（ローカルのプロジェクトと、まだ GitHub にないタスクは番号のまま）
    pub fn linked(&self, owner: &str, repo: &str) -> String {
        let local = crate::local::is_local(owner);
        return self.write(DISCORD_MAX, |number, title| {
            let key = crate::offline::issue_ref(number);
            if local || number <= 0 {
                return format!("{} {}", key, title);
            }
            return format!("[{}](https://github.com/{}/{}/issues/{}) {}", key, owner, repo, number, title);
        });
    }

    fn write(&self, max: usize, task: impl Fn(i64, &str) -> String) -> String {
        let mut lines: Vec<String> = Vec::new();
        let mut size = 0;
        for (i, row) in self.0.iter().enumerate() {
            let line = match row {
                Row::Text(text) => text.clone(),
                Row::Task(number, title) => task(*number, &super::card::cut(title, 60)),
            };
            size += line.chars().count() + 1;
            if i > 0 && size > max {
                let rest = self.0[i..].iter().filter(|r| matches!(r, Row::Task(..))).count();
                if rest > 0 {
                    lines.push(format!("ほか {} 件", rest));
                }
                break;
            }
            lines.push(line);
        }
        return lines.join("\n");
    }
}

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
pub fn due_of(issue: &serde_json::Value) -> Option<String> {
    if let Some(end) = issue["body"].as_str().and_then(gantt_end) {
        return Some(end);
    }
    return issue["milestone"]["due_on"]
        .as_str()
        .filter(|d| d.len() >= 10 && d.is_char_boundary(10))
        .map(|d| d[..10].to_string());
}

fn labelled(issue: &Value, name: &str) -> bool {
    return issue["labels"].as_array().is_some_and(|ls| ls.iter().any(|l| l["name"].as_str() == Some(name)));
}

/// 通知の中身を作る。kind は設定の type。該当するタスクがなければ None（その日は送らない）
pub fn content(kind: &str, message: Option<&str>, issues: &[Value], today: &str) -> Option<Content> {
    let tasks: Vec<&Value> = issues.iter().filter(|i| !labelled(i, "種別:メモ")).collect();
    let group = |head: &str, of: Vec<&Value>| {
        let rows = of.iter().map(|i| Row::Task(i["number"].as_i64().unwrap_or(0), i["title"].as_str().unwrap_or("(無題)").to_string()));
        return if of.is_empty() { vec![] } else { [Row::Text(format!("{}: {}件", head, of.len()))].into_iter().chain(rows).collect() };
    };
    let rows = match kind {
        "today_tasks" => {
            let (due, rest): (Vec<&Value>, Vec<&Value>) = tasks.into_iter().partition(|i| due_of(i).as_deref() == Some(today));
            let mut rows = group("今日が期限", due);
            rows.extend(group("進行中", rest.into_iter().filter(|i| labelled(i, "状態:進行中")).collect()));
            rows
        }
        "overdue" => group("期限を過ぎたタスク", tasks.into_iter().filter(|i| due_of(i).is_some_and(|due| due.as_str() < today)).collect()),
        "summary" => {
            let count = |name: &str| tasks.iter().filter(|i| labelled(i, name)).count();
            vec![Row::Text(format!("オープン: {}件 / 進行中: {}件 / ブロック: {}件", tasks.len(), count("状態:進行中"), count("状態:ブロック")))]
        }
        "custom" => message.map(str::trim).filter(|m| !m.is_empty()).map(|m| Row::Text(m.to_string())).into_iter().collect(),
        _ => vec![],
    };
    return if rows.is_empty() { None } else { Some(Content(rows)) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn task(number: i64, title: &str, end: &str, label: &str) -> Value {
        let body = if end.is_empty() { String::new() } else { format!("<!-- gantt:2026-12-01/{} -->", end) };
        return json!({ "number": number, "title": title, "body": body, "labels": [{ "name": label }], "milestone": null });
    }

    #[test]
    fn todays_tasks_are_those_due_today_and_in_progress() {
        let today = "2026-12-25";
        let issues = [
            task(1, "背景", today, "状態:進行中"),
            task(2, "BGM", "2026-12-28", "状態:進行中"),
            task(3, "敵", "2026-12-24", "状態:未着手"),
            task(4, "メモ", today, "種別:メモ"),
            task(-1, "オフライン", today, ""),
        ];
        let of = |kind: &str| content(kind, None, &issues, today).map(|c| c.plain());
        // 今日が期限で進行中のタスクは、1 回だけ出す。メモは出さない
        assert_eq!(of("today_tasks").unwrap(), format!("今日が期限: 2件\n#1 背景\n{} オフライン\n進行中: 1件\n#2 BGM", crate::offline::issue_ref(-1)));
        assert_eq!(of("overdue").unwrap(), "期限を過ぎたタスク: 1件\n#3 敵");
        assert_eq!(of("summary").unwrap(), "オープン: 4件 / 進行中: 2件 / ブロック: 0件");
        // 該当するタスクがなければ送らない
        assert!(content("today_tasks", None, &issues[2..4], today).is_none() && content("overdue", None, &issues[..2], today).is_none());
        assert!(content("custom", Some(" "), &[], today).is_none() && content("unknown", None, &issues, today).is_none());
        assert_eq!(content("custom", Some("提出は 17 時"), &[], today).unwrap().linked("o", "r"), "提出は 17 時");
    }

    #[test]
    fn a_long_list_ends_with_the_rest_count() {
        let today = "2026-12-25";
        let many: Vec<Value> = (1..=60).map(|n| task(n, "とても長い題のタスクをここに書いておく", today, "")).collect();
        let c = content("today_tasks", None, &many, today).unwrap();
        for text in [c.plain(), c.linked("owner", "repo")] {
            let shown = text.lines().filter(|l| l.contains("長い題")).count();
            assert!(shown > 0 && text.chars().count() < 1500);
            assert!(text.ends_with(&format!("ほか {} 件", 60 - shown)), "{}", text);
        }
        assert!(c.linked("owner", "repo").contains("[#1](https://github.com/owner/repo/issues/1) とても"));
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
