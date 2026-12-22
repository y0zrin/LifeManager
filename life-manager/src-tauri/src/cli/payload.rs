//! GitHub に送る中身を整える（本文・ラベル・マイルストーン）と、GitHub のエラーを直し方のわかる文にする
use crate::github::client::is_network_error;
use crate::github::errors::github_message;
use serde_json::Value;

/// 本文のバイト列を文字にする。UTF-8 として読めなければエラー。
/// 先頭の BOM だけを外し、ほかは変えない（改行の CRLF も、末尾の空白や空行も、そのまま送る）
pub fn read_body(bytes: Vec<u8>) -> Result<String, String> {
    let text = String::from_utf8(bytes).map_err(|e| {
        format!(
            "本文を UTF-8 として読めませんでした（{} バイト目）。ファイルを UTF-8 で保存し直してください",
            e.utf8_error().valid_up_to() + 1
        )
    })?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

/// タスクに付けるラベル。アプリでタスクを作成するときと同じく、種別のラベルがなければ「種別:イシュー」
/// （kind を指定したら「種別:{kind}」）を、状態のラベルがなければ「状態:未整理」を付ける。同じラベルは 1 つにする
pub fn task_labels(kind: Option<&str>, labels: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    match kind {
        Some(k) => out.push(format!("種別:{}", k)),
        None if !labels.iter().any(|l| l.starts_with("種別:")) => out.push("種別:イシュー".into()),
        None => {}
    }
    out.extend(labels.iter().cloned());
    if !out.iter().any(|l| l.starts_with("状態:")) {
        out.push("状態:未整理".into());
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|l| seen.insert(l.clone()));
    out
}

/// タスクを閉じるときに送るラベル: アプリで閉じるときと同じく、状態のラベルを外したもの（7-26）。
/// 状態が付いていなければ None（ラベルは送らない）
pub fn labels_on_close(issue: &Value) -> Option<Vec<String>> {
    let names: Vec<String> = issue["labels"].as_array().into_iter().flatten().filter_map(|l| l["name"].as_str().map(String::from)).collect();
    let rest: Vec<String> = names.iter().filter(|n| !n.starts_with("状態:")).cloned().collect();
    (rest.len() < names.len()).then_some(rest)
}

/// 指定したマイルストーンの番号。名前が一致するもの（閉じたものも）を先に探し、なければ数字を番号として探す
pub fn find_milestone(milestones: &[Value], wanted: &str) -> Result<u32, String> {
    let number_of = |m: &Value| m["number"].as_u64().map(|n| n as u32);
    if let Some(n) = milestones.iter().find(|m| m["title"].as_str() == Some(wanted)).and_then(number_of) {
        return Ok(n);
    }
    if let Ok(n) = wanted.trim_start_matches('#').parse::<u32>() {
        if milestones.iter().any(|m| number_of(m) == Some(n)) {
            return Ok(n);
        }
    }
    let mut names: Vec<&str> = milestones.iter().filter(|m| m["state"].as_str() == Some("open")).filter_map(|m| m["title"].as_str()).collect();
    names.dedup();
    Err(if names.is_empty() {
        format!("マイルストーン「{}」が見つかりません", wanted)
    } else {
        format!("マイルストーン「{}」が見つかりません（開いているもの: {}）", wanted, names.join("、"))
    })
}

/// 作成したタスクに付かなかったもの。リポジトリに書き込む権限がないと、GitHub はラベル・担当者・マイルストーンを
/// エラーにせずに外すので、指定したものと GitHub が返したタスクを比べる
pub fn dropped_fields(labels: &[String], assignees: &[String], milestone: Option<u32>, issue: &Value) -> Vec<String> {
    let names = |key: &str, field: &str| -> Vec<String> {
        issue[key].as_array().into_iter().flatten().filter_map(|v| v[field].as_str().map(|s| s.to_lowercase())).collect()
    };
    let got_labels = names("labels", "name");
    let got_assignees = names("assignees", "login");
    let mut out: Vec<String> = Vec::new();
    out.extend(labels.iter().filter(|l| !got_labels.contains(&l.to_lowercase())).map(|l| format!("ラベル「{}」", l)));
    out.extend(assignees.iter().filter(|a| !got_assignees.contains(&a.to_lowercase())).map(|a| format!("担当者 {}", a)));
    if let Some(n) = milestone {
        if issue["milestone"]["number"].as_u64() != Some(n as u64) {
            out.push(format!("マイルストーン {}", n));
        }
    }
    out
}

/// 鍵の期限の横に出す文。期限が過ぎていても、更新の鍵が使えるあいだは、次に使ったときに更新される（7-28）
pub fn expiry_note(now: i64, expires_at: Option<i64>, refresh_expires_at: Option<i64>) -> &'static str {
    if refresh_expires_at.is_some_and(|r| now >= r) {
        return "更新の鍵の期限が過ぎています。lifemanager login でログインし直してください";
    }
    if expires_at.is_some_and(|at| now >= at) {
        return "過ぎています。次に使ったときに自動で更新します";
    }
    "期限の前に自動で更新します"
}

