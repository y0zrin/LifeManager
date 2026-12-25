//! 本文の見えない印（日程・先行タスク・進み具合）と、見積もりのラベルを読む・書く。
//! 画面の src/lib/ganttParser.ts・estimate.ts・bodyMarks.ts と同じ決まり。
//! 同じ見本（src/lib/fixtures/marks.json）を、両方のテストで読んで、食い違わないことを確認する（UT-130）
use serde_json::{json, Value};

/// 印（<!-- key:値 -->）の値。valid に合う最初のものを返す
fn mark<'a>(body: &'a str, key: &str, valid: impl Fn(&str) -> bool) -> Option<&'a str> {
    let mut rest = body;
    while let Some(start) = rest.find("<!--") {
        rest = &rest[start + 4..];
        let end = rest.find("-->")?;
        let value = rest[..end].trim().strip_prefix(key).and_then(|v| v.strip_prefix(':'));
        if let Some(v) = value.filter(|v| valid(v)) {
            return Some(v);
        }
    }
    return None;
}

/// アプリが決まった形で読み取るコメントか（🆘・解決・引き継ぎ・作業を止めた。#567）。編集すると読めなくなるので、編集させない。
/// 画面の src/lib/comments.ts と同じ決まり（同じ見本 src/lib/fixtures/comments.json を、両方のテストで読む）
pub fn is_fixed_comment(body: &str) -> bool {
    let to = body.strip_prefix('@').and_then(|rest| rest.split_once(" さんに引き継ぎます。")).map(|(name, _)| name);
    let handover = to.is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    let branch = body.split("続きはブランチ「").skip(1).any(|rest| rest.split_once('」').is_some_and(|(name, after)| !name.is_empty() && after.starts_with("にあります。")));
    return handover || branch || body.contains("<!-- lm:");
}

fn is_date(s: &str) -> bool {
    return s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
}

fn is_dates(v: &str) -> bool {
    return v.split_once('/').is_some_and(|(a, b)| is_date(a) && is_date(b));
}

fn is_dependencies(v: &str) -> bool {
    return v.split(',').all(|p| p.strip_prefix('#').is_some_and(|n| n.strip_prefix('-').unwrap_or(n).bytes().all(|b| b.is_ascii_digit()) && n.parse::<i64>().is_ok()));
}

/// 日程（開始日, 終わりの日）。逆に書いてあれば入れ替える
pub fn dates(body: &str) -> Option<(String, String)> {
    let (a, b) = mark(body, "gantt", is_dates)?.split_once('/')?;
    return Some(if a <= b { (a.into(), b.into()) } else { (b.into(), a.into()) });
}

/// 先行タスクの番号
pub fn dependencies(body: &str) -> Vec<i64> {
    let Some(v) = mark(body, "depends", is_dependencies) else { return Vec::new() };
    return v.split(',').filter_map(|p| p.trim_start_matches('#').parse().ok()).collect();
}

/// 進み具合の決め方（checkbox: チェックの数・manual: 手で決めた % ・binary: 終わったかどうか）
pub fn progress_mode(body: &str) -> &str {
    return mark(body, "progress-mode", |v| matches!(v, "checkbox" | "manual" | "binary")).unwrap_or("checkbox");
}

/// 進み具合（0〜100）。閉じたタスクは 100
pub fn progress(body: &str, closed: bool) -> u64 {
    if closed {
        return 100;
    }
    return match progress_mode(body) {
        "manual" => mark(body, "progress", |v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0).min(100),
        "binary" => (mark(body, "progress", |v| v == "done" || v == "undone") == Some("done")) as u64 * 100,
        _ => {
            let done = body.matches("- [x]").count();
            let all = done + body.matches("- [ ]").count();
            // 画面の Math.round と同じ丸め
            if all == 0 { 0 } else { (done as f64 / all as f64 * 100.0).round() as u64 }
        }
    };
}

/// アプリが本文に書く印の行か
fn is_app_mark(line: &str) -> bool {
    let Some(inner) = line.trim_matches([' ', '\t']).strip_prefix("<!--").and_then(|l| l.strip_suffix("-->")) else { return false };
    return !inner.contains('>') && ["gantt:", "depends:", "progress-mode:", "progress:", "related:"].iter().any(|k| inner.trim_start().starts_with(k));
}

