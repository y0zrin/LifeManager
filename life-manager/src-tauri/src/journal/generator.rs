use crate::github::client::{is_network_error, GitHubClient};
use serde_json::Value;

// 日次ジャーナルを生成してGitHubにアップロードする

/// 日本語の曜日文字列を返す
fn weekday_jp(date: &chrono::NaiveDate) -> &'static str {
    use chrono::Datelike;
    match date.weekday() {
        chrono::Weekday::Mon => "月",
        chrono::Weekday::Tue => "火",
        chrono::Weekday::Wed => "水",
        chrono::Weekday::Thu => "木",
        chrono::Weekday::Fri => "金",
        chrono::Weekday::Sat => "土",
        chrono::Weekday::Sun => "日",
    }
}

/// GitHub の時刻（UTC の ISO 8601）が、tz の時刻帯でその日のものか。
/// 日誌の日付は、この PC の時刻で区切る（UTC の日付で切ると、日本時間の 0:00〜8:59 のことが前の日になり、
/// 前の日の日誌は 23:59 に作り終わっているので、どちらの日誌にも出なくなる）
pub fn on_day<Tz: chrono::TimeZone>(iso: &str, day: chrono::NaiveDate, tz: &Tz) -> bool {
    return chrono::DateTime::parse_from_rfc3339(iso)
        .map(|t| t.with_timezone(tz).date_naive() == day)
        .unwrap_or(false);
}

/// GitHub に「この時刻より後に変わった Issue」を聞くときの時刻。どの時刻帯のその日の 0:00 よりも前になるよう、
/// UTC の前の日の 0:00 にする（多めに読み、on_day で選ぶ）
fn since_for(day: chrono::NaiveDate) -> String {
    let prev = day.pred_opt().unwrap_or(day);
    return format!("{}T00:00:00Z", prev.format("%Y-%m-%d"));
}

/// 指定日のジャーナルMarkdownを生成しGitHubにアップロードする
pub async fn generate_journal(
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    date: &str,
) -> Result<String, String> {
    let parsed_date = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|e| format!("日付パースエラー: {}", e))?;

    // その日（この PC の時刻帯）のものを選ぶ。since で読む量をしぼり、on_day で選ぶ
    let tz = chrono::Local;
    let since = since_for(parsed_date);

    // その日にクローズされたIssue（since以降に更新されたclosedのみ）と、その日に作られたIssue（メモと数）
    let closed_json = client.list_issues_since(owner, repo, "closed", &since).await?;
    let closed_issues: Vec<Value> = serde_json::from_str(&closed_json).map_err(|e| format!("JSONパースエラー: {}", e))?;
    let all_json = client.list_issues_since(owner, repo, "all", &since).await?;
    let all_issues: Vec<Value> = serde_json::from_str(&all_json).map_err(|e| format!("JSONパースエラー: {}", e))?;
    let day = pick_day(&closed_issues, &all_issues, parsed_date, &tz);

    // 進行中のIssue数（状態:進行中ラベル付きでopenのもの）
    // ※進行中カウントは現在の状態なのでsinceフィルタ不要だが、全件取得を避けるため
    //   ラベルフィルタで取得量を削減
    let in_progress_json = client.list_issues_by_label(owner, repo, "open", "状態:進行中").await?;
    let in_progress_issues: Vec<Value> = serde_json::from_str(&in_progress_json).map_err(|e| format!("JSONパースエラー: {}", e))?;

    // 既存ジャーナルの「## ノート」セクションを保持（完了の上に配置）。上書きに使う sha もここで取る。
    // 「ない」以外の理由で読めないときは書かずに止める（ノートを消したり、sha なしで書いて 422 になったりしないように）
    let path = format!("journal/{}.md", date);
    let existing = match client.get_contents(owner, repo, &path).await {
        Ok((content, sha)) => Some((content, sha)),
        Err(e) if e.starts_with("HTTP 404") => None,
        Err(e) => return Err(e),
    };
    let existing_notes = existing.as_ref().and_then(|(content, _)| extract_notes_section(content));
    let md = render_journal(parsed_date, &day.completed, &day.memos, day.created, in_progress_issues.len(), existing_notes.as_deref());

    // GitHub Contents APIでアップロード
    let commit_message = format!("{}の日次ログを生成", date);

    let sha = existing.map(|(_, sha)| sha);
    client
        .put_contents(owner, repo, &path, &md, &commit_message, sha)
        .await?;

    return Ok(md);
}

