//! コマンドの表の形と、引数の読み取り・使い方の表示。
//! コマンドは表（Spec）に 1 件ずつ書き、引数の読み取り・--help・commands --json は、その表から作る（変更 23）
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;

pub type Run = Pin<Box<dyn Future<Output = Result<Reply, Fail>>>>;

/// 元に戻せるか
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Danger {
    /// 読むだけ
    Read,
    /// 書き込む
    Write,
    /// 元に戻せない、またはほかの人に影響する。--yes がないと実行しない
    Confirm,
}

impl Danger {
    fn name(self) -> &'static str {
        match self {
            Danger::Read => "read",
            Danger::Write => "write",
            Danger::Confirm => "confirm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// 値を取らない
    Flag,
    /// 1 回だけ
    One,
    /// 必ず 1 回
    Required,
    /// 何回でも
    Many,
}

/// オプション
#[derive(Debug, Clone, Copy)]
pub struct Opt {
    pub name: &'static str,
    /// 値の名前（使い方に出す）
    pub value: &'static str,
    pub help: &'static str,
    pub kind: Kind,
}

pub const fn flag(name: &'static str, help: &'static str) -> Opt {
    Opt { name, value: "", help, kind: Kind::Flag }
}
pub const fn one(name: &'static str, value: &'static str, help: &'static str) -> Opt {
    Opt { name, value, help, kind: Kind::One }
}
pub const fn required(name: &'static str, value: &'static str, help: &'static str) -> Opt {
    Opt { name, value, help, kind: Kind::Required }
}
pub const fn many(name: &'static str, value: &'static str, help: &'static str) -> Opt {
    Opt { name, value, help, kind: Kind::Many }
}

/// プロジェクトを指定するオプション（どれにも同じ説明を出す）
pub const REPO: Opt = required("--repo", "OWNER/REPO", "プロジェクト（lifemanager project list で表示する）");
pub const BODY: Opt = one("--body", "本文", "本文");
pub const BODY_FILE: Opt = one("--body-file", "ファイル", "本文を UTF-8 のファイルから読む（- なら標準入力）");

/// コマンド 1 件
pub struct Spec {
    /// 「issue list」のような名前（1 語か 2 語）
    pub name: &'static str,
    /// 位置で渡す引数（「番号」など。最後が「…」なら何個でも。「[ファイル…]」のように [ ] で囲むと省略できる）
    pub words: &'static [&'static str],
    pub about: &'static str,
    pub opts: &'static [Opt],
    pub danger: Danger,
    /// このコマンドでできる、アプリの処理の名前（generate_handler! の名前。全部あるかをテストで見る）
    #[cfg_attr(not(test), allow(dead_code))]
    pub covers: &'static [&'static str],
    pub run: fn(Args) -> Run,
}

/// 結果
#[derive(Debug, Default)]
pub struct Reply {
    pub json: Value,
    /// --json がないときに標準出力に出す文（None なら json を YAML の形で出す）
    pub text: Option<String>,
    /// 標準エラー出力に出す案内
    pub notes: Vec<String>,
}

impl Reply {
    pub fn json(json: Value) -> Reply {
        Reply { json, ..Reply::default() }
    }

    pub fn text(mut self, text: impl Into<String>) -> Reply {
        self.text = Some(text.into());
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Reply {
        self.notes.push(note.into());
        self
    }

    /// 標準出力に出す字
    pub fn stdout(&self, json: bool) -> String {
        if json {
            return self.json.to_string();
        }
        match &self.text {
            Some(t) => t.clone(),
            None if self.json.is_null() => String::new(),
            // 空の一覧は、案内に「0 件」と出す（mod.rs）
            None if self.json.as_array().is_some_and(Vec::is_empty) => String::new(),
            None => yaml(&self.json),
        }
    }
}

/// 人が読む形（YAML）。日時はこの PC の時刻にする（--json の方は、もとの字のまま）
pub fn yaml(v: &Value) -> String {
    fn local(v: &Value) -> Value {
        match v {
            Value::String(s) if s.len() >= 20 && chrono::DateTime::parse_from_rfc3339(s).is_ok() => json!(super::view::time(v)),
            Value::Array(all) => all.iter().map(local).collect(),
            Value::Object(all) => Value::Object(all.iter().map(|(k, v)| (k.clone(), local(v))).collect()),
            other => other.clone(),
        }
    }
    serde_yaml::to_string(&local(v)).unwrap_or_else(|_| v.to_string()).trim_end().to_string()
}

/// 失敗のわけ。終了コードが変わる
#[derive(Debug, PartialEq)]
pub enum Fail {
    /// 使い方の誤り（2）
    Usage(String),
    /// できなかった（1）
    Failed(String),
    /// --yes がないので実行しなかった（3）
    Confirm(String),
}

impl From<String> for Fail {
    fn from(message: String) -> Fail {
        Fail::Failed(message)
    }
}

impl From<&str> for Fail {
    fn from(message: &str) -> Fail {
        Fail::Failed(message.to_string())
    }
}

pub fn usage<T>(message: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Usage(message.into()))
}

