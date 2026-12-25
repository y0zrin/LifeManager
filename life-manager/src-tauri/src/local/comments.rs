//! コメント（tasks/番号/comments/）。1.1 の基本設計 2.5・詳細設計 2.4・4-4 #159。
//! 1 件 1 ファイル（日時_人.md）。編集は 1.2 から（#567）。消す機能は作らない。画面には GitHub のコメントと同じ形で返す
use super::record::{self, Done};
use super::tasks;
use super::{front, now, LocalProject};
use serde_json::{json, Value as Json};
use serde_yaml::{Mapping, Value};

/// 頭の項目を書く順
const ORDER: [&str; 4] = ["id", "author", "created_at", "updated_at"];

fn dir(number: i64) -> String {
    return format!("tasks/{}/comments", number);
}

/// 1 件のコメント
#[derive(Debug, Clone)]
pub struct Comment {
    pub id: i64,
    pub author: String,
    pub created_at: String,
    pub body: String,
}

impl Comment {
    /// GitHub のコメントの形。使う人がプロジェクトの持ち主なので OWNER（作業の「止める」のコメントを、チームの人のものとして読む）
    fn json(&self) -> Json {
        return json!({
            "id": self.id,
            "body": self.body,
            "user": { "login": self.author, "avatar_url": "" },
            "created_at": self.created_at,
            "updated_at": self.created_at,
            "author_association": "OWNER",
        });
    }
}

fn text_of(v: Option<&Value>) -> Option<String> {
    return match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
    .filter(|s| !s.trim().is_empty());
}

fn id_of(v: Option<&Value>) -> Option<i64> {
    return match v? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|n| *n > 0);
}

/// comments/ の中の .md の名前（名前の順）
fn names(p: &LocalProject, number: i64) -> Vec<String> {
    let mut list: Vec<String> = match std::fs::read_dir(p.path(&dir(number))) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .filter(|n| n.ends_with(".md"))
            .collect(),
        Err(_) => Vec::new(),
    };
    list.sort();
    return list;
}

/// ファイルの名前の頭の日時（2026-10-02T10-20-05 → 2026-10-02T10:20:05）。頭の項目に created_at がないときに使う
fn time_in_name(name: &str) -> String {
    let head = name.get(..19).unwrap_or("");
    let ok = head.len() == 19 && head.as_bytes()[10] == b'T';
    return if ok { format!("{}T{}", &head[..10], head[11..].replace('-', ":")) } else { String::new() };
}

/// 全部のコメント（id の順）。読めないファイルは broken/ へ移す。
/// id のない（手で書いた）コメントは後ろに名前の順で並べ、負の id を付ける（画面が key と、送ったコメントを見分けるのに使う）
pub fn all(p: &LocalProject, number: i64) -> Vec<Comment> {
    let mut with_id = Vec::new();
    let mut without_id = Vec::new();
    for name in names(p, number) {
        let path = format!("{}/{}", dir(number), name);
        let text = match p.read_text(&path) {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(e) => {
                p.broken(&path, &e);
                continue;
            }
        };
        let (fields, body) = match front::parse(&text) {
            Ok(parsed) => parsed,
            Err(e) => {
                p.broken(&path, &e);
                continue;
            }
        };
        let author = text_of(fields.get("author")).unwrap_or_else(|| tasks::person(p));
        let created_at = text_of(fields.get("created_at")).unwrap_or_else(|| time_in_name(&name));
        let comment = Comment { id: 0, author, created_at, body };
        match id_of(fields.get("id")) {
            Some(id) => with_id.push(Comment { id, ..comment }),
            None => without_id.push(comment),
        }
    }
    with_id.sort_by_key(|c| c.id);
    for (k, mut c) in without_id.into_iter().enumerate() {
        c.id = -(k as i64) - 1;
        with_id.push(c);
    }
    return with_id;
}

/// 画面に返す一覧（JSON の配列）。タスクがなければエラー
pub fn list(p: &LocalProject, number: i64) -> Result<String, String> {
    tasks::must_exist(p, number)?;
    return Ok(Json::Array(all(p, number).iter().map(Comment::json).collect()).to_string());
}

/// ファイルの名前に使えない文字を「_」に（Windows で使えない文字・最後の点と空白）
pub(crate) fn safe(person: &str) -> String {
    let replaced: String = person.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let trimmed = replaced.trim().trim_end_matches(['.', ' ']).to_string();
    return if trimmed.is_empty() { "_".to_string() } else { trimmed };
}

/// 「日時_人.md」。同じ名前があれば「日時_人_2.md」…（同じ秒に 2 つ書いたとき）
fn free_name(p: &LocalProject, number: i64, at: &str, person: &str) -> String {
    let base = format!("{}_{}", at.get(..19).unwrap_or(at).replace(':', "-"), safe(person));
    let mut name = format!("{}.md", base);
    let mut k = 2;
    while p.path(&format!("{}/{}", dir(number), name)).exists() {
        name = format!("{}_{}.md", base, k);
        k += 1;
    }
    return name;
}