/// その日の日誌に入れるもの
pub struct DayItems<'a> {
    /// その日に閉じた Issue
    pub completed: Vec<&'a Value>,
    /// その日に作った「種別:メモ」
    pub memos: Vec<&'a Value>,
    /// その日に作った Issue の数
    pub created: usize,
}

/// その日（tz の時刻帯）のものを選ぶ。closed は閉じた Issue、all はすべての Issue（GitHub もローカルも同じ選び方。4-5 #160）
pub fn pick_day<'a, Tz: chrono::TimeZone>(closed: &'a [Value], all: &'a [Value], day: chrono::NaiveDate, tz: &Tz) -> DayItems<'a> {
    let created_on_day = |issue: &Value| issue["created_at"].as_str().map(|s| on_day(s, day, tz)).unwrap_or(false);
    let completed = closed
        .iter()
        .filter(|issue| issue["closed_at"].as_str().map(|s| on_day(s, day, tz)).unwrap_or(false))
        .collect();
    let memos = all
        .iter()
        .filter(|issue| created_on_day(issue))
        .filter(|issue| {
            issue["labels"]
                .as_array()
                .map(|labels| labels.iter().any(|l| l["name"].as_str() == Some("種別:メモ")))
                .unwrap_or(false)
        })
        .collect();
    let created = all.iter().filter(|issue| created_on_day(issue)).count();
    return DayItems { completed, memos, created };
}

/// 日誌を書き出すときの、初めのファイル名（「日誌_2026-10-02.md」。日付の数字と「-」だけを使う。4-6 #154）
pub fn export_file_name(date: &str) -> String {
    let date: String = date.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect();
    return format!("日誌_{}.md", date);
}

/// 日誌の Markdown（1.0 と同じ形）。notes があれば「## ノート」を完了の上に置く（GitHub もローカルも使う。4-5 #160）
pub fn render_journal(day: chrono::NaiveDate, completed: &[&Value], memos: &[&Value], created: usize, in_progress: usize, notes: Option<&str>) -> String {
    let weekday = weekday_jp(&day);
    let mut md = format!("# {} ({})\n\n", day.format("%Y-%m-%d"), weekday);
    if let Some(notes) = notes {
        md.push_str("## ノート\n");
        md.push_str(notes);
        if !notes.ends_with('\n') {
            md.push('\n');
        }
        md.push('\n');
    }

    // 完了セクション
    md.push_str("## 完了\n");
    if completed.is_empty() {
        md.push_str("- なし\n");
    } else {
        for issue in completed {
            let number = issue["number"].as_u64().unwrap_or(0);
            let title = issue["title"].as_str().unwrap_or("");
            // セクションのラベル（前の「分野:」も）を添える
            let area = issue["labels"]
                .as_array()
                .and_then(|labels| {
                    labels.iter().find_map(|l| {
                        let name = l["name"].as_str().unwrap_or("");
                        if name.starts_with("セクション:") || name.starts_with("分野:") {
                            return Some(name.to_string());
                        }
                        return None;
                    })
                })
                .unwrap_or_default();
            if area.is_empty() {
                md.push_str(&format!("- [#{}] {}\n", number, title));
            } else {
                md.push_str(&format!("- [#{}] {} ({})\n", number, title, area));
            }
        }
    }

    // メモセクション
    md.push_str("\n## メモ\n");
    if memos.is_empty() {
        md.push_str("- なし\n");
    } else {
        for issue in memos {
            let number = issue["number"].as_u64().unwrap_or(0);
            let title = issue["title"].as_str().unwrap_or("");
            md.push_str(&format!("- [#{}] {}\n", number, title));
        }
    }

    // 統計セクション
    md.push_str("\n## 統計\n");
    md.push_str(&format!("- 完了: {}\n", completed.len()));
    md.push_str(&format!("- 作成: {}\n", created));
    md.push_str(&format!("- 進行中: {}\n", in_progress));
    return md;
}

