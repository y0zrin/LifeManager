//! コマンドの引数を読む（コマンドが少ないので clap は使わない）
use std::path::PathBuf;

/// 書き込む先のリポジトリ
#[derive(Debug, Clone, PartialEq)]
pub struct Repo {
    pub owner: String,
    pub name: String,
}

impl Repo {
    pub fn full(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// 本文をどこから受け取るか
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    None,
    Text(String),
    File(PathBuf),
    Stdin,
}

/// タスクの閉じ方
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CloseReason {
    Completed,
    NotPlanned,
}

impl CloseReason {
    /// GitHub の state_reason
    pub fn api(self) -> &'static str {
        match self {
            CloseReason::Completed => "completed",
            CloseReason::NotPlanned => "not_planned",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Help,
    Version,
    Login,
    Logout,
    Status {
        refresh: bool,
    },
    Create {
        repo: Repo,
        title: String,
        body: Body,
        kind: Option<String>,
        labels: Vec<String>,
        assignees: Vec<String>,
        milestone: Option<String>,
    },
    Comment {
        repo: Repo,
        number: u32,
        body: Body,
    },
    Close {
        repo: Repo,
        number: u32,
        reason: CloseReason,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Invocation {
    pub command: Command,
    /// 結果を JSON で出力する
    pub json: bool,
}

/// 値を取らないオプション
const FLAGS: [&str; 6] = ["--json", "--help", "-h", "--version", "-V", "--refresh"];
/// 値を取るオプション
const VALUED: [&str; 9] = ["--repo", "--title", "--body", "--body-file", "--type", "--label", "--assignee", "--milestone", "--reason"];

/// 読んだオプション（同じものを何回も書けるのは --label と --assignee）
#[derive(Default)]
struct Options {
    flags: Vec<String>,
    values: Vec<(String, String)>,
}

impl Options {
    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }

    fn one(&self, name: &str) -> Result<Option<String>, String> {
        let found: Vec<&String> = self.values.iter().filter(|(n, _)| n == name).map(|(_, v)| v).collect();
        match found.as_slice() {
            [] => Ok(None),
            [v] => Ok(Some((*v).clone())),
            _ => Err(format!("{} は 1 回だけ指定してください", name)),
        }
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.values.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    }

    /// そのコマンドで使えないオプションがあればエラーにする
    fn only(&self, allowed: &[&str], command: &str) -> Result<(), String> {
        let names = self.flags.iter().chain(self.values.iter().map(|(n, _)| n));
        for name in names {
            if !["--json", "--help", "-h"].contains(&name.as_str()) && !allowed.contains(&name.as_str()) {
                return Err(format!("{} では {} を使えません", command, name));
            }
        }
        Ok(())
    }
}

/// 引数（プログラムの名前は除く）を読む。Err は使い方の誤り（何が違うかの文）
pub fn parse(args: &[String]) -> Result<Invocation, String> {
    let mut words: Vec<&str> = Vec::new();
    let mut opts = Options::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        i += 1;
        if !arg.starts_with('-') || arg == "-" {
            words.push(arg);
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg, None),
        };
        if FLAGS.contains(&name) {
            if inline.is_some() {
                return Err(format!("{} は値を取りません", name));
            }
            opts.flags.push(name.to_string());
        } else if VALUED.contains(&name) {
            let value = match inline {
                Some(v) => v,
                None => {
                    let v = args.get(i).ok_or_else(|| format!("{} の値がありません", name))?;
                    i += 1;
                    v.clone()
                }
            };
            opts.values.push((name.to_string(), value));
        } else {
            return Err(format!("知らないオプションです: {}", name));
        }
    }

    let json = opts.has("--json");
    let help = opts.has("--help") || opts.has("-h");
    if words == ["help"] || help {
        return Ok(Invocation { command: Command::Help, json });
    }
    if opts.has("--version") || opts.has("-V") || words == ["version"] {
        return Ok(Invocation { command: Command::Version, json });
    }
    if words.is_empty() {
        return Ok(Invocation { command: Command::Help, json });
    }

