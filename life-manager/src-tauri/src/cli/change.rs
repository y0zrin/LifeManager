//! タスクの変更（ラベル・日程・先行など）を、オプションから組み立てる。issue create と issue edit で使う
use super::spec::{many, number_of, one, usage, Args, Fail, Opt};
use crate::marks;

pub const TYPES: [&str; 4] = ["イシュー", "バグ", "メモ", "ルーチン"];
pub const PRIORITIES: [&str; 3] = ["高", "中", "低"];
/// ボードの区画の、はじめの状態（画面の DEFAULT_COLUMNS と同じ）
pub const STATUSES: [&str; 8] = ["未整理", "未着手", "進行中", "ブロック", "チェック待ち", "動作確認", "完了承認待ち", "いつか"];

pub const TYPE: Opt = one("--type", "種別", "種別（イシュー・バグ・メモ・ルーチン）");
pub const STATUS: Opt = one("--status", "状態", "状態（未整理・未着手・進行中・ブロック・チェック待ち・動作確認・完了承認待ち・いつか。ボードで追加した状態も使える。none で外す）");
pub const PRIORITY: Opt = one("--priority", "高|中|低", "優先度（none で外す）");
pub const SECTION: Opt = one("--section", "セクション", "セクション（プログラマー など。none で外す）");
pub const ESTIMATE: Opt = one("--estimate", "見積もり", "見積もり（3 ならリポジトリで決めた単位、2時間・0.5日・3pt のように単位も付けられる。none で外す）");
pub const MILESTONE: Opt = one("--milestone", "名前か番号", "マイルストーン（none で外す）");
pub const START: Opt = one("--start", "YYYY-MM-DD", "日程の始まり（終わりが決まっていなければ、同じ日になる。none で日程を外す）");
pub const DUE: Opt = one("--due", "YYYY-MM-DD", "日程の終わり（始まりが決まっていなければ、同じ日になる。none で日程を外す）");
pub const DEPENDS: Opt = many("--depends", "番号", "先行タスク（全部を書き直す。none で外す）");
pub const RELATED: Opt = many("--related", "番号", "関連のタスク（全部を書き直す。none で外す）");
pub const PROGRESS: Opt = one("--progress", "0〜100|done|undone|checkbox", "進み具合（checkbox は、本文のチェックの数から計算する）");
pub const PARENT: Opt = one("--parent", "番号", "親のタスク（none で外す）");

/// ラベルの並びで、頭が同じものを 1 つに付け替える（value が None なら外す）
fn swap_label(labels: &mut Vec<String>, prefixes: &[&str], value: Option<String>) {
    labels.retain(|l| !prefixes.iter().any(|p| l.starts_with(p)));
    labels.extend(value.map(|v| format!("{}{}", prefixes[0], v)));
}

/// 「none」なら Some(None)、値があれば Some(Some(値))、オプションがなければ None。頭（種別: など）が付いていれば外す
fn choice(args: &Args, name: &str, prefix: &str) -> Option<Option<String>> {
    args.get(name).map(|v| if v == "none" { None } else { Some(v.strip_prefix(prefix).unwrap_or(&v).to_string()) })
}

/// ラベルを、オプションのとおりに変える。unit は、見積もりに単位がないときの単位
pub fn labels(args: &Args, current: &[String], unit: &str) -> Result<Vec<String>, Fail> {
    let mut out = current.to_vec();
    if let Some(v) = choice(args, "--type", "種別:") {
        match v {
            Some(v) if TYPES.contains(&v.as_str()) => swap_label(&mut out, &["種別:"], Some(v)),
            v => return usage(format!("--type は {} のどれかです（{} は使えません）", TYPES.join("・"), v.unwrap_or("none".into()))),
        }
    }
    if let Some(v) = choice(args, "--priority", "優先:") {
        if let Some(p) = v.as_ref().filter(|p| !PRIORITIES.contains(&p.as_str())) {
            return usage(format!("--priority は 高・中・低・none のどれかです（{} は使えません）", p));
        }
        swap_label(&mut out, &["優先:"], v);
    }
    if let Some(v) = choice(args, "--status", "状態:") {
        swap_label(&mut out, &["状態:"], v);
    }
    if let Some(v) = choice(args, "--section", "セクション:") {
        swap_label(&mut out, &["セクション:", "分野:"], v);
    }
    if let Some(v) = args.get("--estimate") {
        out.retain(|l| !l.starts_with(marks::ESTIMATE_PREFIX));
        if v != "none" {
            match marks::estimate_label(&v, unit) {
                Some(l) => out.push(l),
                None => return usage(format!("--estimate は、3・2時間・0.5日・1人月・3pt のような形で指定してください（{} は使えません）", v)),
            }
        }
    }
    for l in args.all("--remove-label") {
        if !out.contains(&l) {
            return Err(format!("ラベル「{}」は付いていません", l).into());
        }
        out.retain(|x| *x != l);
    }
    for l in args.all("--add-label") {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    Ok(out)
}

/// 番号の並びのオプション（--depends 3 --depends 4 でも、--depends 3,4 でもよい）。none なら空の並び
fn numbers(args: &Args, name: &str) -> Result<Option<Vec<i64>>, Fail> {
    let given = args.all(name);
    if given.is_empty() {
        return Ok(None);
    }
    if given == ["none"] {
        return Ok(Some(Vec::new()));
    }
    given.iter().flat_map(|v| v.split(',')).map(|v| number_of(v.trim())).collect::<Result<Vec<_>, _>>().map(Some)
}

pub fn date(name: &str, value: &str) -> Result<String, Fail> {
    match chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        Ok(d) if value.len() == 10 => Ok(d.format("%Y-%m-%d").to_string()),
        _ => usage(format!("{} は YYYY-MM-DD の形の日付で指定してください（{} は使えません）", name, value)),
    }
}

