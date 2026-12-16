//! 日誌（1.1 の詳細設計 2.9・4-5 #160・4-45 #345）。
//! 日誌は人ごとのノート（journal/日付/人.md）だけ。その日に終えたタスクと作ったメモは、画面がタスクから数える。
//! チーム全体の日誌（journal/日付.md）は作らない（前の版で作ったものは、消さずに残す）
use super::record::{self, Done};
use super::{comments, tasks, LocalProject};
use crate::journal::generator;

/// 日付（YYYY-MM-DD）を確かめる（ファイルのパスに使うので、ほかの形は断る）
fn day_of(date: &str) -> Result<chrono::NaiveDate, String> {
    if crate::offline::journal_date_of(&format!("{}.md", date)).is_none() {
        return Err(format!("日付の形が違います: {}", date));
    }
    return chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|e| format!("日付の形が違います: {}（{}）", date, e));
}

/// 人のノート（journal/日付/人.md）
fn notes_path(date: &str, person: &str) -> String {
    return format!("journal/{}/{}.md", date, comments::safe(person));
}

/// その日の、人のノート（journal/日付/人.md。名前の順。空のものは除く）。
/// 使う人のファイルは、ファイルの名前ではなく、使う人の名前で返す（画面が自分の札を見分けるため。4-43 #340）
pub fn list_notes(p: &LocalProject, date: &str) -> Result<Vec<generator::PersonNotes>, String> {
    day_of(date)?;
    let Ok(entries) = std::fs::read_dir(p.path(&format!("journal/{}", date))) else { return Ok(Vec::new()) };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    let me = tasks::person(p);
    let mut notes = Vec::new();
    for name in names {
        let rel = format!("journal/{}/{}", date, name);
        let text = match p.read_text(&rel) {
            Ok(text) => text.unwrap_or_default(),
            Err(e) => {
                p.broken(&rel, &e);
                continue;
            }
        };
        let body = generator::tidy_notes(&text);
        if body.is_empty() {
            continue;
        }
        let stem = name.trim_end_matches(".md").to_string();
        let person = if stem == comments::safe(&me) { me.clone() } else { stem };
        notes.push(generator::PersonNotes { person, body });
    }
    return Ok(notes);
}

/// ノートを書く（使う人のファイルだけ）。空なら消す。書いたノート（そろえたもの）を返す
pub fn save_notes(p: &LocalProject, date: &str, text: &str) -> Result<String, String> {
    day_of(date)?;
    p.writable()?;
    let rel = notes_path(date, &tasks::person(p));
    let text = generator::tidy_notes(text);
    p.locked(|| -> Result<(), String> {
        if text.is_empty() {
            let path = p.path(&rel);
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(format!("{} を消せませんでした: {}", path.display(), e)),
            }
            // 日付のフォルダが空になったら消す（ほかの人のノートがあれば残る）
            if let Some(dir) = path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        } else {
            p.write_text(&rel, &format!("{}\n", text))?;
        }
        record::noted(p, &[Done::JournalNotes(date)]);
        return Ok(());
    })?;
    return Ok(text);
}

/// 日誌を書いた日と人（journal/日付/人.md のうち空でないもの。日付の順。使う人のファイルは使う人の名前で。4-45 #345）。
/// 前の版で作ったチーム全体の日誌（journal/日付.md）は入れない
pub fn days(p: &LocalProject) -> Vec<generator::JournalDay> {
    let Ok(entries) = std::fs::read_dir(p.path("journal")) else {
        return Vec::new();
    };
    let mut dates: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| crate::offline::journal_date_of(&format!("{}.md", e.file_name().to_string_lossy())))
        .collect();
    dates.sort();
    let mut days = Vec::new();
    for date in dates {
        for n in list_notes(p, &date).unwrap_or_default() {
            days.push(generator::JournalDay { date: date.clone(), person: n.person });
        }
    }
    return days;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    // UT-20: ノートは journal/日付/人.md に書く。チーム全体の日誌がなくても書ける。人ごとに読む（4-43 #340・4-45 #345）
    #[test]
    fn notes_are_kept_per_person() {
        let s = Scratch::new("journal-notes");
        let p = LocalProject::create(&s.root.join("work"), "work", "山中 優介").unwrap();
        assert_eq!(save_notes(&p, "2026-10-02", "電車で考えた\r\n二行目").unwrap(), "電車で考えた\n二行目");
        assert_eq!(std::fs::read_to_string(p.path("journal/2026-10-02/山中 優介.md")).unwrap(), "電車で考えた\n二行目\n");
        assert!(!p.path("journal/2026-10-02.md").exists());
        p.write_text("journal/2026-10-02/taro.md", "音を作った\n").unwrap();
        p.write_text("journal/2026-10-02/empty.md", "\n").unwrap();
        // 前の版で作ったチーム全体の日誌は、日誌を書いた日に入れない
        p.write_text("journal/2026-10-01.md", "# 2026-10-01 (木)\n").unwrap();
        let mine = generator::PersonNotes { person: "山中 優介".into(), body: "電車で考えた\n二行目".into() };
        let taro = generator::PersonNotes { person: "taro".into(), body: "音を作った".into() };
        assert_eq!(list_notes(&p, "2026-10-02").unwrap(), vec![taro, mine]);
        let day = |person: &str| generator::JournalDay { date: "2026-10-02".into(), person: person.into() };
        assert_eq!(days(&p), vec![day("taro"), day("山中 優介")]);

        // 空にすると、自分のファイルを消す（ほかの人のノートがあれば、日付のフォルダは残る）
        assert_eq!(save_notes(&p, "2026-10-02", "  ").unwrap(), "");
        assert!(!p.path("journal/2026-10-02/山中 優介.md").exists());
        assert_eq!(days(&p), vec![day("taro")]);
        std::fs::remove_file(p.path("journal/2026-10-02/taro.md")).unwrap();
        std::fs::remove_file(p.path("journal/2026-10-02/empty.md")).unwrap();
        save_notes(&p, "2026-10-02", "x").unwrap();
        save_notes(&p, "2026-10-02", "").unwrap();
        assert!(!p.path("journal/2026-10-02").exists());
        assert!(days(&p).is_empty());
        assert!(list_notes(&p, "2026-10-02").unwrap().is_empty());

        // 形の違う日付
        assert!(save_notes(&p, "../x", "a").is_err());
        assert!(list_notes(&p, "2026-13-01").is_err());
    }
}