/// 読んだ引数
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Args {
    pub words: Vec<String>,
    flags: Vec<String>,
    values: Vec<(String, String)>,
}

impl Args {
    pub fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }

    pub fn get(&self, name: &str) -> Option<String> {
        self.values.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
    }

    /// Kind::Required のオプション（読み取りのときに、あることを確認してある）
    pub fn need(&self, name: &str) -> String {
        self.get(name).unwrap_or_default()
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.values.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    }

    /// except のほかに、値のあるオプションがあるか
    pub fn any_value_except(&self, except: &[&str]) -> bool {
        self.values.iter().any(|(n, _)| !except.contains(&n.as_str()))
    }

    /// 番号の引数（#12 でも 12 でもよい）
    pub fn number(&self, index: usize) -> Result<i64, Fail> {
        number_of(&self.words[index])
    }

    /// 数のオプション
    pub fn number_opt(&self, name: &str) -> Result<Option<i64>, Fail> {
        self.get(name).map(|v| number_of(&v)).transpose()
    }
}

pub fn number_of(word: &str) -> Result<i64, Fail> {
    match word.strip_prefix('#').unwrap_or(word).parse::<i64>() {
        Ok(n) if n > 0 => Ok(n),
        _ => usage(format!("番号は 1 以上の数で指定してください（{} は使えません）", word)),
    }
}

/// 引数（プログラムの名前は除く）から分かったこと
#[derive(Debug, PartialEq)]
pub enum Parsed {
    /// 使い方を出す（名前の途中まで。空なら全体）
    Help(String),
    Version,
    /// 表の何番目か・引数・JSON で出すか
    Run(usize, Args, bool),
}

/// どのコマンドでも使えるオプション
const COMMON: [&str; 4] = ["--json", "--help", "-h", "--yes"];

pub fn parse(table: &[&Spec], argv: &[String]) -> Result<Parsed, Fail> {
    // 先頭の、オプションでない語（最大 2 つ）からコマンドを決める
    let heads: Vec<&str> = argv.iter().map(String::as_str).take_while(|a| !a.starts_with('-')).take(2).collect();
    let wants_help = argv.iter().any(|a| a == "--help" || a == "-h");
    if argv.iter().any(|a| a == "--version" || a == "-V") && heads.is_empty() || heads == ["version"] {
        return Ok(Parsed::Version);
    }
    if heads.is_empty() {
        return match argv.iter().find(|a| !COMMON.contains(&a.as_str())) {
            Some(other) => usage(format!("知らないオプションです: {}", other)),
            None => Ok(Parsed::Help(String::new())),
        };
    }
    if heads[0] == "help" {
        return Ok(Parsed::Help(argv[1..].iter().filter(|a| !a.starts_with('-')).cloned().collect::<Vec<_>>().join(" ")));
    }
    // 「タスク」は issue でも task でもよい
    let first = if heads[0] == "task" { "issue" } else { heads[0] };
    let two = heads.get(1).map(|second| format!("{} {}", first, second));
    let found = table.iter().position(|s| Some(s.name) == two.as_deref()).map(|i| (i, 2)).or_else(|| table.iter().position(|s| s.name == first).map(|i| (i, 1)));
    let Some((index, used)) = found else {
        let group = format!("{} ", first);
        let names: Vec<&str> = table.iter().filter_map(|s| s.name.strip_prefix(&group)).collect();
        if names.is_empty() {
            return usage(format!("知らないコマンドです: {}", heads.join(" ")));
        }
        if heads.len() == 1 {
            return Ok(Parsed::Help(first.to_string()));
        }
        return usage(format!("{} で使えるのは {} です（{} はありません）", first, names.join("・"), heads[1]));
    };
    let spec = table[index];
    if wants_help {
        return Ok(Parsed::Help(spec.name.to_string()));
    }
    let (args, json) = read_options(spec, &argv[used..])?;
    check_words(spec, &args)?;
    Ok(Parsed::Run(index, args, json))
}