/// 本文を、オプションのとおりに変える。text は、書き直す本文（なければ今のまま）
pub fn body(args: &Args, current: &str, text: Option<String>, own: Option<i64>) -> Result<String, Fail> {
    let mut out = match text {
        Some(t) => marks::replace_text(current, &t),
        None => current.to_string(),
    };
    let (start, due) = (args.get("--start"), args.get("--due"));
    if start.as_deref() == Some("none") || due.as_deref() == Some("none") {
        if [&start, &due].into_iter().flatten().any(|v| v != "none") {
            return usage("日程は、始まりと終わりの両方が必要です。外すときは --due none だけを指定してください");
        }
        out = marks::set(&out, "gantt", None);
    } else if start.is_some() || due.is_some() {
        let start = start.map(|v| date("--start", &v)).transpose()?;
        let due = due.map(|v| date("--due", &v)).transpose()?;
        // 片方だけなら、もう片方は今の日程のまま。日程がなければ同じ日にする
        let now = marks::dates(&out);
        let from = start.clone().or(now.as_ref().map(|d| d.0.clone())).or(due.clone()).unwrap_or_default();
        let to = due.or(now.map(|d| d.1)).or(start).unwrap_or_default();
        if from > to {
            return usage(format!("日程の始まり（{}）が、終わり（{}）より後になっています", from, to));
        }
        out = marks::set(&out, "gantt", Some(&format!("{}/{}", from, to)));
    }
    for (name, key) in [("--depends", "depends"), ("--related", "related")] {
        if let Some(list) = numbers(args, name)? {
            if own.is_some_and(|n| list.contains(&n)) {
                return usage(format!("{} に、そのタスク自身の番号は指定できません", name));
            }
            out = marks::set(&out, key, marks::numbers(&list).as_deref());
        }
    }
    if let Some(p) = args.get("--progress") {
        let (mode, value) = match p.as_str() {
            "checkbox" => (None, None),
            "done" | "undone" => (Some("binary"), Some(p.clone())),
            n => match n.trim_end_matches('%').parse::<u8>() {
                Ok(n) if n <= 100 => (Some("manual"), Some(n.to_string())),
                _ => return usage(format!("--progress は 0〜100 の数か、done・undone・checkbox です（{} は使えません）", p)),
            },
        };
        out = marks::set(&out, "progress-mode", mode);
        out = marks::set(&out, "progress", value.as_deref());
    }
    Ok(out)
}

/// 担当者を、オプションのとおりに変える（--assignee は全部を書き直す）。変えないときは None。me は @me の名前
pub fn assignees(args: &Args, current: &[String], me: &str) -> Option<Vec<String>> {
    let named = |name: &str| -> Vec<String> { args.all(name).into_iter().map(|a| if a == "@me" { me.to_string() } else { a }).collect() };
    let (set, add, remove) = (named("--assignee"), named("--add-assignee"), named("--remove-assignee"));
    if set.is_empty() && add.is_empty() && remove.is_empty() {
        return None;
    }
    let mut out: Vec<String> = if set.is_empty() { current.to_vec() } else { set.into_iter().filter(|a| a != "none").collect() };
    out.retain(|a| !remove.iter().any(|r| r.eq_ignore_ascii_case(a)));
    for a in add {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&a)) {
            out.push(a);
        }
    }
    Some(out)
}