/// Markdownから「## ノート」セクションの本文を抽出する
fn extract_notes_section(md: &str) -> Option<String> {
    let marker = "## ノート\n";
    if let Some(start) = md.find(marker) {
        let body_start = start + marker.len();
        // 次の「## 」見出しまで、またはファイル末尾まで
        let rest = &md[body_start..];
        let end = rest.find("\n## ").map(|i| i).unwrap_or(rest.len());
        let notes = rest[..end].trim_end();
        if notes.is_empty() {
            return None;
        }
        return Some(notes.to_string());
    }
    return None;
}

/// ノートの本文（なければ空）
pub fn notes_of(md: &str) -> String {
    extract_notes_section(md).unwrap_or_default()
}

/// ジャーナルの「## ノート」を notes に置き換えた Markdown（ノートはタイトル直後・完了の上に置く）
pub fn replace_notes(existing_content: &str, notes: &str) -> String {
    // 既存のノートセクションを除去
    let stripped = if let Some(start) = existing_content.find("## ノート\n") {
        let before = &existing_content[..start];
        let after_marker = start + "## ノート\n".len();
        let rest = &existing_content[after_marker..];
        let next_section = rest.find("\n## ").map(|i| after_marker + i);
        match next_section {
            Some(pos) => format!("{}{}", before.trim_end(), &existing_content[pos..]),
            None => before.trim_end().to_string(),
        }
    } else {
        existing_content.trim_end().to_string()
    };

    // ノートセクションをタイトル直後・完了の上に挿入
    let notes_trimmed = notes.trim();
    let md = if !notes_trimmed.is_empty() {
        // 最初の「## 」見出し（完了など）の直前にノートを挿入
        if let Some(first_section) = stripped.find("\n## ") {
            let before = stripped[..first_section].trim_end();
            let after = &stripped[first_section..];
            format!("{}\n\n## ノート\n{}\n{}", before, notes_trimmed, after)
        } else {
            // セクションが無い場合は末尾に追加
            format!("{}\n\n## ノート\n{}\n", stripped, notes_trimmed)
        }
    } else {
        format!("{}\n", stripped)
    };
    md
}

/// ジャーナルのノートセクションのみを更新してGitHubにアップロードする
pub async fn save_journal_notes(
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    date: &str,
    notes: &str,
) -> Result<String, String> {
    let path = format!("journal/{}.md", date);

    // 既存ジャーナルを取得（つながらないときは、そのことが分かるエラーのまま返す）
    let (existing_content, sha) = client.get_contents(owner, repo, &path).await.map_err(|e| {
        if is_network_error(&e) {
            e
        } else {
            format!("{}のジャーナルが見つかりません。先に生成してください。", date)
        }
    })?;
    let md = replace_notes(&existing_content, notes);

    let commit_message = format!("{}のノートを更新", date);
    client
        .put_contents(owner, repo, &path, &md, &commit_message, Some(sha))
        .await?;

    return Ok(md);
}

/// 人のノート（GitHub は journal/日付/ログイン名.md、ローカルは journal/日付/人.md。4-43 #340）
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PersonNotes {
    /// 書いた人（GitHub はログイン名。ローカルは使う人の名前）
    pub person: String,
    /// ノートの文（前後の空白を除いたもの）
    pub body: String,
}

/// GitHub のログイン名の形か（英数字と「-」「_」で 39 字まで。ファイルのパスに使うので、ほかの形は断る）
pub fn is_login(name: &str) -> bool {
    return !name.is_empty() && name.len() <= 39 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
}