/// 本文を、人が書いた部分と、アプリの印の行に分ける
pub fn split(body: &str) -> (String, Vec<String>) {
    let (marks, text): (Vec<&str>, Vec<&str>) = body.split('\n').partition(|l| is_app_mark(l.trim_end_matches('\r')));
    return (text.join("\n").trim_end().to_string(), marks.into_iter().map(|m| m.trim_end_matches('\r').to_string()).collect());
}

/// 関連のタスクの番号（この本文に書いてあるもの。相手の本文に書いてあることもある）
pub fn related(body: &str) -> Vec<i64> {
    let Some(v) = mark(body, "related", is_dependencies) else { return Vec::new() };
    return v.split(',').filter_map(|p| p.trim_start_matches('#').parse().ok()).collect();
}

/// 人が書いた部分に、アプリの印を戻す（印は最後にまとめる）
pub fn join(text: &str, marks: &[String]) -> String {
    let text = text.trim_end();
    if marks.is_empty() {
        return text.to_string();
    }
    return format!("{}{}{}", text, if text.is_empty() { "" } else { "\n" }, marks.join("\n"));
}

/// その印を全部外す（印だけの行は、行ごと）
fn without(body: &str, key: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in body.split('\n') {
        let (mut kept, mut rest, mut found) = (String::new(), line, false);
        while let Some((start, end)) = rest.find("<!--").and_then(|s| rest[s..].find("-->").map(|e| (s, s + e + 3))) {
            let inner = rest[start + 4..end - 3].trim_start();
            let hit = inner.strip_prefix(key).is_some_and(|v| v.starts_with(':'));
            kept.push_str(&rest[..if hit { start } else { end }]);
            found |= hit;
            rest = &rest[end..];
        }
        kept.push_str(rest);
        if !found || !kept.trim().is_empty() {
            lines.push(kept);
        }
    }
    return lines.join("\n");
}

/// 印を書き換える（value が None なら消す）
pub fn set(body: &str, key: &str, value: Option<&str>) -> String {
    let (text, mut marks) = split(&without(body, key));
    if let Some(v) = value {
        marks.push(format!("<!-- {}:{} -->", key, v));
    }
    return join(&text, &marks);
}

/// 番号の並びの印の値「#3,#4」（同じ番号は 1 つにする。空なら None）
pub fn numbers(list: &[i64]) -> Option<String> {
    let mut seen: Vec<String> = Vec::new();
    for n in list {
        let one = format!("#{}", n);
        if !seen.contains(&one) {
            seen.push(one);
        }
    }
    return if seen.is_empty() { None } else { Some(seen.join(",")) };
}

/// 本文を書き直す。アプリの印は、新しい本文に同じ種類の印がなければ、今のものを残す
pub fn replace_text(current: &str, new: &str) -> String {
    let (_, old) = split(current);
    let (text, mut marks) = split(new);
    let key = |m: &str| m.trim_start_matches([' ', '\t']).trim_start_matches("<!--").trim_start().split(':').next().unwrap_or("").to_string();
    let given: Vec<String> = marks.iter().map(|m| key(m)).collect();
    marks.splice(0..0, old.into_iter().filter(|m| !given.contains(&key(m))));
    return join(&text, &marks);
}