/// GitHub のエラーを、何が起きたかと直し方の文にする
pub fn describe_error(err: &str) -> String {
    if is_network_error(err) {
        return format!("{}（つながってから、もう一度実行してください）", err);
    }
    let status = err.strip_prefix("HTTP ").and_then(|rest| rest.get(..3));
    let detail = github_message(err);
    match status {
        Some("401") => "ログインの期限が切れたか、GitHub で取り消されました。lifemanager login でログインし直してください".into(),
        Some("403") => format!(
            "このリポジトリに書き込む権限がありません（{}）。リポジトリの権限と、Life Manager App に許可したリポジトリを確認してください",
            detail
        ),
        Some("404") => format!(
            "リポジトリかタスクが見つかりません（{}）。名前と番号を確認してください。非公開のリポジトリなら、Life Manager App に許可してあるかも確認してください",
            detail
        ),
        Some("410") => format!("そのタスクは削除されています（{}）", detail),
        Some(code) => format!("GitHub に断られました（HTTP {}）: {}", code, detail),
        None => err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // UT-115（1.1 単体テスト仕様書）: 閉じるときに、状態のラベルだけを外す（7-26）
    #[test]
    fn drops_the_status_label_on_close() {
        let issue = |names: &[&str]| json!({ "labels": names.iter().map(|n| json!({ "name": n })).collect::<Vec<_>>() });
        assert_eq!(labels_on_close(&issue(&["種別:バグ", "状態:進行中", "優先:高"])), Some(vec!["種別:バグ".to_string(), "優先:高".to_string()]));
        assert_eq!(labels_on_close(&issue(&["状態:進行中"])), Some(vec![]));
        assert_eq!(labels_on_close(&issue(&["種別:バグ"])), None);
        assert_eq!(labels_on_close(&json!({})), None);
    }

    // UT-116（1.1 単体テスト仕様書）: 鍵の期限の横の文は、過ぎているか・更新できるかで変わる（7-28）
    #[test]
    fn expiry_note_follows_the_clock() {
        assert_eq!(expiry_note(100, Some(200), Some(900)), "期限の前に自動で更新します");
        assert_eq!(expiry_note(200, Some(200), Some(900)), "過ぎています。次に使ったときに自動で更新します");
        assert_eq!(expiry_note(200, Some(200), None), "過ぎています。次に使ったときに自動で更新します");
        assert!(expiry_note(900, Some(200), Some(900)).contains("lifemanager login"));
    }

    // UT-59（1.1 単体テスト仕様書）: 本文は字を変えずに送る（#308）
    #[test]
    fn keeps_the_body_as_it_is() {
        let text = "1 行目 🎉\r\n\r\n  末尾の空白  \r\n\r\n";
        assert_eq!(read_body(text.as_bytes().to_vec()).unwrap(), text);
        let mut with_bom = "\u{feff}".as_bytes().to_vec();
        with_bom.extend_from_slice("本文\n\u{feff}".as_bytes());
        assert_eq!(read_body(with_bom).unwrap(), "本文\n\u{feff}");
        assert!(read_body(vec![0x82, 0xa0]).unwrap_err().contains("1 バイト目"));
        assert!(read_body(b"ok\xff".to_vec()).unwrap_err().contains("3 バイト目"));
        assert_eq!(read_body(Vec::new()).unwrap(), "");
    }

    // UT-60: タスクのラベル（アプリで作成するときと同じ）
    #[test]
    fn adds_the_labels_the_app_adds() {
        let s = |v: &[&str]| v.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        assert_eq!(task_labels(None, &[]), s(&["種別:イシュー", "状態:未整理"]));
        assert_eq!(task_labels(Some("バグ"), &s(&["優先:高"])), s(&["種別:バグ", "優先:高", "状態:未整理"]));
        assert_eq!(task_labels(None, &s(&["種別:メモ", "状態:進行中"])), s(&["種別:メモ", "状態:進行中"]));
        assert_eq!(task_labels(None, &s(&["状態:進行中"])), s(&["種別:イシュー", "状態:進行中"]));
        assert_eq!(task_labels(None, &s(&["種別:イシュー", "見積:4時間", "見積:4時間"])), s(&["種別:イシュー", "見積:4時間", "状態:未整理"]));
    }

    // UT-61: マイルストーンは名前（閉じたものも）か番号で
    #[test]
    fn finds_the_milestone_by_title_or_number() {
        let list = vec![
            json!({ "number": 13, "title": "1.1", "state": "open" }),
            json!({ "number": 4, "title": "13", "state": "closed" }),
            json!({ "number": 2, "title": "1.0", "state": "closed" }),
        ];
        assert_eq!(find_milestone(&list, "1.1"), Ok(13));
        assert_eq!(find_milestone(&list, "1.0"), Ok(2));
        // 名前が先（「13」という名前のマイルストーンがある）
        assert_eq!(find_milestone(&list, "13"), Ok(4));
        assert_eq!(find_milestone(&list, "#2"), Ok(2));
        let err = find_milestone(&list, "2.0").unwrap_err();
        assert!(err.contains("2.0") && err.contains("1.1") && !err.contains("1.0"));
        assert!(find_milestone(&list, "99").is_err());
    }

    // UT-63: GitHub がエラーにせずに外したものを見つける
    #[test]
    fn finds_what_github_dropped() {
        let s = |v: &[&str]| v.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        let issue = json!({ "labels": [{ "name": "種別:イシュー" }], "assignees": [{ "login": "Y0zrin" }], "milestone": { "number": 3 } });
        assert!(dropped_fields(&s(&["種別:イシュー"]), &s(&["y0zrin"]), Some(3), &issue).is_empty());
        // ラベルも大文字と小文字を区別しない（GitHub はラベルの名前の大文字と小文字を区別しないので、返した名前の形が違ってもよい）
        let bug = json!({ "labels": [{ "name": "bug" }], "assignees": [], "milestone": null });
        assert!(dropped_fields(&s(&["Bug"]), &[], None, &bug).is_empty());
        assert_eq!(
            dropped_fields(&s(&["種別:イシュー", "状態:未整理"]), &s(&["y0zrin", "other"]), Some(4), &issue),
            s(&["ラベル「状態:未整理」", "担当者 other", "マイルストーン 4"])
        );
        let bare = json!({ "labels": [], "assignees": [], "milestone": null });
        assert_eq!(dropped_fields(&s(&["種別:イシュー"]), &[], None, &bare), s(&["ラベル「種別:イシュー」"]));
    }

    #[test]
    fn explains_github_errors() {
        assert!(describe_error("HTTP 404 Not Found: {\"message\":\"Not Found\"}").contains("Life Manager App"));
        assert!(describe_error("HTTP 401 Unauthorized: {}").contains("lifemanager login"));
        let e = describe_error("HTTP 422 Unprocessable Entity: {\"message\":\"Validation Failed\",\"errors\":[{\"field\":\"assignees\",\"code\":\"invalid\"}]}");
        assert!(e.contains("422") && e.contains("assignees invalid"), "{}", e);
        assert!(describe_error("通信できませんでした: timeout").starts_with("通信できませんでした"));
    }
}