/// 人のノートのファイル（journal/日付/ログイン名.md）
pub fn person_notes_path(date: &str, person: &str) -> Result<String, String> {
    if crate::offline::journal_date_of(&format!("{}.md", date)).is_none() {
        return Err(format!("日付の形が違います: {}", date));
    }
    if !is_login(person) {
        return Err(format!("ログイン名の形が違います: {}", person));
    }
    return Ok(format!("journal/{}/{}.md", date, person));
}

/// ノートの文をそろえる（CRLF を LF にし、前後の空白を除く）
pub fn tidy_notes(text: &str) -> String {
    return text.replace("\r\n", "\n").trim().to_string();
}

/// その日の、人のノートを全部読む（ログイン名の順。空のファイルは除く。フォルダがなければ空）
pub async fn list_person_notes(client: &GitHubClient, owner: &str, repo: &str, date: &str) -> Result<Vec<PersonNotes>, String> {
    person_notes_path(date, "x")?;
    let dir = format!("journal/{}", date);
    let mut names = client.list_directory(owner, repo, &dir).await?;
    // 書いた直後は、フォルダの一覧にまだ入っていないことがある
    names.extend(crate::github::recent::written_in(owner, repo, &dir));
    names.sort();
    names.dedup();
    let mut notes = Vec::new();
    for name in names {
        let Some(person) = name.strip_suffix(".md").filter(|p| is_login(p)) else { continue };
        let content = match client.get_contents(owner, repo, &format!("{}/{}", dir, name)).await {
            Ok((content, _)) => content,
            // 読むあいだに消えたものは飛ばす
            Err(e) if e.starts_with("HTTP 404") => continue,
            Err(e) => return Err(e),
        };
        let body = tidy_notes(&content);
        if !body.is_empty() {
            notes.push(PersonNotes { person: person.to_string(), body });
        }
    }
    return Ok(notes);
}

/// 人のノートを書く（その人のファイルだけ）。空なら、ファイルを空にする
/// （消すと、すぐあとに読み直したとき GitHub が消す前の中身を返すことがあり、ノートが戻って見えるため）。
/// 書いたノート（そろえたもの）を返す
pub async fn save_person_notes(client: &GitHubClient, owner: &str, repo: &str, date: &str, person: &str, notes: &str) -> Result<String, String> {
    let path = person_notes_path(date, person)?;
    let body = tidy_notes(notes);
    let existing = match client.get_contents(owner, repo, &path).await {
        Ok((content, sha)) => Some((content, sha)),
        Err(e) if e.starts_with("HTTP 404") => None,
        Err(e) => return Err(e),
    };
    let same = match &existing {
        Some((content, _)) => tidy_notes(content) == body,
        None => body.is_empty(),
    };
    if same {
        return Ok(body);
    }
    let content = if body.is_empty() { String::new() } else { format!("{}\n", body) };
    let message = format!("{}の{}のノートを更新", date, person);
    client.put_contents(owner, repo, &path, &content, &message, existing.map(|(_, sha)| sha)).await?;
    return Ok(body);
}

#[cfg(test)]
mod tests {
    use super::*;

    // 4-43 #340: 人のノートのファイルは、日付とログイン名の形のときだけ
    #[test]
    fn person_notes_live_in_a_file_per_login() {
        assert_eq!(person_notes_path("2026-12-16", "suzuki-hana").unwrap(), "journal/2026-12-16/suzuki-hana.md");
        assert!(person_notes_path("2026-12-16", "../x").is_err());
        assert!(person_notes_path("2026-12-16", "山中").is_err());
        assert!(person_notes_path("2026-12-16", "").is_err());
        assert!(person_notes_path("2026-12-16", &"a".repeat(40)).is_err());
        assert!(person_notes_path("../2026-12-16", "taro").is_err());
        assert_eq!(tidy_notes("  電車で\r\n考えた\n\n"), "電車で\n考えた");
    }

