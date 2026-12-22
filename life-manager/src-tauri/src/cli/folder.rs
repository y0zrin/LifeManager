//! git のコマンドが動かすフォルダ（--repo の作業フォルダか、--folder）を決める。
//! 違うリポジトリのフォルダと、リポジトリの中のフォルダでは実行しない（意図しない場所にコミットや破棄をしないため）
use super::project::parse_repo;
use super::spec::{one, usage, Args, Fail, Opt, Reply};
use super::table::project::{existing_folder, folder_by};
use crate::git::commands as git;
use crate::git::runner::GitRun;
use serde_json::json;
use std::path::Path;

pub const IN_REPO: Opt = one("--repo", "OWNER/REPO", "プロジェクト（project folder で決めた作業フォルダを使う。--folder とどちらか 1 つを指定する）");
pub const IN_FOLDER: Opt = one("--folder", "フォルダ", "git のフォルダ（プロジェクトにしていないとき、--repo の代わりに指定する）");

pub struct Place {
    pub folder: String,
    /// この PC だけのプロジェクト（GitHub とはやりとりしない）
    pub local: bool,
}

impl Place {
    pub async fn open(args: &Args) -> Result<Place, Fail> {
        match (args.get("--repo"), args.get("--folder")) {
            (Some(_), Some(_)) => usage("--repo と --folder は、どちらか 1 つを指定してください"),
            (None, None) => usage("--repo OWNER/REPO か --folder フォルダ を指定してください"),
            (Some(full), None) => {
                let (owner, repo) = parse_repo(&full)?;
                Place::of(&owner, &repo).await
            }
            (None, Some(f)) => {
                let path = existing_folder(&f)?;
                let found = git::git_check_folder(path.clone(), String::new(), String::new()).await?;
                top_only(&path, found.is_repo, &found.top_level).await?;
                Ok(Place { folder: path, local: false })
            }
        }
    }

    /// プロジェクトの作業フォルダ
    pub async fn of(owner: &str, repo: &str) -> Result<Place, Fail> {
        let full = format!("{}/{}", owner, repo);
        let local = crate::local::is_local(owner);
        let Some(path) = folder_by(owner, repo)? else {
            return Err(format!("{} の作業フォルダが決まっていません。クローンしてあれば project folder --repo {} --set フォルダ で決め、なければ git clone {} --to 親のフォルダ で作ってください", full, full, full).into());
        };
        let found = git::git_check_folder(path.clone(), owner.to_string(), repo.to_string()).await?;
        if local || !found.is_repo {
            top_only(&path, found.is_repo, &found.top_level).await?;
        }
        if !found.matches_project {
            return Err(format!(
                "{} は、{} のリポジトリではありません（origin: {}）。project folder --repo {} --set で正しいフォルダを決めてください",
                path,
                full,
                found.remote_url.map(|u| hide_secret(&u)).unwrap_or_else(|| "なし".into()),
                full
            )
            .into());
        }
        Ok(Place { folder: if local { path } else { found.top_level }, local })
    }

    pub fn at(&self) -> String {
        self.folder.clone()
    }

    /// GitHub とやりとりするコマンドの初めに呼ぶ
    pub fn github(&self) -> Result<(), Fail> {
        if self.local {
            return Err("この PC だけのプロジェクトなので、GitHub とはやりとりできません（project migrate で GitHub へ移せます）".into());
        }
        Ok(())
    }

    /// git の失敗。競合で止まったときは、直し方を付ける
    pub async fn stopped(&self, e: String) -> Fail {
        let e = explain(&e);
        let Ok(st) = git::git_status(self.at()).await else { return e.into() };
        if !st.conflicted {
            return e.into();
        }
        let files: Vec<&str> = st.files.iter().filter(|f| f.staged == "U").map(|f| f.path.as_str()).collect();
        let last = match st.operation {
            Some(_) => "全部直したら git continue で先へ進めます。始める前に戻すときは git abort です",
            None => "退避を戻したときの競合なので、退避は残っています。全部直したら git stash-drop で退避を削除します",
        };
        format!("{}\n\n競合しました: {}\ngit conflicts で場所を読み、ファイルを直してから git resolve ファイル --edited を実行します。{}", e, files.join("・"), last).into()
    }

    /// git の結果
    pub fn ran(&self, run: GitRun, note: impl Into<String>) -> Reply {
        let (command, output) = (hide_secret(&run.command), hide_secret(run.output.trim_end()));
        let note = note.into();
        // 出力がなければ案内だけを出す（案内もなければ、実行した git のコマンド）
        let text = if output.is_empty() && note.is_empty() { command.clone() } else { output.clone() };
        let mut reply = Reply::json(json!({ "folder": self.folder, "command": command, "output": output })).text(text);
        if !note.is_empty() {
            reply = reply.note(note);
        }
        reply
    }
}

/// リポジトリのいちばん上のフォルダか
async fn top_only(path: &str, is_repo: bool, top: &str) -> Result<(), Fail> {
    if !is_repo {
        // Git が入っていないときも、リポジトリではないと返る
        git::git_version().await?;
        return Err(format!("{} は git のリポジトリではありません（git init --folder \"{}\" で始められます）", path, path).into());
    }
    let real = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|_| Path::new(p).to_path_buf());
    if real(path) != real(top) {
        return Err(format!("{} は、リポジトリ {} の中のフォルダです。--folder でリポジトリのいちばん上のフォルダを指定してください", path, top).into());
    }
    Ok(())
}