/// コメントを書く。作ったコメントを返す（id は今のいちばん大きい id + 1。一覧と同じ id）
pub fn create(p: &LocalProject, number: i64, body: &str) -> Result<String, String> {
    let body = body.replace("\r\n", "\n");
    if body.trim().is_empty() {
        return Err("コメントを入れてください".to_string());
    }
    let comment = p.locked(|| -> Result<Comment, String> {
        tasks::must_exist(p, number)?;
        let id = all(p, number).iter().map(|c| c.id).max().unwrap_or(0).max(0) + 1;
        let at = now();
        let author = tasks::person(p);
        let mut fields = Mapping::new();
        fields.insert(Value::String("id".into()), Value::Number(id.into()));
        fields.insert(Value::String("author".into()), Value::String(author.clone()));
        fields.insert(Value::String("created_at".into()), Value::String(at.clone()));
        let name = free_name(p, number, &at, &author);
        p.write_text(&format!("{}/{}", dir(number), name), &front::write(&fields, &ORDER, &body))?;
        // GitHub と同じく、タスクの更新の日時も進める（画面の履歴が読み直す）
        tasks::touch(p, number, &at)?;
        record::noted(p, &[Done::Commented(number)]);
        return Ok(Comment { id, author, created_at: at, body: body.clone() });
    })?;
    return Ok(comment.json().to_string());
}

