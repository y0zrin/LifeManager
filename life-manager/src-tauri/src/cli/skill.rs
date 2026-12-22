//! Claude Code のスキル（このコマンドの手順）を置く・外す（変更 23）。インストーラーとアンインストーラーから呼ぶ。
//! Claude Code のフォルダ（~/.claude）がある PC にだけ置く。使う人が自分で作ったものと、置いたあとに書き換えたものには触らない
//! （置いたファイルの最後に印を書き、中身から計算した値で、書き換えられていないかを見分ける）
use std::path::PathBuf;

const SOURCE: &str = include_str!("../../resources/skill/SKILL.md");
/// 手順に書いてある、インストールした場所。置くときに、この PC の実際の場所に替える
const USUAL_EXE: &str = "$LOCALAPPDATA/Life Manager/lifemanager.exe";
const MARK: &str = "\n<!-- lifemanager-skill:";

/// 今の様子
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Now {
    /// Claude Code のフォルダがない
    NoClaude,
    Missing,
    /// 今のバージョンのもの
    Placed,
    /// 前のバージョンのもの
    Old,
    /// 使う人が作ったか、書き換えたもの
    Theirs,
}

/// スキルの場所と、置いたことの記録
pub struct Skill {
    claude: PathBuf,
    /// インストーラーが一度置いたら作る。このあとスキルがなければ、使う人が削除したので、更新のときに置き直さない
    record: PathBuf,
    exe: PathBuf,
}

impl Skill {
    pub fn here() -> Result<Skill, String> {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let claude = match var("CLAUDE_CONFIG_DIR") {
            Some(d) => d,
            None => var("USERPROFILE").or_else(|| var("HOME")).ok_or("ユーザーのフォルダが分かりませんでした")?.join(".claude"),
        };
        let data = var("APPDATA").ok_or("アプリのデータのフォルダが分かりませんでした")?.join("com.y0zrin.lifemanager");
        let exe = std::env::current_exe().map_err(|e| format!("コマンドの場所が分かりませんでした: {}", e))?;
        Ok(Skill { claude, record: data.join("skill-placed"), exe: exe.with_file_name("lifemanager.exe") })
    }

    pub fn file(&self) -> PathBuf {
        self.claude.join("skills").join("lifemanager").join("SKILL.md")
    }

    /// 置く中身（最後に印を付ける）
    fn text(&self) -> String {
        let exe = self.exe.to_string_lossy().replace('\\', "/");
        let body = SOURCE.replace("\r\n", "\n").replace(USUAL_EXE, &exe);
        let body = body.trim_end();
        format!("{}\n{} {} Life Manager が置いたファイルです。アプリを更新すると新しくなり、アンインストールすると削除されます。書き換えると、そのあとは更新も削除もしません -->\n", body, MARK, hash(body))
    }

    pub fn now(&self) -> Result<Now, String> {
        if !self.claude.is_dir() {
            return Ok(Now::NoClaude);
        }
        match std::fs::read(self.file()) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
                Ok(if !untouched(&text) {
                    Now::Theirs
                } else if text == self.text() {
                    Now::Placed
                } else {
                    Now::Old
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Now::Missing),
            Err(e) => Err(format!("{} を読めませんでした: {}", self.file().display(), e)),
        }
    }

    /// 置くか、新しくする。書いたら true。auto（インストーラー）のときは、使う人が削除したスキルを置き直さない
    pub fn install(&self, auto: bool) -> Result<(Now, bool), String> {
        let now = self.now()?;
        let write = match now {
            Now::Missing => !(auto && self.record.exists()),
            Now::Old => true,
            _ => false,
        };
        if write {
            let file = self.file();
            let why = |e: std::io::Error| format!("{} に書き込めませんでした: {}", file.display(), e);
            std::fs::create_dir_all(file.parent().unwrap()).map_err(why)?;
            std::fs::write(&file, self.text()).map_err(why)?;
        }
        if write || now == Now::Placed {
            self.keep_record();
        }
        Ok((now, write))
    }

