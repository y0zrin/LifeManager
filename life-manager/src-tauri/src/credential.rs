/// クレデンシャルストア抽象化
/// - デスクトップ: OS キーチェーン (keyring クレート)
/// - Android: アプリデータ内の JSON ファイル

#[allow(unused_imports)]
use std::collections::HashMap;

pub struct CredentialEntry {
    service: String,
    key: String,
}

impl CredentialEntry {
    pub fn new(service: &str, key: &str) -> Result<Self, String> {
        Ok(Self {
            service: service.to_string(),
            key: key.to_string(),
        })
    }

    pub fn get_password(&self) -> Result<String, String> {
        platform::get_password(&self.service, &self.key)
    }

    pub fn set_password(&self, password: &str) -> Result<(), String> {
        platform::set_password(&self.service, &self.key, password)
    }

    pub fn delete_credential(&self) -> Result<(), String> {
        platform::delete_password(&self.service, &self.key)
    }
}

/// 資格情報の 1 件に入らない長さの値を、いくつかに分けてしまい、読むときにつなぐ（7-17 #443）。
/// Windows の資格情報の 1 件は 2560 バイト（UTF-16 で 1280 字）まで。使うリポジトリの一覧は 14 件ほどでこれを超える。
/// 分けたときは、はじめの 1 件の頭に「lm-chunks:分けた数:」を付け、続きは「名前#1」「名前#2」… にしまう
#[allow(dead_code)]
mod chunk {
    /// 1 件にしまう字の数（UTF-16 で数える。頭の印の分をあけておく）
    pub const LIMIT: usize = 1200;
    const MARK: &str = "lm-chunks:";

    /// しまう先（デスクトップは OS のキーチェーン。テストでは HashMap）
    pub trait Store {
        fn get(&self, key: &str) -> Result<String, String>;
        fn set(&self, key: &str, value: &str) -> Result<(), String>;
        fn del(&self, key: &str) -> Result<(), String>;
    }

    /// 分けた値の続きをしまう名前
    pub fn part_key(key: &str, i: usize) -> String {
        format!("{}#{}", key, i)
    }

    /// LIMIT ごとに分ける（字の途中では切らない）。空の値は 1 つ
    pub fn split(value: &str) -> Vec<String> {
        let mut parts = vec![String::new()];
        let mut units = 0;
        for c in value.chars() {
            let n = c.len_utf16();
            if units + n > LIMIT {
                parts.push(String::new());
                units = 0;
            }
            parts.last_mut().unwrap().push(c);
            units += n;
        }
        parts
    }

    /// はじめの 1 件にしまう字。分けたとき（と、値がたまたま印で始まるとき）は頭に印を付ける
    pub fn head(parts: &[String]) -> String {
        if parts.len() == 1 && !parts[0].starts_with(MARK) {
            return parts[0].clone();
        }
        format!("{}{}:{}", MARK, parts.len(), parts[0])
    }

    /// はじめの 1 件から、分けた数と、その 1 件の中身を取り出す。印がなければ None
    pub fn parse_head(head: &str) -> Option<(usize, &str)> {
        let (n, first) = head.strip_prefix(MARK)?.split_once(':')?;
        let n: usize = n.parse().ok()?;
        if n == 0 {
            return None;
        }
        Some((n, first))
    }

    /// 今しまってある値が、いくつに分かれているか（ないときは 1）
    fn count(store: &impl Store, key: &str) -> usize {
        store.get(key).ok().and_then(|h| parse_head(&h).map(|(n, _)| n)).unwrap_or(1)
    }

    pub fn read(store: &impl Store, key: &str) -> Result<String, String> {
        let head = store.get(key)?;
        let Some((n, first)) = parse_head(&head) else {
            return Ok(head);
        };
        let mut value = first.to_string();
        for i in 1..n {
            value.push_str(&store.get(&part_key(key, i))?);
        }
        Ok(value)
    }