/// 本文のチェック（- [ ]）を付ける・外す。項目は、題の始めの部分で探す
pub fn check(body: &str, item: &str, on: bool) -> Result<String, String> {
    let (from, to) = if on { ("- [ ]", "- [x]") } else { ("- [x]", "- [ ]") };
    let mut lines: Vec<String> = body.split('\n').map(String::from).collect();
    let text = |l: &str, mark: &str| l.trim_start().strip_prefix(mark).map(|t| t.trim().to_string());
    let starts = |l: &String, mark: &str| text(l, mark).is_some_and(|t| t.starts_with(item.trim()));
    let exact: Vec<usize> = (0..lines.len()).filter(|i| text(&lines[*i], from).is_some_and(|t| t == item.trim())).collect();
    let found: Vec<usize> = if exact.is_empty() { (0..lines.len()).filter(|i| starts(&lines[*i], from)).collect() } else { exact };
    return match found[..] {
        [i] => {
            lines[i] = lines[i].replacen(from, to, 1);
            Ok(lines.join("\n"))
        }
        [] if lines.iter().any(|l| starts(l, to)) => Ok(body.to_string()),
        [] => Err(format!("「{}」で始まる項目が、本文にありません", item)),
        _ => Err(format!("「{}」で始まる項目が {} つあります。1 つに決まる長さで指定してください", item, found.len())),
    };
}

/// 見積もりのラベルの頭
pub const ESTIMATE_PREFIX: &str = "見積:";

/// 見積もりのラベルを読む（「見積:3pt」「見積:2時間」）。数と単位（pt・hour・day・person_month）
pub fn estimate(label: &str) -> Option<(f64, &'static str)> {
    let rest = label.strip_prefix(ESTIMATE_PREFIX)?.trim();
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
    let (number, unit) = rest.split_at(end);
    let well_formed = number.starts_with(|c: char| c.is_ascii_digit()) && number.ends_with(|c: char| c.is_ascii_digit()) && number.matches('.').count() <= 1;
    let value = number.parse::<f64>().ok().filter(|v| well_formed && *v > 0.0)?;
    let unit = match unit.trim().to_lowercase().as_str() {
        "" | "pt" | "ポイント" | "p" => "pt",
        "時間" | "h" | "hr" | "hour" | "hours" => "hour",
        "日" | "d" | "day" | "days" | "人日" => "day",
        "人月" | "pm" => "person_month",
        _ => return None,
    };
    return Some((value, unit));
}

/// 単位の、ラベルに書く形
fn suffix(unit: &str) -> &'static str {
    return match unit {
        "hour" => "時間",
        "day" => "日",
        "person_month" => "人月",
        _ => "pt",
    };
}

/// 見積もりのラベルの名前。input は「3」（単位は unit）か「2時間」「0.5日」の形
pub fn estimate_label(input: &str, unit: &str) -> Option<String> {
    let input = input.trim().trim_start_matches(ESTIMATE_PREFIX);
    let bare = input.chars().all(|c| c.is_ascii_digit() || c == '.');
    let (value, unit) = estimate(&format!("{}{}{}", ESTIMATE_PREFIX, input, if bare { suffix(unit) } else { "" }))?;
    return Some(format!("{}{}{}", ESTIMATE_PREFIX, (value * 100.0).round() / 100.0, suffix(unit)));
}