    /// 置いたものを外す。外したら true。forget（アンインストーラー）のときは、置いた記録も消す
    pub fn remove(&self, forget: bool) -> Result<(Now, bool), String> {
        let now = self.now()?;
        let ours = matches!(now, Now::Placed | Now::Old);
        if ours {
            let file = self.file();
            std::fs::remove_file(&file).map_err(|e| format!("{} を削除できませんでした: {}", file.display(), e))?;
            // ほかのファイルがあるフォルダは残る
            let _ = std::fs::remove_dir(file.parent().unwrap());
        }
        if forget {
            let _ = std::fs::remove_file(&self.record);
        } else {
            self.keep_record();
        }
        Ok((now, ours))
    }

    /// 書けなくても、次の更新のときにスキルを置き直すだけなので、止めない
    fn keep_record(&self) {
        if let Some(dir) = self.record.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.record, "");
    }
}

/// 印があって、置いたときのままか
fn untouched(text: &str) -> bool {
    let Some((body, mark)) = text.rsplit_once(MARK) else { return false };
    let value = mark.split_whitespace().next().unwrap_or("");
    mark.ends_with("-->\n") && mark.lines().count() == 1 && value == hash(body.trim_end())
}

/// 書き換えられていないかを見分けるための値（FNV-1a）
fn hash(text: &str) -> String {
    let n = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{:016x}", n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(name: &str) -> (PathBuf, Skill) {
        let dir = std::env::temp_dir().join(format!("lm-skill-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Skill { claude: dir.join(".claude"), record: dir.join("data").join("skill-placed"), exe: PathBuf::from("D:\\ツール\\Life Manager\\lifemanager.exe") };
        (dir, s)
    }

    // UT-158（1.1 単体テスト仕様書）: Claude Code がある PC にだけスキルを置き、アンインストールで外す（変更 23）
    #[test]
    fn places_and_removes_the_skill() {
        let (dir, s) = skill("place");
        assert_eq!(s.install(true), Ok((Now::NoClaude, false)));
        assert!(!dir.join(".claude").exists() && !s.record.exists());

        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        assert_eq!(s.install(true), Ok((Now::Missing, true)));
        let text = std::fs::read_to_string(s.file()).unwrap();
        assert!(text.starts_with("---\nname: lifemanager\n") && text.contains("\"D:/ツール/Life Manager/lifemanager.exe\"") && !text.contains("LOCALAPPDATA"));
        assert_eq!(s.now(), Ok(Now::Placed));
        assert_eq!(s.install(true), Ok((Now::Placed, false)));

        // 前のバージョンのものは新しくする（改行が CRLF に変わっていても見分ける）
        let old = "---\nname: lifemanager\n---\n前の手順";
        std::fs::write(s.file(), format!("{}\n{} {} 印 -->\n", old, MARK, hash(old)).replace('\n', "\r\n")).unwrap();
        assert_eq!(s.install(true), Ok((Now::Old, true)));
        assert_eq!(std::fs::read_to_string(s.file()).unwrap(), text);

        assert_eq!(s.remove(true), Ok((Now::Placed, true)));
        assert!(!s.file().parent().unwrap().exists() && dir.join(".claude").exists() && !s.record.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // UT-159: 使う人が作ったもの・書き換えたものには触らない。削除したものは、更新のときに置き直さない
    #[test]
    fn leaves_what_the_user_changed() {
        let (dir, s) = skill("theirs");
        std::fs::create_dir_all(s.file().parent().unwrap()).unwrap();
        for theirs in ["---\nname: lifemanager\n---\n自分の手順\n".to_string(), s.text().replace("## 決まり", "## 自分の決まり"), format!("{}追記\n", s.text())] {
            std::fs::write(s.file(), &theirs).unwrap();
            assert_eq!(s.install(true), Ok((Now::Theirs, false)));
            assert_eq!(s.install(false), Ok((Now::Theirs, false)));
            assert_eq!(s.remove(true), Ok((Now::Theirs, false)));
            assert_eq!(std::fs::read_to_string(s.file()).unwrap(), theirs);
        }
        std::fs::remove_file(s.file()).unwrap();
        assert_eq!(s.install(true), Ok((Now::Missing, true)));
        // 使う人が削除した
        std::fs::remove_file(s.file()).unwrap();
        assert_eq!(s.install(true), Ok((Now::Missing, false)));
        assert_eq!(s.install(false), Ok((Now::Missing, true)));
        // コマンドで外したときも、更新のときに置き直さない
        assert_eq!(s.remove(false), Ok((Now::Placed, true)));
        assert_eq!(s.install(true), Ok((Now::Missing, false)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