/// URL に入ったパスワードと、GitHub のトークンを隠す（https://名前:パスワード@… → https://***@…、ghp_… → ***）。アカウントの名前だけなら残す
pub fn hide_secret(text: &str) -> String {
    hide_tokens(&hide_in_urls(text))
}

const TOKEN_HEADS: [&str; 6] = ["github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_"];

/// GitHub のトークンの形の言葉（頭の決まった字のあとに、英数字か _ が 16 字以上）を *** にする（7-43）
fn hide_tokens(text: &str) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = TOKEN_HEADS.iter().filter_map(|h| rest.find(h)).min() {
        let (before, tail) = rest.split_at(i);
        out.push_str(before);
        let end = tail.find(|c: char| !word(c)).unwrap_or(tail.len());
        let head = TOKEN_HEADS.iter().find(|h| tail.starts_with(**h)).map_or(0, |h| h.len());
        out.push_str(if end - head >= 16 { "***" } else { &tail[..end] });
        rest = &tail[end..];
    }
    out + rest
}

fn hide_in_urls(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        let end = tail.find(|c: char| c == '/' || c.is_whitespace() || "\"'<>".contains(c)).unwrap_or(tail.len());
        rest = tail;
        if let Some(at) = tail[..end].rfind('@').filter(|at| is_secret(&tail[..*at])) {
            out.push_str("***");
            rest = &tail[at..];
        }
    }
    out.push_str(rest);
    out
}

/// URL の @ の前が、アカウントの名前だけでない
fn is_secret(user: &str) -> bool {
    user.contains(':') || TOKEN_HEADS.iter().any(|p| user.starts_with(p))
}

/// パスワードやトークンの入った URL は受け取らない（コマンドの引数は、ほかのプログラムから読めるため）
pub fn no_secret(url: &str) -> Result<(), Fail> {
    if hide_secret(url) != url {
        return usage("パスワードやトークンの入った URL は使えません。鍵のない URL を指定してください（ログインは、アプリのものか、この PC の git のものを使います）");
    }
    Ok(())
}

/// git のエラーを、コマンドで直せる文にする（アプリの画面の場所を書いた案内は、コマンドの名前に替える）
pub fn explain(e: &str) -> String {
    let mut out = hide_secret(e)
        .replace("設定（接続）の「作業フォルダ」にある「使う準備を確かめる」から決められます", "git set-identity で決められます")
        .replace("→ 「このブランチに切り替える」→ プルで取り込みます", "→ このブランチに切り替えてから、プルで取り込みます");
    if out.contains("nothing to commit") || out.contains("no changes added to commit") || out.contains("nothing added to commit") {
        out.push_str("\n→ ステージした変更がありません。git stage で選ぶか、git commit に --all を付けてください");
    }
    if ["not something we can merge", "invalid upstream", "unknown revision"].iter().any(|x| out.contains(x)) {
        out.push_str("\n→ この PC にないブランチかコミットです。GitHub のブランチは、git fetch のあとに origin/ブランチ と指定します");
    }
    if out.contains("Repository not found") || out.contains("denied to") || out.contains("returned error: 403") {
        out.push_str("\n→ アプリのアカウントで GitHub とやりとりするときは、git use-account を実行します");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-150（1.1 単体テスト仕様書）: URL の中のパスワードとトークンを出さない・受け取らない（変更 23）
    #[test]
    fn hides_passwords_in_urls() {
        assert_eq!(hide_secret("https://a:pw@github.com/o/r.git"), "https://***@github.com/o/r.git");
        assert_eq!(hide_secret("git clone https://ghp_abc@github.com/o/r \"D:\\x\" && git push http://u:p@h/x"), "git clone https://***@github.com/o/r \"D:\\x\" && git push http://***@h/x");
        for same in ["https://y0zrin@github.com/o/r.git", "https://github.com/o/r@v1", "git@github.com:o/r.git", "https://github.com", "日本語://"] {
            assert_eq!(hide_secret(same), same);
        }
        assert!(no_secret("https://u:p@example.com/x.git").is_err() && no_secret("o/r").is_ok());
        // URL の外のトークンも隠す。ファイルの名前などの短い言葉は残す（7-43）
        let token = "ghp_0123456789abcdefghijABCDEFGHIJ012345";
        assert_eq!(hide_secret(&format!("（{} は使えません）https://x/{}", token, token)), "（*** は使えません）https://x/***");
        assert_eq!(hide_secret("github_pat_11ABCDEFG0abcdefgh_xyz ghp_note.md"), "*** ghp_note.md");
        assert!(no_secret(token).is_err());
    }

    #[test]
    fn explains_with_commands() {
        assert!(explain("→ 設定（接続）の「作業フォルダ」にある「使う準備を確かめる」から決められます").contains("git set-identity"));
        assert!(explain("fatal: repository 'https://u:p@github.com/o/r/' not found\nremote: Repository not found.").contains("git use-account"));
        assert!(!explain("fatal: unable to access 'https://u:pw@github.com/'").contains("pw"));
    }
}