fn read_options(spec: &Spec, rest: &[String]) -> Result<(Args, bool), Fail> {
    let mut args = Args::default();
    let mut json = false;
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        i += 1;
        if !arg.starts_with('-') || arg == "-" {
            args.words.push(arg.to_string());
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg, None),
        };
        let opt = spec.opts.iter().find(|o| o.name == name);
        let is_flag = COMMON.contains(&name) || opt.is_some_and(|o| o.kind == Kind::Flag);
        if is_flag {
            if inline.is_some() {
                return usage(format!("{} は値を取りません", name));
            }
            json |= name == "--json";
            args.flags.push(name.to_string());
            continue;
        }
        let Some(opt) = opt else {
            return usage(format!("{} では {} を使えません", spec.name, name));
        };
        let value = match inline {
            Some(v) => v,
            None => {
                let Some(v) = rest.get(i) else { return usage(format!("{} の値がありません", name)) };
                i += 1;
                v.clone()
            }
        };
        if opt.kind != Kind::Many && args.get(name).is_some() {
            return usage(format!("{} は 1 回だけ指定してください", name));
        }
        args.values.push((name.to_string(), value));
    }
    for opt in spec.opts.iter().filter(|o| o.kind == Kind::Required) {
        match args.get(opt.name) {
            None => return usage(format!("{} {}（{}）を指定してください", opt.name, opt.value, opt.help)),
            Some(v) if v.trim().is_empty() => return usage(format!("{} が空です", opt.name)),
            Some(_) => {}
        }
    }
    Ok((args, json))
}

fn check_words(spec: &Spec, args: &Args) -> Result<(), Fail> {
    let endless = spec.words.last().is_some_and(|w| w.trim_end_matches(']').ends_with('…'));
    if args.words.len() < spec.words.iter().filter(|w| !w.starts_with('[')).count() {
        return usage(format!("{} を指定してください（{}）", spec.words[args.words.len()], line_of(spec)));
    }
    if args.words.len() > spec.words.len() && !endless {
        return usage(format!("余分な引数があります: {}（空白の入る値は引用符で囲んでください）", args.words[spec.words.len()]));
    }
    Ok(())
}

// --- 使い方の表示 ---

/// 「lifemanager issue show 番号 --repo OWNER/REPO [オプション]」
fn line_of(spec: &Spec) -> String {
    let mut out = format!("lifemanager {}", spec.name);
    for w in spec.words {
        out.push_str(&format!(" {}", w));
    }
    for o in spec.opts.iter().filter(|o| o.kind == Kind::Required) {
        out.push_str(&format!(" {} {}", o.name, o.value));
    }
    if spec.opts.iter().any(|o| o.kind != Kind::Required) {
        out.push_str(" [オプション]");
    }
    out
}

fn group_of(spec: &Spec) -> &'static str {
    spec.name.split(' ').next().unwrap_or(spec.name)
}

/// GitHub にしかないものの分野（この PC だけのプロジェクトでは使えない）と、代わりの方法
pub const GITHUB_ONLY: [(&str, &str); 6] = [
    ("pull", "ブランチの取り込みは、work back で戻ってから git merge ブランチ で行います"),
    ("actions", ""),
    ("release", ""),
    ("team", ""),
    ("activity", "自分のタスクは issue list --assignee @me、したことは git log で表示できます"),
    ("history", "コミットは git log で表示できます"),
];

fn github_only(group: &str) -> Option<&'static str> {
    GITHUB_ONLY.iter().find(|(g, _)| *g == group).map(|(_, instead)| *instead)
}

/// この PC だけのプロジェクトで使えないコマンドなら、断る文
pub fn not_for_local(spec: &Spec, repo: Option<&str>) -> Option<String> {
    let owner = repo?.split('/').next()?;
    if !crate::local::is_local(owner) {
        return None;
    }
    let group = group_of(spec);
    let instead = github_only(group)?;
    Some(format!("この PC だけのプロジェクトなので、{} のコマンドは使えません{}{}", group, if instead.is_empty() { "" } else { "。" }, instead))
}

/// 分野ごとの説明（全体の使い方に出す順）
pub type Groups = &'static [(&'static str, &'static str)];

pub fn help(table: &[&Spec], groups: Groups, of: &str) -> Option<String> {
    let of = if of == "task" || of.starts_with("task ") { of.replacen("task", "issue", 1) } else { of.to_string() };
    if of.is_empty() {
        return Some(help_all(groups));
    }
    if let Some(spec) = table.iter().find(|s| s.name == of) {
        return Some(help_one(spec));
    }
    let members: Vec<&&Spec> = table.iter().filter(|s| group_of(s) == of).collect();
    if members.is_empty() {
        return None;
    }
    let about = groups.iter().find(|(g, _)| *g == of).map(|(_, a)| *a).unwrap_or("");
    let local = if github_only(&of).is_some() { "（この PC だけのプロジェクトでは使えない）" } else { "" };
    let mut out = format!("{}: {}{}\n\n", of, about, local);
    for s in members {
        out.push_str(&format!("  {}\n      {}{}\n", line_of(s), s.about, mark_of(s)));
    }
    out.push_str(&format!("\n1 つのコマンドの説明: lifemanager {} <操作> --help\n", of));
    Some(out)
}

