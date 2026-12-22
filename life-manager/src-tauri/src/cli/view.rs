//! GitHub の JSON を、コマンドの結果に使う項目だけに整える（GitHub の Issue は 1 件が 3 KB ほどあり、ほとんどが使わない URL なので）
use crate::marks;
use serde_json::{json, Map, Value};

pub fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(String::from)
}

pub fn names(v: &Value, key: &str, field: &str) -> Vec<String> {
    v[key].as_array().into_iter().flatten().filter_map(|x| x[field].as_str().map(String::from)).collect()
}

/// ラベルの並びから、「種別:」などの値を 1 つ取り出す
fn label_value(labels: &[String], prefixes: &[&str]) -> Option<String> {
    labels.iter().find_map(|l| prefixes.iter().find_map(|p| l.strip_prefix(p)).map(String::from))
}

/// API の URL（…/issues/12）の番号
pub fn number_in_url(url: Option<&str>) -> Option<i64> {
    url?.rsplit('/').next()?.parse().ok()
}

/// 空（null・空の並び）の項目を外す
fn compact(v: Value) -> Value {
    match v {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, x)| !x.is_null() && x.as_array().is_none_or(|a| !a.is_empty())).collect::<Map<_, _>>()),
        other => other,
    }
}

/// アプリの処理の結果を、コマンドの結果に使う形に整える: 人は名前だけにして、空の項目と、画面でだけ使う項目を外す
pub fn lean(v: Value) -> Value {
    match v {
        Value::Object(map) if map.contains_key("login") && map.contains_key("avatar_url") => map["login"].clone(),
        Value::Object(map) => {
            let kept = map.into_iter().filter(|(k, x)| !x.is_null() && k != "avatar_url" && k != "node_id").map(|(k, x)| (if k == "html_url" { "url".into() } else { k }, lean(x)));
            compact(Value::Object(kept.collect()))
        }
        Value::Array(all) => Value::Array(all.into_iter().map(lean).collect()),
        other => other,
    }
}