    let command = match words.as_slice() {
        ["login"] => {
            opts.only(&[], "login")?;
            Command::Login
        }
        ["logout"] => {
            opts.only(&[], "logout")?;
            Command::Logout
        }
        ["status"] => {
            opts.only(&["--refresh"], "status")?;
            Command::Status { refresh: opts.has("--refresh") }
        }
        ["issue", "create"] => {
            opts.only(&["--repo", "--title", "--body", "--body-file", "--type", "--label", "--assignee", "--milestone"], "issue create")?;
            let title = opts.one("--title")?.ok_or("--title（タスクの題）を指定してください")?;
            if title.trim().is_empty() {
                return Err("--title が空です".into());
            }
            Command::Create {
                repo: repo_of(&opts)?,
                title,
                body: body_of(&opts)?,
                kind: opts.one("--type")?.map(|t| t.strip_prefix("種別:").unwrap_or(&t).to_string()),
                labels: opts.all("--label"),
                assignees: opts.all("--assignee"),
                milestone: opts.one("--milestone")?,
            }
        }
        ["issue", "comment", n] => {
            opts.only(&["--repo", "--body", "--body-file"], "issue comment")?;
            let body = body_of(&opts)?;
            if body == Body::None {
                return Err("--body か --body-file（コメントの本文）を指定してください".into());
            }
            Command::Comment { repo: repo_of(&opts)?, number: number_of(n)?, body }
        }
        ["issue", "close", n] => {
            opts.only(&["--repo", "--reason"], "issue close")?;
            let reason = match opts.one("--reason")?.as_deref() {
                None | Some("completed") => CloseReason::Completed,
                Some("not-planned") | Some("not_planned") => CloseReason::NotPlanned,
                Some(other) => return Err(format!("--reason は completed か not-planned です（{} は使えません）", other)),
            };
            Command::Close { repo: repo_of(&opts)?, number: number_of(n)?, reason }
        }
        ["issue", "comment"] | ["issue", "close"] => return Err("タスクの番号を指定してください（例: issue close --repo owner/repo 12）".into()),
        _ => return Err(format!("知らないコマンドです: {}", words.join(" "))),
    };
    Ok(Invocation { command, json })
}

fn repo_of(opts: &Options) -> Result<Repo, String> {
    let full = opts.one("--repo")?.ok_or("--repo owner/repo（書き込む先のリポジトリ）を指定してください")?;
    match full.split_once('/') {
        Some((owner, name)) if valid_name(owner) && valid_name(name) => Ok(Repo { owner: owner.to_string(), name: name.to_string() }),
        _ => Err(format!("--repo は owner/repo の形で指定してください（{} は使えません）", full)),
    }
}

/// GitHub のアカウントとリポジトリの名前に使える字か（英数字と - _ .）
fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

fn number_of(word: &str) -> Result<u32, String> {
    word.strip_prefix('#')
        .unwrap_or(word)
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("タスクの番号は 1 以上の数で指定してください（{} は使えません）", word))
}

fn body_of(opts: &Options) -> Result<Body, String> {
    match (opts.one("--body")?, opts.one("--body-file")?) {
        (Some(_), Some(_)) => Err("--body と --body-file は、どちらか 1 つを指定してください".into()),
        (Some(text), None) => Ok(Body::Text(text)),
        (None, Some(path)) if path == "-" => Ok(Body::Stdin),
        (None, Some(path)) => Ok(Body::File(PathBuf::from(path))),
        (None, None) => Ok(Body::None),
    }
}

#[cfg(test)]
mod tests {
    // UT-58（1.1 単体テスト仕様書）: コマンドの引数を読む（#308）
    use super::*;

    fn parse_str(line: &str) -> Result<Invocation, String> {
        parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    fn repo() -> Repo {
        Repo { owner: "o".into(), name: "r.x".into() }
    }

    #[test]
    fn reads_each_command() {
        assert_eq!(parse_str("").unwrap().command, Command::Help);
        assert_eq!(parse_str("--version").unwrap().command, Command::Version);
        assert_eq!(parse_str("login").unwrap().command, Command::Login);
        assert_eq!(parse_str("logout").unwrap().command, Command::Logout);
        assert_eq!(parse_str("status --refresh --json").unwrap(), Invocation { command: Command::Status { refresh: true }, json: true });
        assert_eq!(
            parse_str("issue create --repo o/r.x --title 題 --type 種別:バグ --label a --label=b --assignee @me --milestone 1.1 --body-file -").unwrap().command,
            Command::Create {
                repo: repo(),
                title: "題".into(),
                body: Body::Stdin,
                kind: Some("バグ".into()),
                labels: vec!["a".into(), "b".into()],
                assignees: vec!["@me".into()],
                milestone: Some("1.1".into()),
            }
        );
        assert_eq!(
            parse_str("issue comment #12 --repo o/r.x --body-file note.md --json").unwrap(),
            Invocation { command: Command::Comment { repo: repo(), number: 12, body: Body::File("note.md".into()) }, json: true }
        );
        assert_eq!(parse_str("issue close 3 --repo o/r.x").unwrap().command, Command::Close { repo: repo(), number: 3, reason: CloseReason::Completed });
        assert_eq!(
            parse_str("issue close 3 --repo o/r.x --reason not-planned").unwrap().command,
            Command::Close { repo: repo(), number: 3, reason: CloseReason::NotPlanned }
        );
    }

    #[test]
    fn keeps_spaces_in_values() {
        let args: Vec<String> = ["issue", "comment", "5", "--repo", "o/r", "--body", "1 行目\r\n\r\n"].iter().map(|s| s.to_string()).collect();
        match parse(&args).unwrap().command {
            Command::Comment { body, .. } => assert_eq!(body, Body::Text("1 行目\r\n\r\n".into())),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn rejects_wrong_usage() {
        for line in [
            "issue create --title t",
            "issue create --repo o --title t",
            "issue create --repo o/r/x --title t",
            "issue create --repo o/r",
            "issue create --repo o/r --title t --body a --body-file b",
            "issue create --repo o/r --repo o/s --title t",
            "issue comment 1 --repo o/r",
            "issue comment --repo o/r --body x",
            "issue close 0 --repo o/r",
            "issue close x --repo o/r",
            "issue close 1 --repo o/r --reason later",
            "issue close 1 --repo o/r --title t",
            "status --repo o/r",
            "login --json=1",
            "issue create --repo o/r --title",
            "issue delete 1 --repo o/r",
            "--nope",
        ] {
            assert!(parse_str(line).is_err(), "{}", line);
        }
    }
}