    #[test]
    fn days_are_cut_by_the_local_time_zone() {
        let jst = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
        // 日本時間の 10/2 0:30（UTC では 10/1）は 10/2 の日誌に入る
        assert!(on_day("2026-10-01T15:30:00Z", day, &jst));
        // 日本時間の 10/2 23:59 も 10/2
        assert!(on_day("2026-10-02T14:59:00Z", day, &jst));
        // 日本時間の 10/3 0:00 は入らない。10/1 23:59 も入らない
        assert!(!on_day("2026-10-02T15:00:00Z", day, &jst));
        assert!(!on_day("2026-10-01T14:59:00Z", day, &jst));
        // 読めない時刻は入れない
        assert!(!on_day("2026-10-02", day, &jst));
        // UTC の時刻帯なら、今までどおりの区切り
        assert!(on_day("2026-10-02T00:00:00Z", day, &chrono::Utc));
        assert!(!on_day("2026-10-01T23:59:59Z", day, &chrono::Utc));
    }

    #[test]
    fn since_reads_from_the_day_before_in_utc() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        // 日本時間の 10/1 0:00 は UTC の 9/30 15:00。それより前から読む
        assert_eq!(since_for(day), "2026-09-30T00:00:00Z");
    }

    // UT-18: 1.0 の generate_journal と同じ形の Markdown（題・ノート・完了・メモ・統計）
    #[test]
    fn journal_is_rendered_in_the_same_form_as_before() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
        let done = serde_json::json!({ "number": 3, "title": "ジャンプ", "labels": [{ "name": "セクション:プログラマー" }] });
        let done2 = serde_json::json!({ "number": 4, "title": "敵", "labels": [] });
        let memo = serde_json::json!({ "number": 7, "title": "効果音を探す" });
        let md = render_journal(day, &[&done, &done2], &[&memo], 2, 1, Some("電車で考えた"));
        assert_eq!(
            md,
            "# 2026-10-02 (金)\n\n## ノート\n電車で考えた\n\n## 完了\n- [#3] ジャンプ (セクション:プログラマー)\n- [#4] 敵\n\n## メモ\n- [#7] 効果音を探す\n\n## 統計\n- 完了: 2\n- 作成: 2\n- 進行中: 1\n"
        );
        assert_eq!(render_journal(day, &[], &[], 0, 0, None), "# 2026-10-02 (金)\n\n## 完了\n- なし\n\n## メモ\n- なし\n\n## 統計\n- 完了: 0\n- 作成: 0\n- 進行中: 0\n");
    }

    // pick_day: その日（tz）に閉じたもの・作ったメモ・作った数
    #[test]
    fn day_items_are_picked_by_the_local_time_zone() {
        let jst = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
        let closed = vec![
            serde_json::json!({ "number": 1, "closed_at": "2026-10-01T15:30:00Z" }),
            serde_json::json!({ "number": 2, "closed_at": "2026-10-01T14:59:00Z" }),
        ];
        let all = vec![
            serde_json::json!({ "number": 5, "created_at": "2026-10-02T01:00:00Z", "labels": [{ "name": "種別:メモ" }] }),
            serde_json::json!({ "number": 6, "created_at": "2026-10-02T02:00:00Z", "labels": [{ "name": "種別:イシュー" }] }),
            serde_json::json!({ "number": 8, "created_at": "2026-10-02T15:00:00Z", "labels": [{ "name": "種別:メモ" }] }),
        ];
        let picked = pick_day(&closed, &all, day, &jst);
        assert_eq!(picked.completed.iter().map(|i| i["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![1]);
        assert_eq!(picked.memos.iter().map(|i| i["number"].as_i64().unwrap()).collect::<Vec<_>>(), vec![5]);
        assert_eq!(picked.created, 2);
    }

    #[test]
    fn notes_are_placed_above_the_first_section() {
        let md = "# 2026-09-27 (日)\n\n## 完了\n- なし\n";
        let with_notes = replace_notes(md, "電車で考えた");
        assert_eq!(with_notes, "# 2026-09-27 (日)\n\n## ノート\n電車で考えた\n\n## 完了\n- なし");
        assert_eq!(notes_of(&with_notes), "電車で考えた");
        assert_eq!(replace_notes(&with_notes, "書き直した"), "# 2026-09-27 (日)\n\n## ノート\n書き直した\n\n## 完了\n- なし");
    }
}