/// コメントを編集する（#567）。文と updated_at だけを変え、ほかの項目はそのまま残す。編集したコメントを返す。
/// 手で書いた（id のない）コメントは、並びで番号が変わるので編集しない
pub fn update(p: &LocalProject, number: i64, id: i64, body: &str) -> Result<String, String> {
    let body = body.replace("\r\n", "\n");
    if body.trim().is_empty() {
        return Err("コメントを入れてください".to_string());
    }
    p.locked(|| -> Result<(), String> {
        tasks::must_exist(p, number)?;
        for name in names(p, number) {
            let path = format!("{}/{}", dir(number), name);
            let Ok(Some(text)) = p.read_text(&path) else { continue };
            let Ok((mut fields, _)) = front::parse(&text) else { continue };
            if id <= 0 || id_of(fields.get("id")) != Some(id) {
                continue;
            }
            let at = now();
            fields.insert(Value::String("updated_at".into()), Value::String(at.clone()));
            p.write_text(&path, &front::write(&fields, &ORDER, &body))?;
            tasks::touch(p, number, &at)?;
            record::noted(p, &[Done::CommentEdited(number)]);
            return Ok(());
        }
        return Err("このコメントは見つかりません".to_string());
    })?;
    let edited = all(p, number).into_iter().find(|c| c.id == id).ok_or("このコメントは見つかりません")?;
    return Ok(edited.json().to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    fn parse(json: &str) -> Json {
        return serde_json::from_str(json).unwrap();
    }

    // UT-14: 1 件 1 ファイル（日時_人.md）、id は 1 から順に。同じ名前ならぶつからない名前にする。書いた順に並ぶ。タスクの comments の数に出る
    #[test]
    fn comments_are_one_file_each() {
        let s = Scratch::new("comments");
        let p = LocalProject::create(&s.root.join("work"), "game", "山田/太郎").unwrap();
        let n = parse(&tasks::create(&p, "ジャンプ", "", vec![], None, None).unwrap())["number"].as_i64().unwrap();

        let first = parse(&create(&p, n, "着地の判定は\r\n足の下の 2 点で見る").unwrap());
        assert_eq!(first["id"], 1);
        assert_eq!(first["body"], "着地の判定は\n足の下の 2 点で見る");
        assert_eq!(first["user"], json!({ "login": "山田/太郎", "avatar_url": "" }));
        assert_eq!(first["author_association"], "OWNER");
        let second = parse(&create(&p, n, "了解").unwrap());
        let third = parse(&create(&p, n, "3 つ目").unwrap());
        assert_eq!((second["id"].as_i64(), third["id"].as_i64()), (Some(2), Some(3)));

        // 名前は「日時_人.md」（人の名前の / は _ に）。同じ秒なら _2 を付ける
        let files = names(&p, n);
        assert_eq!(files.len(), 3);
        for f in &files {
            assert!(f.get(..19).is_some_and(|t| chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H-%M-%S").is_ok()), "{}", f);
            assert!(f.contains("_山田_太郎"), "{}", f);
        }
        let at = "2026-10-02T10:20:05+09:00";
        assert_eq!(free_name(&p, n, at, "山田/太郎"), "2026-10-02T10-20-05_山田_太郎.md");
        p.write_text(&format!("{}/2026-10-02T10-20-05_山田_太郎.md", dir(n)), "---\nid: 90\n---\na").unwrap();
        assert_eq!(free_name(&p, n, at, "山田/太郎"), "2026-10-02T10-20-05_山田_太郎_2.md");
        p.write_text(&format!("{}/2026-10-02T10-20-05_山田_太郎_2.md", dir(n)), "---\nid: 91\n---\nb").unwrap();
        assert_eq!(free_name(&p, n, at, "山田/太郎"), "2026-10-02T10-20-05_山田_太郎_3.md");
        std::fs::remove_file(p.path(&format!("{}/2026-10-02T10-20-05_山田_太郎.md", dir(n)))).unwrap();
        std::fs::remove_file(p.path(&format!("{}/2026-10-02T10-20-05_山田_太郎_2.md", dir(n)))).unwrap();
        let text = p.read_text(&format!("{}/{}", dir(n), files[0])).unwrap().unwrap();
        assert!(text.starts_with("---\nid: 1\nauthor: 山田/太郎\ncreated_at: "), "{}", text);

        // 手で書いた（id がない）コメントは後ろに、負の id で。壊れたファイルは broken へ
        p.write_text(&format!("{}/0000-手で.md", dir(n)), "---\nauthor: hanako\n---\nメモ").unwrap();
        p.write_text(&format!("{}/1111-壊れた.md", dir(n)), "頭の項目がない").unwrap();
        let shown = parse(&list(&p, n).unwrap());
        let ids: Vec<i64> = shown.as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect();
        assert_eq!(ids, vec![1, 2, 3, -1]);
        assert_eq!(shown[3]["user"]["login"], "hanako");
        assert!(!p.path(&format!("{}/1111-壊れた.md", dir(n))).exists());
        // 次の id は、id のあるものから数える
        let fourth = parse(&create(&p, n, "4 つ目").unwrap());
        assert_eq!(fourth["id"], 4);

        // タスクの comments の数と、更新の日時
        let task = parse(&tasks::list(&p, "open"))[0].clone();
        assert_eq!(task["comments"], 5);
        assert_eq!(task["updated_at"], fourth["created_at"]);

        assert!(create(&p, n, " \n ").unwrap_err().contains("コメント"));
        assert!(create(&p, 99, "x").is_err());
        assert!(list(&p, 99).is_err());
    }

    // #567: 編集は文と updated_at だけを変える（ほかの項目・ファイルの名前・id・並びはそのまま）
    #[test]
    fn editing_keeps_the_other_fields() {
        let s = Scratch::new("comment-edit");
        let p = LocalProject::create(&s.root.join("work"), "game", "太郎").unwrap();
        let n = parse(&tasks::create(&p, "ジャンプ", "", vec![], None, None).unwrap())["number"].as_i64().unwrap();
        create(&p, n, "1 つ目").unwrap();
        let path = format!("{}/2026-10-02T10-20-05_太郎.md", dir(n));
        p.write_text(&path, "---\nid: 7\nauthor: 太郎\ncreated_at: 2026-10-02T10:20:05+09:00\nmood: 元気\n---\n届きまs\n").unwrap();
        p.write_text(&format!("{}/0000-手で.md", dir(n)), "---\nauthor: 太郎\n---\nメモ").unwrap();
        let before = names(&p, n);
        let edited = parse(&update(&p, n, 7, "届きます\r\n次").unwrap());
        assert_eq!((edited["id"].as_i64(), edited["body"].as_str(), edited["created_at"].as_str()), (Some(7), Some("届きます\n次"), Some("2026-10-02T10:20:05+09:00")));
        let text = p.read_text(&path).unwrap().unwrap();
        assert!(text.contains("mood: 元気") && text.contains("updated_at: ") && text.ends_with("---\n届きます\n次\n"), "{}", text);
        assert_eq!(names(&p, n), before);
        assert_eq!(all(&p, n).iter().map(|c| c.id).collect::<Vec<_>>(), [1, 7, -1]);
        // 空の文・ないコメント・手で書いたコメント（id なし）・ないタスク
        for (number, id, body) in [(n, 7, " "), (n, 8, "x"), (n, -1, "x"), (99, 7, "x")] {
            assert!(update(&p, number, id, body).is_err());
        }
    }

    #[test]
    fn names_are_safe_and_times_are_read_from_names() {
        assert_eq!(safe("a:b*c?. "), "a_b_c_");
        assert_eq!(safe(" .. "), "_");
        assert_eq!(time_in_name("2026-10-02T10-20-05_y0zrin.md"), "2026-10-02T10:20:05");
        assert_eq!(time_in_name("memo.md"), "");
    }
}