/// 見本と比べる形（テストと、コマンドの出力で使う）
pub fn read_all(body: &str, closed: bool, labels: &[String]) -> Value {
    let dates = dates(body);
    return json!({
        "start": dates.as_ref().map(|d| &d.0),
        "due": dates.as_ref().map(|d| &d.1),
        "depends": dependencies(body),
        "progress": progress(body, closed),
        "estimate": labels.iter().find_map(|l| estimate(l)).map(|(value, unit)| json!({ "value": value, "unit": unit })),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-130（1.1 単体テスト仕様書）: 本文の印と見積もりを、画面と同じに読む（変更 23）。画面の側は src/lib/marks.test.ts
    #[test]
    fn reads_the_marks_like_the_screen_does() {
        let comments: Vec<Value> = serde_json::from_str(include_str!("../../src/lib/fixtures/comments.json")).unwrap();
        for c in &comments {
            assert_eq!(json!(is_fixed_comment(c["body"].as_str().unwrap())), c["fixed"], "{}", c["name"]);
        }
        let cases: Vec<Value> = serde_json::from_str(include_str!("../../src/lib/fixtures/marks.json")).unwrap();
        assert!(cases.len() >= 12);
        for c in cases {
            let labels: Vec<String> = serde_json::from_value(c["labels"].clone()).unwrap();
            let body = c["body"].as_str().unwrap();
            let got = read_all(body, c["closed"].as_bool().unwrap_or(false), &labels);
            let text = |v: &Value| serde_json::to_string(v).unwrap().replace(".0}", "}").replace(".0,", ",");
            assert_eq!(text(&got), text(&c["read"]), "{}", c["name"]);
            let (human, marks) = split(body);
            assert_eq!(json!([human, marks]), c["split"], "{}", c["name"]);
        }
    }

    // UT-137（1.1 単体テスト仕様書）: 本文の印を書き換えても、人が書いた部分とほかの印は変わらない（変更 23）
    #[test]
    fn rewrites_one_mark_and_keeps_the_rest() {
        let body = "作る\n\n- [ ] 跳ぶ\n<!-- メモ -->\n<!-- gantt:2026-01-01/2026-01-02 -->\n<!-- progress-mode:manual -->\n<!-- progress:10 -->";
        let new = set(body, "gantt", Some("2026-02-01/2026-02-03"));
        assert_eq!(new, "作る\n\n- [ ] 跳ぶ\n<!-- メモ -->\n<!-- progress-mode:manual -->\n<!-- progress:10 -->\n<!-- gantt:2026-02-01/2026-02-03 -->");
        assert_eq!(dates(&new), Some(("2026-02-01".into(), "2026-02-03".into())));
        // progress を消しても、progress-mode は残る
        assert_eq!(set("a\n<!-- progress-mode:manual -->\n<!-- progress:10 -->", "progress", None), "a\n<!-- progress-mode:manual -->");
        // 行の途中に書いてある印も書き換える
        assert_eq!(set("a <!--gantt:2026-01-01/2026-01-02--> b", "gantt", None), "a  b");
        assert_eq!(set("", "depends", numbers(&[3, 4, 3]).as_deref()), "<!-- depends:#3,#4 -->");
        assert_eq!(set("a", "related", None), "a");
        assert_eq!(related("a\n<!-- related:#3,#-1 -->"), [3, -1]);
    }

    #[test]
    fn keeps_the_marks_when_the_text_is_replaced() {
        let now = "前\n<!-- gantt:2026-01-01/2026-01-02 -->\n<!-- depends:#3 -->";
        assert_eq!(replace_text(now, "後\n"), "後\n<!-- gantt:2026-01-01/2026-01-02 -->\n<!-- depends:#3 -->");
        assert_eq!(replace_text(now, "後\n<!-- depends:#9 -->"), "後\n<!-- gantt:2026-01-01/2026-01-02 -->\n<!-- depends:#9 -->");
        assert_eq!(replace_text(now, ""), "<!-- gantt:2026-01-01/2026-01-02 -->\n<!-- depends:#3 -->");
    }

    #[test]
    fn checks_one_item_of_the_body() {
        let body = "- [ ] 跳ぶ\n- [ ] 跳ぶ高さ\r\n  - [x] 走る";
        assert_eq!(check(body, "跳ぶ", true).unwrap(), "- [x] 跳ぶ\n- [ ] 跳ぶ高さ\r\n  - [x] 走る");
        assert_eq!(check(body, "跳ぶ高", true).unwrap(), "- [ ] 跳ぶ\n- [x] 跳ぶ高さ\r\n  - [x] 走る");
        assert_eq!(check(body, "走る", false).unwrap(), "- [ ] 跳ぶ\n- [ ] 跳ぶ高さ\r\n  - [ ] 走る");
        assert_eq!(check(body, "走る", true).unwrap(), body);
        assert!(check(body, "跳", true).is_err() && check(body, "泳ぐ", true).is_err());
    }

    #[test]
    fn names_the_estimate_label() {
        let label = |input: &str, unit: &str| estimate_label(input, unit);
        assert_eq!(label("3", "pt").as_deref(), Some("見積:3pt"));
        assert_eq!(label("3", "hour").as_deref(), Some("見積:3時間"));
        assert_eq!(label("0.50日", "pt").as_deref(), Some("見積:0.5日"));
        assert_eq!(label("見積:2h", "pt").as_deref(), Some("見積:2時間"));
        assert_eq!((label("0", "pt"), label("多い", "pt")), (None, None));
    }
}
