//! ローカルのプロジェクトを始める（4-2 #157）: フォルダを調べる・作る・開く、と、プロジェクトの一覧（キーチェーンの projects）の 1 件。
//! キーチェーンの読み書きはコマンドの側（lib.rs）でする。ここはテストできるように、一覧を受け取って返すだけにする

use super::{default_person, LocalProject, LOCAL_OWNER};
use crate::git::runner;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 選んだフォルダの様子（はじめ方の段を決める）
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Probe {
    /// 作品のフォルダ（git のリポジトリの中のフォルダを選んだら、いちばん上のフォルダ）
    pub root: String,
    /// もう .lifemanager がある（名前と git の段を飛ばして開く）
    pub exists: bool,
    /// プロジェクトの名前（.lifemanager があればその名前、なければフォルダの名前）
    pub name: String,
    /// git で記録しているフォルダ
    pub is_git: bool,
    /// フォルダがまだない（新しいフォルダ。作るときにできる）
    pub missing: bool,
}

/// フォルダの名前（いちばん後ろ）
fn base_name(path: &Path) -> String {
    return path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
}

/// git のリポジトリのいちばん上のフォルダ（git でなければ None）
fn git_top(path: &Path) -> Option<PathBuf> {
    let run = runner::run(path, &["rev-parse", "--show-toplevel"]).ok()?;
    let top = run.output.trim();
    if top.is_empty() {
        return None;
    }
    // git は Windows でも / 区切りで返すので、見慣れた形にそろえる
    return Some(PathBuf::from(if cfg!(windows) { top.replace('/', "\\") } else { top.to_string() }));
}

pub fn probe(path: &Path) -> Probe {
    if !path.is_dir() {
        return Probe { root: path.display().to_string(), exists: false, name: base_name(path), is_git: false, missing: true };
    }
    let top = git_top(path);
    // 選んだフォルダに .lifemanager があれば、そこ。なければ git のいちばん上（作業・ブランチが同じフォルダを使うように）
    let root = if LocalProject::exists(path) { path.to_path_buf() } else { top.clone().unwrap_or_else(|| path.to_path_buf()) };
    let exists = LocalProject::exists(&root);
    let name = if exists { LocalProject::open(&root, "").and_then(|p| p.manifest()).map(|m| m.name).unwrap_or_else(|_| base_name(&root)) } else { base_name(&root) };
    return Probe { root: root.display().to_string(), exists, name, is_git: top.is_some(), missing: false };
}

/// 一覧の 1 件の種類。kind がない前の形は github（UT-24）
pub fn kind_of(entry: &Value) -> &str {
    return if entry["kind"].as_str() == Some("local") { "local" } else { "github" };
}

/// 一覧の 1 件（ローカル）。owner は `_local`、repo は名前
pub fn local_entry(name: &str, root: &Path) -> Value {
    return json!({ "owner": LOCAL_OWNER, "repo": name, "name": name, "kind": "local", "path": root.display().to_string() });
}

/// GitHub へ移したローカルのプロジェクトに印を付ける（migrated・移した先。一覧では「移した（読むだけ）」。4-9 #163）
pub fn mark_migrated(list: &mut [Value], name: &str, target: &str) {
    for entry in list.iter_mut().filter(|p| kind_of(p) == "local" && p["repo"].as_str() == Some(name)) {
        entry["migrated"] = json!(true);
        entry["migrated_to"] = json!(target);
    }
}

fn local_entries(list: &[Value]) -> impl Iterator<Item = &Value> {
    return list.iter().filter(|p| kind_of(p) == "local");
}

/// ローカルのプロジェクトの中で重ならない名前（重なったら「名前 (2)」「名前 (3)」…。GitHub のプロジェクトとはくらべない）
pub fn unique_name(list: &[Value], wanted: &str) -> String {
    let taken = |n: &str| local_entries(list).any(|p| p["repo"].as_str() == Some(n));
    if !taken(wanted) {
        return wanted.to_string();
    }
    let mut n = 2;
    while taken(&format!("{} ({})", wanted, n)) {
        n += 1;
    }
    return format!("{} ({})", wanted, n);
}

/// 同じフォルダか（後ろの区切りを見ない。Windows は大文字・小文字と / \\ を見ない）
fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let t = s.trim().trim_end_matches(['\\', '/']);
        if cfg!(windows) {
            t.replace('/', "\\").to_lowercase()
        } else {
            t.to_string()
        }
    };
    return norm(a) == norm(b);
}

/// 一覧の中で、このフォルダのローカルのプロジェクトの名前
pub fn name_by_root(list: &[Value], root: &Path) -> Option<String> {
    let root = root.display().to_string();
    return local_entries(list).find(|p| p["path"].as_str().map(|path| same_path(path, &root)).unwrap_or(false)).and_then(|p| p["repo"].as_str().map(str::to_string));
}