pub fn mark_of(spec: &Spec) -> &'static str {
    if spec.danger == Danger::Confirm {
        "（--yes が必要）"
    } else {
        ""
    }
}

fn help_all(groups: Groups) -> String {
    let mut out = String::from("lifemanager — Life Manager をコマンドで使う（別名: lm）\n\n使い方: lifemanager <分野> <操作> [番号など] --repo OWNER/REPO [オプション]\n\n分野:\n");
    for (name, about) in groups {
        out.push_str(&format!("  {:<11} {}\n", name, about));
    }
    out.push_str(
        "
AI から使うとき: lifemanager guide（手順）、lifemanager commands --json（全部のコマンドと引数）
分野ごとの説明: lifemanager <分野> --help

共通:
  --json       結果を JSON で出力する
  --yes        元に戻せない操作を実行する（付けないと、何が起きるかを表示して終わる）
  --help       説明を表示する
  --version    バージョンを表示する

ログインは、アプリのログインを使う。結果は標準出力に、案内とエラーは標準エラー出力に出す。
終了コード: 0 成功、1 失敗、2 使い方の誤り、3 --yes が必要
",
    );
    out
}

fn help_one(spec: &Spec) -> String {
    let mut out = format!("{}{}\n\n使い方: {}\n", spec.about, mark_of(spec), line_of(spec));
    if !spec.opts.is_empty() {
        out.push_str("\nオプション:\n");
        for o in spec.opts {
            let head = if o.value.is_empty() { o.name.to_string() } else { format!("{} {}", o.name, o.value) };
            let more = match o.kind {
                Kind::Required => "（必須）",
                Kind::Many => "（何回でも）",
                _ => "",
            };
            out.push_str(&format!("  {}\n      {}{}\n", head, o.help, more));
        }
    }
    out.push_str("\n共通:\n");
    if spec.danger == Danger::Confirm {
        out.push_str("  --yes\n      実行する（付けないと、何が起きるかを表示して終わる）\n");
    }
    out.push_str("  --json\n      結果を JSON で出力する\n");
    if github_only(group_of(spec)).is_some() {
        out.push_str("\nこの PC だけのプロジェクトでは使えない\n");
    }
    out
}

