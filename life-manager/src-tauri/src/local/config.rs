//! 設定ファイル（config/*.yaml）。中身は GitHub のリポジトリに置く config/*.yaml と同じ（offline::config の read_part・write_part を使う）。
//! 1.1 の詳細設計 2.1。4-5 の予定だったが、ボード・見積もりの単位・保存した見方はタスクの画面が読むので 4-3 #158 で足す
use super::record::{self, Done};
use super::LocalProject;
use crate::offline::config;

/// 画面に渡す JSON。ファイルがなければ空。読めなければ broken/ へ移して空
pub fn read(p: &LocalProject, key: &str) -> Result<String, String> {
    let kind = config::kind(key)?;
    let text = match p.read_text(kind.path) {
        Ok(text) => text,
        Err(e) => {
            p.broken(kind.path, &e);
            None
        }
    };
    return match config::read_part(kind, text.as_deref()) {
        Ok(json) => Ok(json),
        Err(e) => {
            p.broken(kind.path, &e);
            Ok(kind.empty.to_string())
        }
    };
}

/// ファイルの一部を書き換える（ほかの部分は今のファイルのものを残す）
pub fn save(p: &LocalProject, key: &str, json: &str) -> Result<String, String> {
    let kind = config::kind(key)?;
    p.locked(|| -> Result<(), String> {
        let current = p.read_text(kind.path).ok().flatten();
        let yaml = config::write_part(kind, current.as_deref(), json)?;
        p.write_text(kind.path, &yaml)?;
        record::noted(p, &[Done::Config(kind.label)]);
        return Ok(());
    })?;
    return Ok(format!("{}を保存しました", kind.label));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    // UT-17: 1.0 の config/*.yaml と同じ YAML で読み書きする
    #[test]
    fn config_is_read_and_written_in_the_data_folder() {
        let s = Scratch::new("config");
        let p = LocalProject::create(&s.root.join("work"), "work", "y0zrin").unwrap();
        assert_eq!(read(&p, "board").unwrap(), "null");
        assert_eq!(read(&p, "views").unwrap(), "[]");
        assert_eq!(save(&p, "estimate", r#"{"unit":"hours"}"#).unwrap(), "見積もりの単位を保存しました");
        assert_eq!(read(&p, "estimate").unwrap(), r#"{"unit":"hours"}"#);
        assert!(p.path("config/estimate.yaml").exists());

        // 通知の 2 つは同じファイル。片方を書いても、もう片方は残る
        save(&p, "notifications", "[]").unwrap();
        save(&p, "event_notifications", "null").unwrap();
        assert_eq!(read(&p, "notifications").unwrap(), "[]");

        // 壊れたファイルは broken/ へ移して空
        p.write_text("config/board.yaml", "columns: [\n").unwrap();
        assert_eq!(read(&p, "board").unwrap(), "null");
        assert!(!p.path("config/board.yaml").exists());
        assert!(save(&p, "知らない", "null").is_err());
    }
}