    /// 続きを先に書き、はじめの 1 件を最後に書く。前より少なくなったときは、余った続きを消す
    pub fn write(store: &impl Store, key: &str, value: &str) -> Result<(), String> {
        let before = count(store, key);
        let parts = split(value);
        for (i, part) in parts.iter().enumerate().skip(1) {
            store.set(&part_key(key, i), part)?;
        }
        store.set(key, &head(&parts))?;
        for i in parts.len()..before {
            let _ = store.del(&part_key(key, i));
        }
        Ok(())
    }

    pub fn remove(store: &impl Store, key: &str) -> Result<(), String> {
        let before = count(store, key);
        let result = store.del(key);
        for i in 1..before {
            let _ = store.del(&part_key(key, i));
        }
        result
    }
}

// --- Desktop: keyring ---
#[cfg(not(target_os = "android"))]
mod platform {
    use super::chunk;

    struct Keyring<'a>(&'a str);

    impl chunk::Store for Keyring<'_> {
        fn get(&self, key: &str) -> Result<String, String> {
            let entry = keyring::Entry::new(self.0, key).map_err(|e| e.to_string())?;
            entry.get_password().map_err(|e| e.to_string())
        }

        fn set(&self, key: &str, value: &str) -> Result<(), String> {
            let entry = keyring::Entry::new(self.0, key).map_err(|e| e.to_string())?;
            entry.set_password(value).map_err(|e| e.to_string())
        }

        fn del(&self, key: &str) -> Result<(), String> {
            let entry = keyring::Entry::new(self.0, key).map_err(|e| e.to_string())?;
            entry.delete_credential().map_err(|e| e.to_string())
        }
    }

    pub fn get_password(service: &str, key: &str) -> Result<String, String> {
        chunk::read(&Keyring(service), key)
    }

    pub fn set_password(service: &str, key: &str, password: &str) -> Result<(), String> {
        chunk::write(&Keyring(service), key, password)
    }

    pub fn delete_password(service: &str, key: &str) -> Result<(), String> {
        chunk::remove(&Keyring(service), key)
    }
}

// --- Android: JSON file in app data ---
#[cfg(target_os = "android")]
mod platform {
    use super::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::OnceLock;

    static FILE_LOCK: Mutex<()> = Mutex::new(());
    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

    /// アプリ起動時に Tauri の data_dir を設定する
    pub fn init_data_dir(path: PathBuf) {
        let _ = DATA_DIR.set(path);
    }

    fn store_path(service: &str) -> PathBuf {
        let base = DATA_DIR.get().cloned().unwrap_or_else(|| {
            // フォールバック: 一般的な Android アプリデータパス
            PathBuf::from("/data/data/com.y0zrin.lifemanager/files")
        });
        base.join(format!("{}.credentials.json", service))
    }

    fn read_store(service: &str) -> HashMap<String, String> {
        let path = store_path(service);
        if let Ok(data) = fs::read_to_string(&path) {
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            HashMap::new()
        }
    }

    fn write_store(service: &str, store: &HashMap<String, String>) -> Result<(), String> {
        let path = store_path(service);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let data = serde_json::to_string(store).map_err(|e| e.to_string())?;
        fs::write(&path, data).map_err(|e| e.to_string())
    }

    pub fn get_password(service: &str, key: &str) -> Result<String, String> {
        let _lock = FILE_LOCK.lock().map_err(|e| e.to_string())?;
        let store = read_store(service);
        store.get(key).cloned().ok_or_else(|| "No entry found".to_string())
    }

    pub fn set_password(service: &str, key: &str, password: &str) -> Result<(), String> {
        let _lock = FILE_LOCK.lock().map_err(|e| e.to_string())?;
        let mut store = read_store(service);
        store.insert(key.to_string(), password.to_string());
        write_store(service, &store)
    }

    pub fn delete_password(service: &str, key: &str) -> Result<(), String> {
        let _lock = FILE_LOCK.lock().map_err(|e| e.to_string())?;
        let mut store = read_store(service);
        store.remove(key);
        write_store(service, &store)
    }
}

