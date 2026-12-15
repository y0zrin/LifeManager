//! Issue テンプレート（作品のフォルダの .github/ISSUE_TEMPLATE/*.md）。1.1 の詳細設計 2.8・4-3 #158。
//! GitHub と同じ置き場・同じ形（github::templates の parse・to_markdown）。作品の git に入るので、コミットは使う人がする
use super::LocalProject;
use crate::github::templates::{self, IssueTemplate};
use std::path::PathBuf;

fn dir(p: &LocalProject) -> PathBuf {
    return templates::DIR.split('/').fold(p.root.clone(), |path, part| path.join(part));
}

/// テンプレートの一覧（.md だけ。ファイルの名前の順）
pub fn list(p: &LocalProject) -> Vec<IssueTemplate> {
    let Ok(entries) = std::fs::read_dir(dir(p)) else { return Vec::new() };
    let mut names: Vec<String> =
        entries.flatten().filter(|e| e.path().is_file()).filter_map(|e| e.file_name().to_str().map(str::to_string)).filter(|n| n.ends_with(".md")).collect();
    names.sort();
    return names
        .iter()
        .filter_map(|name| std::fs::read_to_string(dir(p).join(name)).ok().and_then(|text| templates::parse(name, &text)))
        .collect();
}

/// ファイルの名前として使えるか（フォルダの外に書かないように）
fn plain_file(name: &str) -> bool {
    return name.ends_with(".md") && name.len() > 3 && !name.contains(['/', '\\', ':']) && !name.starts_with('.');
}

/// テンプレートを置く（同じ名前のファイルは置き換える）。置いたあとの一覧を返す
pub fn add(p: &LocalProject, added: &[IssueTemplate]) -> Result<Vec<IssueTemplate>, String> {
    p.writable()?;
    if let Some(bad) = added.iter().find(|t| !plain_file(&t.file)) {
        return Err(format!("テンプレートのファイルの名前に使えない文字があります: {}", bad.file));
    }
    let dir = dir(p);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    for t in added {
        super::files::write_atomic(&dir.join(&t.file), &templates::to_markdown(t))?;
    }
    return Ok(list(p));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::Scratch;

    fn template(file: &str) -> IssueTemplate {
        return IssueTemplate {
            file: file.into(),
            name: "🐞 バグ報告".into(),
            about: "動かないところ".into(),
            title: "[バグ] ".into(),
            labels: vec!["種別:バグ".into()],
            body: "## 起きたこと\n".into(),
        };
    }

    #[test]
    fn templates_live_in_the_work_folder() {
        let s = Scratch::new("templates");
        let p = LocalProject::create(&s.root.join("work"), "work", "y0zrin").unwrap();
        assert!(list(&p).is_empty());
        let after = add(&p, &[template("bug.md")]).unwrap();
        assert_eq!(after, vec![template("bug.md")]);
        assert!(s.root.join("work/.github/ISSUE_TEMPLATE/bug.md").exists());
        // .md でないもの・テンプレートの形でないものは並べない
        std::fs::write(s.root.join("work/.github/ISSUE_TEMPLATE/config.yml"), "blank_issues_enabled: true\n").unwrap();
        std::fs::write(s.root.join("work/.github/ISSUE_TEMPLATE/note.md"), "ただのメモ\n").unwrap();
        assert_eq!(list(&p).len(), 1);
        assert!(add(&p, &[template("../escape.md")]).is_err());
        assert!(add(&p, &[template("bug.txt")]).is_err());
    }
}