/// プロジェクトの名前に使えない字（名前はフォルダや鍵の名前にも使うので、Windows のファイル名に使えない字は使わない）
const BAD_CHARS: &str = r#"\/:*?"<>|"#;

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("プロジェクトの名前を入れてください".to_string());
    }
    if name.chars().any(|c| BAD_CHARS.contains(c)) {
        return Err(format!("プロジェクトの名前に {} は使えません", r#"\ / : * ? " < > |"#));
    }
    // Windows はフォルダの名前の終わりの「.」を消す（「..」は一つ上のフォルダになる）
    if name.ends_with('.') {
        return Err("プロジェクトの名前の終わりに「.」は使えません".to_string());
    }
    return Ok(());
}

/// 新しく作る。git_init なら、作る前に git init -b main（作るときに、作品の git に .lifemanager を入れない行を足すため）。
/// もう .lifemanager があれば、作らずに開く。返すのは一覧の 1 件
pub fn create(root: &Path, name: &str, git_init: bool, list: &[Value]) -> Result<Value, String> {
    if root.as_os_str().is_empty() {
        return Err("作品のフォルダを選んでください".to_string());
    }
    if LocalProject::exists(root) {
        return open(root, list);
    }
    let name = name.trim();
    check_name(name)?;
    // git のリポジトリの中のフォルダ（いちばん上ではない）に作ると、データのフォルダ（中に git がある）が作品の git に入ってしまう
    if let Some(top) = root.ancestors().find(|p| p.is_dir()).and_then(git_top) {
        if !same_path(&top.display().to_string(), &root.display().to_string()) {
            return Err(format!("「{}」は git のリポジトリ（{}）の中にあります。リポジトリのいちばん上のフォルダを選ぶか、リポジトリの外に作ってください", root.display(), top.display()));
        }
    }
    std::fs::create_dir_all(root).map_err(|e| format!("{}: {}", root.display(), e))?;
    if git_init && git_top(root).is_none() {
        crate::git::publish::init_main(root)?;
    }
    let name = unique_name(list, name);
    LocalProject::create(root, &name, &default_person(root))?;
    return Ok(local_entry(&name, root));
}

/// もう .lifemanager があるフォルダを開く。一覧にあれば、その名前のまま。なければ lifemanager.yaml の名前（重なれば「名前 (2)」）
pub fn open(root: &Path, list: &[Value]) -> Result<Value, String> {
    if !LocalProject::exists(root) {
        return Err(format!("「{}」には、ローカルのプロジェクトのデータ（.lifemanager）がありません", root.display()));
    }
    if let Some(name) = name_by_root(list, root) {
        return Ok(local_entry(&name, root));
    }
    let manifest = LocalProject::open(root, &base_name(root))?.manifest()?;
    let wanted = if manifest.name.trim().is_empty() { base_name(root) } else { manifest.name.trim().to_string() };
    return Ok(local_entry(&unique_name(list, &wanted), root));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    fn github(owner: &str, repo: &str) -> Value {
        return json!({ "owner": owner, "repo": repo, "name": format!("{}/{}", owner, repo) });
    }

    // UT-24: 一覧の読み方。kind・path を読む。前の形（kind なし）は github。ローカルの名前が重なったら「名前 (2)」
    #[test]
    fn reads_the_project_list() {
        let list = vec![github("y0zrin", "game"), local_entry("game", Path::new("D:/works/game")), local_entry("game (2)", Path::new("D:/works/game2"))];
        assert_eq!(kind_of(&list[0]), "github");
        assert_eq!(kind_of(&list[1]), "local");
        assert_eq!(list[1]["owner"], LOCAL_OWNER);
        assert_eq!(list[1]["path"], "D:/works/game");

        // GitHub のプロジェクトの名前とはくらべない
        assert_eq!(unique_name(&list[..1], "game"), "game");
        assert_eq!(unique_name(&list[..2], "game"), "game (2)");
        assert_eq!(unique_name(&list, "game"), "game (3)");
        assert_eq!(unique_name(&list, "action"), "action");

        assert_eq!(name_by_root(&list, Path::new("D:/works/game2/")), Some("game (2)".to_string()));
        assert_eq!(name_by_root(&list, Path::new("D:/works/other")), None);
    }

    #[test]
    fn names_with_path_characters_are_refused() {
        assert!(check_name("action-game").is_ok());
        assert!(check_name("ゲーム 2").is_ok());
        assert_eq!(check_name("").unwrap_err(), "プロジェクトの名前を入れてください");
        assert!(check_name("a/b").unwrap_err().contains("は使えません"));
        assert!(check_name("a:b").is_err());
        assert!(check_name("..").unwrap_err().contains("「.」"));
        assert!(check_name("game.").is_err());
        assert!(check_name("v1.0 game").is_ok());
    }

    // リポジトリの中に新しいフォルダを作ろうとしたら断る（.lifemanager が作品の git に入らないように）。フォルダも作らない
    #[test]
    fn refuses_a_new_folder_inside_a_repository() {
        let s = Scratch::new("inside");
        let repo = s.root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        crate::git::publish::init_main(&repo).unwrap();
        let sub = repo.join("sub");
        let error = create(&sub, "x", false, &[]).unwrap_err();
        assert!(error.contains("の中にあります"), "{}", error);
        assert!(!sub.exists());
        let status = runner::run(&repo, &["status", "--porcelain"]).unwrap().output;
        assert!(!status.contains(".lifemanager"), "{}", status);
        // いちばん上なら作れる
        create(&repo, "repo", false, &[]).unwrap();
        assert!(LocalProject::exists(&repo));
    }

    // IT-01 の Rust の分: 空のフォルダに git init して作ると、作品の git に .lifemanager を入れない行が入る
    #[test]
    fn create_with_git_init_excludes_the_data_folder() {
        let s = Scratch::new("start");
        let work = s.root.join("action-game");
        std::fs::create_dir_all(&work).unwrap();
        let before = probe(&work);
        assert_eq!((before.exists, before.is_git, before.missing, before.name.as_str()), (false, false, false, "action-game"));

        let entry = create(&work, " action-game ", true, &[]).unwrap();
        assert_eq!(entry, local_entry("action-game", &work));
        assert!(work.join(".git").is_dir());
        let exclude = std::fs::read_to_string(work.join(".git").join("info").join("exclude")).unwrap();
        assert!(exclude.lines().any(|l| l.trim() == "/.lifemanager/"), "{}", exclude);
        // 作品の git には、まだ何も記録されていない（データのフォルダは作品の git に入らない）
        let tracked = runner::run(&work, &["status", "--porcelain"]).unwrap().output;
        assert!(!tracked.contains(".lifemanager"), "{}", tracked);

        let after = probe(&work);
        assert_eq!((after.exists, after.is_git, after.name.as_str()), (true, true, "action-game"));
    }

    // git init しない・まだないフォルダ
    #[test]
    fn create_without_git_makes_the_folder() {
        let s = Scratch::new("start-nogit");
        let work = s.root.join("新しい作品");
        assert!(probe(&work).missing);
        create(&work, "新しい作品", false, &[]).unwrap();
        assert!(LocalProject::exists(&work));
        assert!(!work.join(".git").exists());
        assert!(!probe(&work).is_git);
    }

    // IT-02 の Rust の分: もう .lifemanager があるフォルダは開く。一覧にあればその名前、なければ lifemanager.yaml の名前
    #[test]
    fn open_uses_the_saved_name() {
        let s = Scratch::new("reopen");
        let work = s.root.join("copied");
        create(&work, "game", false, &[]).unwrap();

        assert_eq!(open(&work, &[]).unwrap()["repo"], "game");
        let other = vec![local_entry("game", Path::new("D:/elsewhere"))];
        assert_eq!(open(&work, &other).unwrap()["repo"], "game (2)");
        let same = vec![local_entry("my game", &work)];
        assert_eq!(open(&work, &same).unwrap()["repo"], "my game");
        // 作るつもりでも、もうあれば開く
        assert_eq!(create(&work, "別の名前", true, &[]).unwrap()["repo"], "game");

        assert!(open(&s.root.join("empty"), &[]).unwrap_err().contains(".lifemanager"));
    }

    // git のリポジトリの中のフォルダを選んだら、作品のフォルダはいちばん上
    #[test]
    fn probe_uses_the_top_of_the_repository() {
        let s = Scratch::new("probe-top");
        let work = s.root.join("repo");
        std::fs::create_dir_all(work.join("src")).unwrap();
        crate::git::publish::init_main(&work).unwrap();
        let p = probe(&work.join("src"));
        assert!(p.is_git);
        assert!(same_path(&p.root, &work.display().to_string()), "{} / {}", p.root, work.display());
        assert_eq!(p.name, "repo");
    }

    // UT-24 の残り（4-9 #163）: 移したローカルのプロジェクトにだけ migrated と移した先が付く。同じ名前の GitHub のプロジェクトには付けない
    #[test]
    fn migrated_marks_only_the_local_entry() {
        let mut list = vec![
            local_entry("game", Path::new("D:/works/game")),
            json!({ "owner": "hanako", "repo": "game", "name": "hanako/game" }),
            local_entry("other", Path::new("D:/works/other")),
        ];
        mark_migrated(&mut list, "game", "hanako/game");
        assert_eq!(list[0]["migrated"], json!(true));
        assert_eq!(list[0]["migrated_to"], json!("hanako/game"));
        assert!(list[1].get("migrated").is_none());
        assert!(list[2].get("migrated").is_none());
    }
}
