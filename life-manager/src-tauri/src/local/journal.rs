//! 日誌とノート（1.1 の詳細設計 2.9・4-5 #160）。
//! 日誌（journal/日付.md）は 1.0 と同じ形で、アプリが作る。「## ノート」は書かず、ノートは人ごとに journal/日付/人.md に置く。
//! 読むときに、使う人のノートを日誌の「## ノート」（完了の上）に入れて返す
use super::record::{self, Done};
use super::{comments, tasks, LocalProject};
use crate::journal::generator;
use serde_json::Value;

/// 日付（YYYY-MM-DD）を確かめる（ファイルのパスに使うので、ほかの形は断る）
fn day_of(date: &str) -> Result<chrono::NaiveDate, String> {
    if crate::offline::journal_date_of(&format!("{}.md", date)).is_none() {
        return Err(format!("日付の形が違います: {}", date));
    }
    return chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|e| format!("日付の形が違います: {}（{}）", date, e));
}

fn journal_path(date: &str) -> String {
    return format!("journal/{}.md", date);
}

/// 人のノート（journal/日付/人.md）
fn notes_path(date: &str, person: &str) -> String {
    return format!("journal/{}/{}.md", date, comments::safe(person));
}

fn issues(p: &LocalProject, state: &str) -> Vec<Value> {
    return serde_json::from_str(&tasks::list(p, state)).unwrap_or_default();
}

fn has_label(issue: &Value, name: &str) -> bool {
    return issue["labels"].as_array().map(|ls| ls.iter().any(|l| l["name"].as_str() == Some(name))).unwrap_or(false);
}

/// その日の日誌を作る（この PC の時刻帯で区切る）。作ったあとの日誌（ノートを入れたもの）を返す
pub fn generate(p: &LocalProject, date: &str) -> Result<String, String> {
    return generate_in(p, date, &chrono::Local);
}

/// 時刻帯を決めて日誌を作る（テストで日本時間を使う）
pub fn generate_in<Tz: chrono::TimeZone>(p: &LocalProject, date: &str, tz: &Tz) -> Result<String, String> {
    let day = day_of(date)?;
    let closed = issues(p, "closed");
    let all = issues(p, "all");
    let picked = generator::pick_day(&closed, &all, day, tz);
    let in_progress = all.iter().filter(|i| i["state"].as_str() == Some("open") && has_label(i, "状態:進行中")).count();
    let md = generator::render_journal(day, &picked.completed, &picked.memos, picked.created, in_progress, None);
    p.locked(|| -> Result<(), String> {
        p.write_text(&journal_path(date), &md)?;
        record::noted(p, &[Done::Journal(date)]);
        return Ok(());
    })?;
    return get(p, date);
}

/// 使う人のノート（なければ空）
fn notes(p: &LocalProject, date: &str) -> String {
    let rel = notes_path(date, &tasks::person(p));
    return match p.read_text(&rel) {
        Ok(text) => text.unwrap_or_default(),
        Err(e) => {
            p.broken(&rel, &e);
            String::new()
        }
    };
}