/// 文字の並び（人の名前など）
pub fn words(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

/// 「2026-12-22T10:00:00Z」を、この PC の時刻の「2026-12-22 19:00」にする
pub fn time(v: &Value) -> String {
    let text = v.as_str().unwrap_or("");
    match chrono::DateTime::parse_from_rfc3339(text) {
        Ok(t) => t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string(),
        Err(_) => text.to_string(),
    }
}

pub fn first_line(v: &Value) -> &str {
    v.as_str().unwrap_or("").lines().next().unwrap_or("")
}

/// タスク 1 件（一覧用）。due は日程の終わり、なければマイルストーンの期限（画面の期限と同じ）
pub fn issue(i: &Value) -> Value {
    let labels = names(i, "labels", "name");
    let body = i["body"].as_str().unwrap_or("");
    let closed = i["state"].as_str() == Some("closed");
    let read = marks::read_all(body, closed, &labels);
    let milestone_due = i["milestone"]["due_on"].as_str().map(|d| d.chars().take(10).collect::<String>());
    let sub = &i["sub_issues_summary"];
    compact(json!({
        "number": i["number"],
        "title": i["title"],
        "state": i["state"],
        "state_reason": i["state_reason"],
        "type": label_value(&labels, &["種別:"]),
        "status": label_value(&labels, &["状態:"]),
        "priority": label_value(&labels, &["優先:"]),
        "section": label_value(&labels, &["セクション:", "分野:"]),
        "estimate": label_value(&labels, &[marks::ESTIMATE_PREFIX]),
        "labels": labels,
        "assignees": names(i, "assignees", "login"),
        "milestone": i["milestone"]["title"],
        "start": read["start"],
        "due": if read["due"].is_null() { json!(milestone_due) } else { read["due"].clone() },
        "depends": read["depends"],
        "related": marks::related(body),
        "progress": read["progress"],
        "parent": number_in_url(i["parent_issue_url"].as_str()),
        "sub_issues": if sub["total"].as_u64().unwrap_or(0) > 0 { json!({ "total": sub["total"], "completed": sub["completed"] }) } else { Value::Null },
        "comments": i["comments"],
        "author": i["user"]["login"],
        "created_at": i["created_at"],
        "updated_at": i["updated_at"],
        "closed_at": i["closed_at"],
        "url": i["html_url"],
    }))
}

/// 一覧の 1 行「#12 [進行中] 題  優先:高  3pt  @y0zrin  〜2026-12-25」
pub fn issue_line(i: &Value) -> String {
    let mut out = format!("#{} ", i["number"]);
    let status = if i["state"] == "closed" { Some(if i["state_reason"] == "not_planned" { "予定なし" } else { "完了" }.to_string()) } else { text(i, "status") };
    if let Some(s) = status {
        out.push_str(&format!("[{}] ", s));
    }
    out.push_str(i["title"].as_str().unwrap_or(""));
    if let Some(p) = text(i, "priority") {
        out.push_str(&format!("  優先:{}", p));
    }
    if let Some(e) = text(i, "estimate") {
        out.push_str(&format!("  {}", e));
    }
    for a in i["assignees"].as_array().into_iter().flatten().filter_map(|a| a.as_str()) {
        out.push_str(&format!("  @{}", a));
    }
    if let Some(d) = text(i, "due") {
        out.push_str(&format!("  〜{}", d));
    }
    out
}

pub fn comment(c: &Value) -> Value {
    json!({ "id": c["id"], "author": c["user"]["login"], "created_at": c["created_at"], "body": c["body"], "url": c["html_url"] })
}

/// マイルストーンの説明の「開始: YYYY-MM-DD」の行なら、その日付
pub fn start_line(line: &str) -> Option<&str> {
    let date = line.trim().strip_prefix("開始")?.trim_start_matches([':', '：']).trim();
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok().filter(|_| date.len() == 10).map(|_| date)
}

pub fn milestone(m: &Value) -> Value {
    let description = m["description"].as_str().unwrap_or("");
    let text: Vec<&str> = description.lines().filter(|l| start_line(l).is_none()).collect();
    let text = text.join("\n").trim().to_string();
    compact(json!({
        "number": m["number"],
        "title": m["title"],
        "state": m["state"],
        "due": m["due_on"].as_str().map(|d| d.chars().take(10).collect::<String>()),
        "start": description.lines().find_map(start_line),
        "description": Some(text).filter(|t| !t.is_empty()),
        "open_issues": m["open_issues"],
        "closed_issues": m["closed_issues"],
        "closed_at": m["closed_at"],
        "url": m["html_url"],
    }))
}

pub fn label(l: &Value) -> Value {
    json!({ "name": l["name"], "color": l["color"], "description": l["description"].as_str().unwrap_or("") })
}

/// 変更の履歴 1 件（コメントは別に読むので外す）
pub fn event(e: &Value) -> Option<Value> {
    if e["event"].as_str()? == "commented" {
        return None;
    }
    let by = [&e["actor"]["login"], &e["user"]["login"], &e["author"]["name"]].into_iter().find(|v| v.is_string()).cloned();
    let issue = [&e["source"]["issue"]["number"], &e["sub_issue"]["number"], &e["parent_issue"]["number"]].into_iter().find(|v| v.is_number()).cloned();
    Some(compact(json!({
        "event": e["event"],
        "at": e["created_at"].as_str().or(e["submitted_at"].as_str()).or(e["author"]["date"].as_str()),
        "by": by,
        "label": e["label"]["name"],
        "assignee": e["assignee"]["login"],
        "milestone": e["milestone"]["title"],
        "from": e["rename"]["from"],
        "to": e["rename"]["to"],
        "reason": e["state_reason"],
        "issue": issue,
        "commit": e["commit_id"].as_str().or(e["sha"].as_str()),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-131（1.1 単体テスト仕様書）: タスクを、コマンドの結果の形に整える（変更 23）
    #[test]
    fn shapes_an_issue_for_the_command() {
        let raw = json!({
            "number": 12, "title": "ジャンプ", "state": "open", "state_reason": null, "body": "作る\n<!-- gantt:2026-12-22/2026-12-25 -->\n<!-- depends:#3 -->",
            "labels": [{ "name": "種別:バグ" }, { "name": "状態:進行中" }, { "name": "見積:3pt" }, { "name": "分野:仕事" }],
            "assignees": [{ "login": "a" }], "milestone": { "title": "α版", "due_on": "2027-01-31T00:00:00Z" },
            "parent_issue_url": "https://api.github.com/repos/o/r/issues/7", "sub_issues_summary": { "total": 0, "completed": 0 },
            "comments": 2, "user": { "login": "b" }, "html_url": "https://github.com/o/r/issues/12",
        });
        let i = issue(&raw);
        assert_eq!((&i["type"], &i["status"], &i["section"], &i["estimate"]), (&json!("バグ"), &json!("進行中"), &json!("仕事"), &json!("3pt")));
        assert_eq!((&i["start"], &i["due"], &i["depends"], &i["parent"]), (&json!("2026-12-22"), &json!("2026-12-25"), &json!([3]), &json!(7)));
        assert!(i.get("priority").is_none() && i.get("sub_issues").is_none() && i.get("body").is_none());
        assert_eq!(issue_line(&i), "#12 [進行中] ジャンプ  3pt  @a  〜2026-12-25");
        // 日程がなければ、マイルストーンの期限
        let mut plain = raw.clone();
        plain["body"] = Value::Null;
        assert_eq!(issue(&plain)["due"], "2027-01-31");
    }

    #[test]
    fn makes_a_result_lean() {
        let who = json!({ "login": "a", "avatar_url": "u" });
        let v = json!({ "user": who, "node_id": "n", "html_url": "h", "merged_by": null, "labels": [], "reviews": [{ "actor": who, "at": "t", "line": null }] });
        assert_eq!(lean(v), json!({ "user": "a", "url": "h", "reviews": [{ "actor": "a", "at": "t" }] }));
    }

    #[test]
    fn shapes_the_history() {
        assert_eq!(event(&json!({ "event": "commented", "body": "x" })), None);
        let e = event(&json!({ "event": "renamed", "created_at": "t", "actor": { "login": "a", "avatar_url": "u" }, "rename": { "from": "x", "to": "y" }, "url": "z" })).unwrap();
        assert_eq!(e, json!({ "event": "renamed", "at": "t", "by": "a", "from": "x", "to": "y" }));
    }
}
