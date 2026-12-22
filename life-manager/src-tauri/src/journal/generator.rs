use crate::github::client::{is_network_error, GitHubClient};

// 日誌（4-45 #345 から、人ごとのノートのファイル journal/日付/ログイン名.md だけ。チーム全体の journal/日付.md は作らない）。
// 1.1 より前の journal/日付.md の「## ノート」に書く処理は、前の版で送信待ちに並んだものを送るために残す

/// 日誌を書き出すときの、初めのファイル名（「日誌_2026-10-02.md」。日付の数字と「-」だけを使う。4-6 #154）
pub fn export_file_name(date: &str) -> String {
    let date: String = date.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect();
    return format!("日誌_{}.md", date);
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

/// 日誌を書いた日と人（日誌のカレンダーの 📓。4-45 #345）。ローカルの人は、使う人の名前
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct JournalDay {
    pub date: String,
    pub person: String,
}

/// 日誌のフォルダの中の道筋（「2026-12-16/taro.md」）から、日付と人。ほかの形なら None
pub fn journal_day_of(rel: &str) -> Option<JournalDay> {
    let (date, name) = rel.split_once('/')?;
    let person = name.strip_suffix(".md")?;
    let date = crate::offline::journal_date_of(&format!("{}.md", date))?;
    is_login(person).then(|| JournalDay { date, person: person.to_string() })
}

/// 日誌を書いた日と人（journal/日付/ログイン名.md のうち空でないもの。git の木を読んで、1 回で全部の日を調べる）。
/// 書いたばかりのノートは、木にまだ入っていないことがあるので、覚えている書き込みで直す
pub async fn list_journal_days(client: &GitHubClient, owner: &str, repo: &str) -> Result<Vec<JournalDay>, String> {
    let files = client.list_tree(owner, repo, "journal").await?;
    return Ok(days_from(&files, crate::github::recent::written_under(owner, repo, "journal")));
}

/// 木のファイル（道筋と大きさ）のうち空でないものの日と人に、書いたばかりのノート（道筋と内容）を重ねる。空にしたノートは外す
fn days_from(files: &[(String, u64)], written: Vec<(String, String)>) -> Vec<JournalDay> {
    let mut days: std::collections::BTreeSet<JournalDay> = files.iter().filter(|(_, size)| *size > 0).filter_map(|(path, _)| journal_day_of(path)).collect();
    for (path, content) in written {
        if let Some(day) = journal_day_of(&path) {
            if tidy_notes(&content).is_empty() {
                days.remove(&day);
            } else {
                days.insert(day);
            }
        }
    }
    return days.into_iter().collect();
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

    // UT-74 の一部（4-45 #345）: 日誌を書いた日と人は、journal/日付/ログイン名.md の形のものだけ。大きさ 0 のファイルは入れない。
    // 書いたばかりのノートは足し、空にしたノートは外す
    #[test]
    fn journal_days_come_from_files_per_login() {
        let day = |date: &str, person: &str| JournalDay { date: date.into(), person: person.into() };
        let files = vec![("2026-12-15/taro.md".to_string(), 10), ("2026-12-16/hana.md".to_string(), 0), ("2026-12-16/taro.md".to_string(), 8), ("2026-12-16.md".to_string(), 99)];
        assert_eq!(days_from(&files, vec![]), vec![day("2026-12-15", "taro"), day("2026-12-16", "taro")]);
        let written = vec![("2026-12-16/hana.md".to_string(), "書いた".to_string()), ("2026-12-16/taro.md".to_string(), " \n".to_string())];
        assert_eq!(days_from(&files, written), vec![day("2026-12-15", "taro"), day("2026-12-16", "hana")]);
        assert_eq!(journal_day_of("2026-12-16/suzuki-hana.md"), Some(JournalDay { date: "2026-12-16".into(), person: "suzuki-hana".into() }));
        assert_eq!(journal_day_of("2026-12-16.md"), None);
        assert_eq!(journal_day_of("2026-12-16/山中.md"), None);
        assert_eq!(journal_day_of("2026-12-16/taro.txt"), None);
        assert_eq!(journal_day_of("12-16/taro.md"), None);
        assert_eq!(journal_day_of("2026-12-16/x/taro.md"), None);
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
