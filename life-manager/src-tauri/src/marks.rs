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
}
