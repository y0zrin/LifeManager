//! アプリとコマンド（lifemanager）が、同じものを同時に書き換えないための鍵。
//! 一時フォルダのファイルを OS の機能でロックする。返したものを離すと終わる（プロセスが止まったときも、OS が離す）
use std::fs::File;
use std::path::Path;

fn open(name: &str) -> Option<File> {
    let path = std::env::temp_dir().join(format!("life-manager-{}.lock", name));
    return File::options().create(true).write(true).truncate(false).open(path).ok();
}

/// 空くまで待って取る。ロックのファイルを作れないとき（一時フォルダに書けない）は None で、鍵なしで続ける
pub fn hold(name: &str) -> Option<File> {
    let file = open(name)?;
    file.lock().ok()?;
    return Some(file);
}

/// すぐに取れなければ busy の文のエラー（長くかかる処理が重ならないように）
pub fn hold_or(name: &str, busy: &str) -> Result<Option<File>, String> {
    let Some(file) = open(name) else { return Ok(None) };
    return match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Err(busy.to_string()),
        Err(std::fs::TryLockError::Error(_)) => Ok(None),
    };
}

/// フォルダごとの鍵の名前（同じフォルダなら、書き方が違っても同じ）
pub fn name_of(kind: &str, path: &Path) -> String {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).display().to_string();
    let full = if cfg!(windows) { full.to_lowercase() } else { full };
    return format!("{}-{:016x}", kind, hash(&full));
}

/// 文から作る短い値（FNV-1a。アプリのバージョンが違っても同じ値になる）
pub fn hash(text: &str) -> u64 {
    return text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-142（1.1 単体テスト仕様書）: 同じフォルダの鍵は、書き方が違っても 1 つ。取られている間は取れない（変更 23）
    #[test]
    fn one_lock_for_one_folder() {
        let dir = std::env::temp_dir();
        let name = name_of("test", &dir);
        assert_eq!(name, name_of("test", &dir.join(".")));
        assert_ne!(name, name_of("test", &dir.join("life-manager-other")));
        let name = format!("{}-{}", name, std::process::id());
        let first = hold(&name).expect("ロックのファイルを作れる");
        assert_eq!(hold_or(&name, "使用中").unwrap_err(), "使用中");
        drop(first);
        assert!(hold_or(&name, "使用中").unwrap().is_some());
        let _ = std::fs::remove_file(dir.join(format!("life-manager-{}.lock", name)));
    }
}