/// リポジトリにない、アプリも使わないラベル（打ち間違いで新しいラベルを作らないように、送る前に止める）。
/// GitHub は、知らないラベルを付けると新しく作る
pub fn unknown_labels(wanted: &[String], existing: &[String], columns: &[String]) -> Vec<String> {
    let known = |l: &str| {
        let is = |prefix: &str, values: &[&str]| l.strip_prefix(prefix).is_some_and(|v| values.contains(&v));
        existing.iter().any(|e| e.eq_ignore_ascii_case(l))
            || columns.iter().any(|c| c == l)
            || is("種別:", &TYPES)
            || is("優先:", &PRIORITIES)
            || is("状態:", &STATUSES)
            || crate::DEFAULT_LABELS.iter().any(|(name, _, _)| *name == l)
            || marks::estimate(l).is_some()
    };
    wanted.iter().filter(|l| !known(l)).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::spec::{parse, Danger, Parsed, Reply, Spec, REPO};

    fn args(list: &[&str]) -> Args {
        const T: Spec = Spec {
            name: "x",
            words: &[],
            about: "",
            opts: &[
                REPO, TYPE, STATUS, PRIORITY, SECTION, ESTIMATE, START, DUE, DEPENDS, RELATED, PROGRESS,
                many("--add-label", "", ""), many("--remove-label", "", ""), many("--assignee", "", ""), many("--add-assignee", "", ""), many("--remove-assignee", "", ""),
            ],
            danger: Danger::Write,
            covers: &[],
            run: |_| Box::pin(async { Ok(Reply::default()) }),
        };
        let argv: Vec<String> = ["x", "--repo", "o/r"].iter().chain(list).map(|s| s.to_string()).collect();
        match parse(&[&T], &argv) {
            Ok(Parsed::Run(_, a, _)) => a,
            other => panic!("{:?}", other),
        }
    }

    fn v(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    // UT-138（1.1 単体テスト仕様書）: ラベル・日程・担当者を、オプションのとおりに変える（変更 23）
    #[test]
    fn swaps_only_the_labels_that_were_asked() {
        let now = v(&["種別:イシュー", "状態:未整理", "分野:仕事", "見積:3pt", "ui"]);
        let got = labels(&args(&["--type", "バグ", "--status", "状態:進行中", "--section", "デザイナー", "--estimate", "2"]), &now, "hour").unwrap();
        assert_eq!(got, v(&["ui", "種別:バグ", "状態:進行中", "セクション:デザイナー", "見積:2時間"]));
        assert_eq!(labels(&args(&["--status", "none", "--estimate", "none", "--add-label", "a", "--remove-label", "ui"]), &now, "pt").unwrap(), v(&["種別:イシュー", "分野:仕事", "a"]));
        assert_eq!(labels(&args(&[]), &now, "pt").unwrap(), now);
        for wrong in [["--type", "機能"], ["--type", "none"], ["--priority", "最高"], ["--estimate", "多い"], ["--remove-label", "x"]] {
            assert!(labels(&args(&wrong), &now, "pt").is_err(), "{:?}", wrong);
        }
    }

    #[test]
    fn changes_the_dates_and_the_order() {
        let now = "作る\n<!-- gantt:2026-01-05/2026-01-09 -->";
        let set = |list: &[&str]| body(&args(list), now, None, Some(7));
        assert_eq!(set(&["--due", "2026-01-20"]).unwrap(), "作る\n<!-- gantt:2026-01-05/2026-01-20 -->");
        assert_eq!(set(&["--due", "none"]).unwrap(), "作る");
        assert_eq!(set(&["--depends", "3,4", "--depends", "#5"]).unwrap(), format!("{}\n<!-- depends:#3,#4,#5 -->", now));
        assert_eq!(set(&["--progress", "40%"]).unwrap(), format!("{}\n<!-- progress-mode:manual -->\n<!-- progress:40 -->", now));
        assert_eq!(set(&["--progress", "done"]).unwrap(), format!("{}\n<!-- progress-mode:binary -->\n<!-- progress:done -->", now));
        assert_eq!(set(&["--progress", "checkbox"]).unwrap(), now);
        // 日程がなければ、片方だけで同じ日
        assert_eq!(body(&args(&["--start", "2026-02-01"]), "", None, None).unwrap(), "<!-- gantt:2026-02-01/2026-02-01 -->");
        assert_eq!(body(&args(&[]), now, Some("直す\n".into()), None).unwrap(), "直す\n<!-- gantt:2026-01-05/2026-01-09 -->");
        for wrong in [&["--due", "2026-01-01"][..], &["--due", "2026-02-30"], &["--due", "1/2"], &["--start", "none", "--due", "2026-01-20"], &["--depends", "7"], &["--depends", "x"], &["--progress", "101"]] {
            assert!(set(wrong).is_err(), "{:?}", wrong);
        }
    }

    #[test]
    fn changes_the_assignees() {
        let now = v(&["a", "b"]);
        let set = |list: &[&str]| assignees(&args(list), &now, "me");
        assert_eq!(set(&[]), None);
        assert_eq!(set(&["--assignee", "@me"]), Some(v(&["me"])));
        assert_eq!(set(&["--assignee", "none"]), Some(vec![]));
        assert_eq!(set(&["--add-assignee", "B", "--add-assignee", "c", "--remove-assignee", "A"]), Some(v(&["b", "c"])));
    }

    #[test]
    fn stops_labels_nobody_made() {
        let wanted = v(&["種別:バグ", "状態:進行中", "状態:相談中", "見積:2時間", "セクション:プログラマー", "セクション:音", "UI", "typo"]);
        assert_eq!(unknown_labels(&wanted, &v(&["ui"]), &v(&["状態:相談中"])), v(&["セクション:音", "typo"]));
    }
}