/// Android でデータディレクトリを初期化する（setup 時に呼ぶ）
#[cfg(target_os = "android")]
pub fn init_android_data_dir(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Ok(path) = app.path().app_data_dir() {
        platform::init_data_dir(path);
    }
}

#[cfg(not(target_os = "android"))]
pub fn init_android_data_dir(_app: &tauri::AppHandle) {
    // デスクトップでは何もしない
}

#[cfg(test)]
mod tests {
    use super::chunk::{self, Store};
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Windows の資格情報と同じく、1 件に UTF-16 で 1280 字までしかしまえない入れ物
    #[derive(Default)]
    struct Small(RefCell<HashMap<String, String>>);

    impl Store for Small {
        fn get(&self, key: &str) -> Result<String, String> {
            self.0.borrow().get(key).cloned().ok_or_else(|| "No entry found".to_string())
        }
        fn set(&self, key: &str, value: &str) -> Result<(), String> {
            if value.encode_utf16().count() > 1280 {
                return Err("longer than platform limit of 2560 chars".to_string());
            }
            self.0.borrow_mut().insert(key.to_string(), value.to_string());
            Ok(())
        }
        fn del(&self, key: &str) -> Result<(), String> {
            self.0.borrow_mut().remove(key).map(|_| ()).ok_or_else(|| "No entry found".to_string())
        }
    }

    /// 使うリポジトリの一覧に似た、長い JSON（日本語のフォルダの場所と絵文字も入れる）
    fn long_list(n: usize) -> String {
        let items: Vec<String> = (0..n)
            .map(|i| format!(r#"{{"owner":"(local)","repo":"作品{i} 🎮","kind":"local","path":"D:\\creative\\作品\\st-{i}"}}"#))
            .collect();
        format!("[{}]", items.join(","))
    }

    #[test]
    fn long_values_are_split_and_joined() {
        let store = Small::default();
        let value = long_list(40);
        assert!(value.encode_utf16().count() > 2560);
        chunk::write(&store, "projects", &value).unwrap();
        assert_eq!(chunk::read(&store, "projects").unwrap(), value);
        let keys = store.0.borrow().len();
        assert!(keys >= 3, "分けてしまう: {keys}");
        // 字の途中では切らない（どの続きも、そのままの字として読める）
        for part in chunk::split(&value) {
            assert!(part.encode_utf16().count() <= chunk::LIMIT);
        }
    }

    #[test]
    fn short_values_are_stored_as_they_are() {
        let store = Small::default();
        chunk::write(&store, "github-owner", "y0zrin").unwrap();
        assert_eq!(store.get("github-owner").unwrap(), "y0zrin");
        assert_eq!(store.0.borrow().len(), 1);
        // たまたま印で始まる値も、そのまま読める
        chunk::write(&store, "note", "lm-chunks:3:abc").unwrap();
        assert_eq!(chunk::read(&store, "note").unwrap(), "lm-chunks:3:abc");
        chunk::write(&store, "empty", "").unwrap();
        assert_eq!(chunk::read(&store, "empty").unwrap(), "");
    }

    #[test]
    fn shrinking_or_removing_a_value_removes_the_old_parts() {
        let store = Small::default();
        chunk::write(&store, "projects", &long_list(40)).unwrap();
        chunk::write(&store, "projects", &long_list(15)).unwrap();
        assert_eq!(chunk::read(&store, "projects").unwrap(), long_list(15));
        let n = chunk::split(&long_list(15)).len();
        assert!(store.get(&chunk::part_key("projects", n)).is_err(), "余った続きは消す");
        chunk::write(&store, "projects", "[]").unwrap();
        assert_eq!(store.0.borrow().len(), 1);
        chunk::write(&store, "projects", &long_list(40)).unwrap();
        chunk::remove(&store, "projects").unwrap();
        assert!(store.0.borrow().is_empty());
        assert!(chunk::read(&store, "projects").is_err());
    }
}