/// その日の、みんなのノート（GitHub へ移すとき。4-9 #163）。1 人なら、そのまま。2 人以上なら、人の名前の見出しを付けて並べる
pub fn all_notes(p: &LocalProject, date: &str) -> String {
    let dir = p.path(&format!("journal/{}", date));
    let Ok(entries) = std::fs::read_dir(&dir) else { return String::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    let notes: Vec<(String, String)> = names
        .iter()
        .filter_map(|n| {
            let text = p.read_text(&format!("journal/{}/{}", date, n)).ok().flatten()?;
            let text = text.trim().to_string();
            return if text.is_empty() { None } else { Some((n.trim_end_matches(".md").to_string(), text)) };
        })
        .collect();
    if notes.len() == 1 {
        return notes[0].1.clone();
    }
    return notes.iter().map(|(who, text)| format!("### {}\n\n{}", who, text)).collect::<Vec<_>>().join("\n\n");
}

/// 日誌を読む。使う人のノートを「## ノート」（完了の上）に入れる
pub fn get(p: &LocalProject, date: &str) -> Result<String, String> {
    day_of(date)?;
    let Some(md) = p.read_text(&journal_path(date))? else {
        return Err(format!("{}のジャーナルが見つかりません", date));
    };
    let notes = notes(p, date);
    if notes.trim().is_empty() {
        return Ok(md);
    }
    return Ok(generator::replace_notes(&md, &notes));
}

/// ノートを書く（使う人のファイルだけ）。空なら消す。日誌がまだなければ断る（GitHub と同じ）
pub fn save_notes(p: &LocalProject, date: &str, text: &str) -> Result<String, String> {
    day_of(date)?;
    if p.read_text(&journal_path(date))?.is_none() {
        return Err(format!("{}のジャーナルが見つかりません。先に生成してください。", date));
    }
    p.writable()?;
    let rel = notes_path(date, &tasks::person(p));
    let text = text.replace("\r\n", "\n").trim().to_string();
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
    return get(p, date);
}

/// 日誌がある日（journal/ の YYYY-MM-DD.md。古い順）
pub fn dates(p: &LocalProject) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(p.path("journal")) else {
        return Vec::new();
    };
    let mut dates: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .filter_map(|e| crate::offline::journal_date_of(&e.file_name().to_string_lossy()))
        .collect();
    dates.sort();
    return dates;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    /// タスクのファイルの日時を書き換える（その日のものかを試すため）
    fn set_time(p: &LocalProject, number: i64, key: &str, at: &str) {
        let path = p.path(&format!("tasks/{}/task.md", number));
        let text = std::fs::read_to_string(&path).unwrap();
        let changed: Vec<String> = text
            .lines()
            .map(|l| if l.starts_with(&format!("{}:", key)) { format!("{}: '{}'", key, at) } else { l.to_string() })
            .collect();
        std::fs::write(&path, changed.join("\n") + "\n").unwrap();
    }

    fn number_of(json: &str) -> i64 {
        return serde_json::from_str::<Value>(json).unwrap()["number"].as_i64().unwrap();
    }

    // UT-19: その日（この PC の時刻帯）に閉じたタスクと作ったメモだけを選ぶ。0:00〜8:59 のものも、その日に入る
    #[test]
    fn journal_picks_the_day_in_the_local_time_zone() {
        let s = Scratch::new("journal-day");
        let p = LocalProject::create(&s.root.join("work"), "work", "y0zrin").unwrap();
        let jst = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        let early = number_of(&tasks::create(&p, "朝早く閉じた", "", vec![], None, None).unwrap());
        let before = number_of(&tasks::create(&p, "前の日に閉じた", "", vec![], None, None).unwrap());
        let memo = number_of(&tasks::create(&p, "効果音を探す", "", vec!["種別:メモ".into()], None, None).unwrap());
        let doing = number_of(&tasks::create(&p, "ジャンプ", "", vec!["状態:進行中".into()], None, None).unwrap());
        for n in [early, before] {
            tasks::update(&p, n, tasks::Changes { state: Some("closed".into()), ..Default::default() }).unwrap();
        }
        // 日本時間の 10/2 0:30 に閉じた・10/1 23:59 に閉じた。どれも 10/1 に作った（メモだけ 10/2 8:00）
        set_time(&p, early, "closed_at", "2026-10-02T00:30:00+09:00");
        set_time(&p, before, "closed_at", "2026-10-01T23:59:00+09:00");
        for n in [early, before, doing] {
            set_time(&p, n, "created_at", "2026-10-01T10:00:00+09:00");
        }
        set_time(&p, memo, "created_at", "2026-10-01T23:00:00Z");

        let md = generate_in(&p, "2026-10-02", &jst).unwrap();
        assert!(md.starts_with("# 2026-10-02 (金)\n\n## 完了\n"));
        assert!(md.contains(&format!("- [#{}] 朝早く閉じた\n", early)));
        assert!(!md.contains("前の日に閉じた"));
        assert!(md.contains(&format!("## メモ\n- [#{}] 効果音を探す\n", memo)));
        assert!(md.contains("- 完了: 1\n- 作成: 1\n- 進行中: 1\n"));
        assert!(p.path("journal/2026-10-02.md").exists());
        assert_eq!(dates(&p), vec!["2026-10-02".to_string()]);
    }

    // UT-20: journal/日付/人.md のノートが「## ノート」（完了の上）に入る。日誌のファイルには書かない
    #[test]
    fn notes_are_kept_per_person_and_shown_in_the_journal() {
        let s = Scratch::new("journal-notes");
        let p = LocalProject::create(&s.root.join("work"), "work", "山中 優介").unwrap();
        assert!(save_notes(&p, "2026-10-02", "x").unwrap_err().contains("先に生成"));
        generate(&p, "2026-10-02").unwrap();

        let shown = save_notes(&p, "2026-10-02", "電車で考えた\r\n二行目").unwrap();
        assert!(shown.contains("## ノート\n電車で考えた\n二行目\n\n## 完了\n"));
        assert_eq!(std::fs::read_to_string(p.path("journal/2026-10-02/山中 優介.md")).unwrap(), "電車で考えた\n二行目\n");
        assert!(!std::fs::read_to_string(p.path("journal/2026-10-02.md")).unwrap().contains("## ノート"));
        assert_eq!(get(&p, "2026-10-02").unwrap(), shown);

        // 作り直しても、ノートは残る
        assert!(generate(&p, "2026-10-02").unwrap().contains("## ノート\n電車で考えた"));

        // 空にすると、ファイルと日付のフォルダを消す
        assert!(!save_notes(&p, "2026-10-02", "  ").unwrap().contains("## ノート"));
        assert!(!p.path("journal/2026-10-02").exists());
        assert_eq!(dates(&p), vec!["2026-10-02".to_string()]);

        // ない日と、形の違う日付
        assert!(get(&p, "2026-10-03").unwrap_err().contains("見つかりません"));
        assert!(get(&p, "../x").is_err());
    }
}
