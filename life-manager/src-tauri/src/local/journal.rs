//! 日誌とノート（1.1 の詳細設計 2.9・4-5 #160）。
//! 日誌（journal/日付.md）は 1.0 と同じ形で、アプリが作る。「## ノート」は書かず、ノートは人ごとに journal/日付/人.md に置く。
//! ノートは日誌に入れずに、人ごとに返す（画面が人ごとの札で出す。4-43 #340）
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

/// その日の日誌を作る（この PC の時刻帯で区切る）。作ったあとの日誌を返す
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

/// 日誌を読む（ノートは入れない。list_notes で人ごとに読む）
pub fn get(p: &LocalProject, date: &str) -> Result<String, String> {
    day_of(date)?;
    let Some(md) = p.read_text(&journal_path(date))? else {
        return Err(format!("{}のジャーナルが見つかりません", date));
    };
    return Ok(md);
}

/// ノートを書く（使う人のファイルだけ）。空なら消す。日誌がまだなければ断る（GitHub と同じ）。書いたノート（そろえたもの）を返す
pub fn save_notes(p: &LocalProject, date: &str, text: &str) -> Result<String, String> {
    day_of(date)?;
    if p.read_text(&journal_path(date))?.is_none() {
        return Err(format!("{}のジャーナルが見つかりません。先に生成してください。", date));
    }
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

    // UT-20: ノートは journal/日付/人.md に書き、日誌のファイルには書かない。人ごとに読む（4-43 #340）
    #[test]
    fn notes_are_kept_per_person() {
        let s = Scratch::new("journal-notes");
        let p = LocalProject::create(&s.root.join("work"), "work", "山中 優介").unwrap();
        assert!(save_notes(&p, "2026-10-02", "x").unwrap_err().contains("先に生成"));
        generate(&p, "2026-10-02").unwrap();

        assert_eq!(save_notes(&p, "2026-10-02", "電車で考えた\r\n二行目").unwrap(), "電車で考えた\n二行目");
        assert_eq!(std::fs::read_to_string(p.path("journal/2026-10-02/山中 優介.md")).unwrap(), "電車で考えた\n二行目\n");
        assert!(!get(&p, "2026-10-02").unwrap().contains("## ノート"));
        p.write_text("journal/2026-10-02/taro.md", "音を作った\n").unwrap();
        p.write_text("journal/2026-10-02/empty.md", "\n").unwrap();
        let mine = generator::PersonNotes { person: "山中 優介".into(), body: "電車で考えた\n二行目".into() };
        let taro = generator::PersonNotes { person: "taro".into(), body: "音を作った".into() };
        assert_eq!(list_notes(&p, "2026-10-02").unwrap(), vec![taro.clone(), mine.clone()]);

        // 作り直しても、ノートは残る
        generate(&p, "2026-10-02").unwrap();
        assert_eq!(list_notes(&p, "2026-10-02").unwrap(), vec![taro, mine]);

        // 空にすると、自分のファイルを消す（ほかの人のノートがあれば、日付のフォルダは残る）
        assert_eq!(save_notes(&p, "2026-10-02", "  ").unwrap(), "");
        assert!(!p.path("journal/2026-10-02/山中 優介.md").exists());
        std::fs::remove_file(p.path("journal/2026-10-02/taro.md")).unwrap();
        std::fs::remove_file(p.path("journal/2026-10-02/empty.md")).unwrap();
        save_notes(&p, "2026-10-02", "x").unwrap();
        save_notes(&p, "2026-10-02", "").unwrap();
        assert!(!p.path("journal/2026-10-02").exists());
        assert_eq!(dates(&p), vec!["2026-10-02".to_string()]);
        assert!(list_notes(&p, "2026-10-02").unwrap().is_empty());

        // ない日と、形の違う日付
        assert!(get(&p, "2026-10-03").unwrap_err().contains("見つかりません"));
        assert!(get(&p, "../x").is_err());
    }
}