/// 全部のコマンド（commands --json。AI が一度に読む）
pub fn describe(table: &[&Spec]) -> Value {
    Value::Array(
        table
            .iter()
            .map(|s| {
                json!({
                    "command": s.name,
                    "args": s.words,
                    "about": s.about,
                    "effect": s.danger.name(),
                    "github_only": github_only(group_of(s)).is_some(),
                    "usage": line_of(s),
                    "options": s.opts.iter().map(|o| json!({
                        "name": o.name,
                        "value": if o.value.is_empty() { Value::Null } else { json!(o.value) },
                        "help": o.help,
                        "required": o.kind == Kind::Required,
                        "repeat": o.kind == Kind::Many,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    // UT-129（1.1 単体テスト仕様書）: コマンドの引数を、表のとおりに読む（変更 23）
    use super::*;

    fn nothing(_: Args) -> Run {
        Box::pin(async { Ok(Reply::default()) })
    }

    const TEST: &[Spec] = &[
        Spec { name: "issue list", words: &[], about: "一覧", opts: &[REPO, many("--label", "ラベル", "ラベル"), flag("--overdue", "期限切れ")], danger: Danger::Read, covers: &[], run: nothing },
        Spec { name: "issue show", words: &["番号"], about: "中身", opts: &[REPO], danger: Danger::Read, covers: &[], run: nothing },
        Spec { name: "issue comment", words: &["番号"], about: "コメント", opts: &[REPO, BODY], danger: Danger::Write, covers: &[], run: nothing },
        Spec { name: "git stage", words: &["ファイル…"], about: "ステージ", opts: &[], danger: Danger::Write, covers: &[], run: nothing },
        Spec { name: "git diff", words: &["[ファイル…]"], about: "差分", opts: &[], danger: Danger::Read, covers: &[], run: nothing },
        Spec { name: "status", words: &[], about: "状態", opts: &[], danger: Danger::Read, covers: &[], run: nothing },
    ];

    fn table() -> Vec<&'static Spec> {
        TEST.iter().collect()
    }

    fn read(line: &str) -> Result<Parsed, Fail> {
        parse(&table(), &line.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    // UT-161: GitHub にしかない分野は、この PC だけのプロジェクトでは断る。人が読む表示の日時は、この PC の時刻
    #[test]
    fn refuses_github_only_commands_and_shows_local_times() {
        let spec = |name| Spec { name, words: &[], about: "", opts: &[], danger: Danger::Read, covers: &[], run: nothing };
        let why = not_for_local(&spec("pull list"), Some("_local/a")).unwrap();
        assert!(why.contains("pull") && why.contains("git merge"));
        assert_eq!(not_for_local(&spec("pull list"), Some("o/r")), None);
        assert_eq!(not_for_local(&spec("issue list"), Some("_local/a")), None);
        assert_eq!(not_for_local(&spec("team repos"), None), None);
        let at = "2026-12-22T10:00:00Z";
        let shown = yaml(&json!({ "a": [{ "at": at }], "due": "2026-12-25" }));
        assert!(!shown.contains(at) && shown.contains(&super::super::view::time(&json!(at))) && shown.contains("2026-12-25"));
        assert!(Reply::json(json!({ "at": at })).stdout(true).contains(at));
        assert_eq!(Reply::json(json!([])).stdout(false), "");
    }

    #[test]
    fn finds_the_command_and_its_options() {
        let Parsed::Run(0, args, json) = read("issue list --repo o/r --label a --label=b --overdue --json").unwrap() else { panic!() };
        assert!(json && args.has("--overdue"));
        assert_eq!((args.need("--repo"), args.all("--label")), ("o/r".to_string(), vec!["a".to_string(), "b".to_string()]));
        // 番号は、オプションの後ろでもよい。task は issue と同じ
        let Parsed::Run(1, args, false) = read("task show --repo o/r #12").unwrap() else { panic!() };
        assert_eq!(args.number(0), Ok(12));
        assert!(matches!(read("git stage a.txt b.txt").unwrap(), Parsed::Run(3, a, _) if a.words.len() == 2));
        // 省略できる引数
        assert!(matches!(read("git diff").unwrap(), Parsed::Run(4, a, _) if a.words.is_empty()));
        assert!(matches!(read("git diff a.txt b.txt").unwrap(), Parsed::Run(4, a, _) if a.words.len() == 2));
        assert!(matches!(read("status").unwrap(), Parsed::Run(5, _, false)));
    }

    #[test]
    fn keeps_spaces_and_newlines_in_values() {
        let argv: Vec<String> = ["issue", "comment", "5", "--repo", "o/r", "--body", "- 1 行目\r\n\r\n"].iter().map(|s| s.to_string()).collect();
        let Parsed::Run(2, args, _) = parse(&table(), &argv).unwrap() else { panic!() };
        assert_eq!(args.get("--body").as_deref(), Some("- 1 行目\r\n\r\n"));
    }

    #[test]
    fn shows_help_where_it_was_asked() {
        assert_eq!(read(""), Ok(Parsed::Help("".into())));
        assert_eq!(read("--help"), Ok(Parsed::Help("".into())));
        assert_eq!(read("issue"), Ok(Parsed::Help("issue".into())));
        assert_eq!(read("issue --help"), Ok(Parsed::Help("issue".into())));
        assert_eq!(read("issue show --help"), Ok(Parsed::Help("issue show".into())));
        assert_eq!(read("help issue show"), Ok(Parsed::Help("issue show".into())));
        assert_eq!(read("--version"), Ok(Parsed::Version));
        let groups: Groups = &[("issue", "タスク")];
        assert!(help(&table(), groups, "issue").unwrap().contains("issue show 番号 --repo OWNER/REPO"));
        assert!(help(&table(), groups, "task show").unwrap().starts_with("中身"));
        assert!(help(&table(), groups, "nope").is_none());
    }

    #[test]
    fn rejects_wrong_usage() {
        for line in [
            "issue list",
            "issue list --repo",
            "issue list --repo o/r --repo o/s",
            "issue list --repo o/r --title t",
            "issue list --repo o/r extra",
            "issue list --repo o/r --overdue=1",
            "issue show --repo o/r",
            "issue delete 1 --repo o/r",
            "git stage",
            "status --repo o/r",
            "nope",
            "--nope",
        ] {
            assert!(matches!(read(line), Err(Fail::Usage(_))), "{}", line);
        }
        assert!(number_of("0").is_err() && number_of("x").is_err() && number_of("-1").is_err());
    }
}
