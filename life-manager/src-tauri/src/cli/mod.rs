//! コマンドで使う Life Manager（lifemanager・lm。#308・変更 23）。
//! アプリの処理と同じ関数を、画面なしで呼ぶ。コマンドは表（table）に 1 件ずつ書き、引数の読み取りと使い方の表示は表から作る（spec）。
//! ログインはアプリのものを使う。結果は標準出力に、案内とエラーは標準エラー出力に出す。
//! つながらないときは送信待ちにしない（エラーで終わる）
mod branch;
mod change;
mod folder;
mod payload;
mod project;
mod skill;
mod spec;
mod table;
mod view;

use spec::{Danger, Fail, Parsed};

/// AI に渡す手順。インストーラーが置くスキルと同じ文で、頭の設定（---）だけを外して出す
static GUIDE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| without_front(include_str!("../../resources/skill/SKILL.md")));

fn without_front(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    match text.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n")) {
        Some((_, body)) => body.trim_start().to_string(),
        None => text,
    }
}

/// 1 行を表示する。`| head` のように受け取る側が読むのをやめても、パニックにしない（操作は済んでいるので、結果のとおりに終わる）
fn put(mut to: impl std::io::Write, text: &str) {
    let _ = to.write_all(format!("{}\n", text).as_bytes()).and_then(|_| to.flush());
}

fn say(text: &str) {
    put(std::io::stdout(), text);
}

/// 案内とエラー。渡された引数の値もそのまま出すので、URL に入った鍵はここで隠す（7-42）
fn warn(text: &str) {
    put(std::io::stderr(), &folder::hide_secret(text));
}

/// lifemanager.exe（lm.exe）の入口。終了コードを返す
pub fn main() -> i32 {
    let mut argv = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(a) => argv.push(a),
            Err(_) => {
                warn("引数に、文字として読めないものがあります");
                return 2;
            }
        }
    }
    let all = table::all();
    match spec::parse(&all, &argv) {
        Ok(Parsed::Help(of)) => match spec::help(&all, table::GROUPS, &of) {
            Some(text) => {
                say(text.trim_end_matches('\n'));
                0
            }
            None => finish(Fail::Usage(format!("知らないコマンドです: {}", of))),
        },
        Ok(Parsed::Version) => {
            say(concat!("lifemanager ", env!("CARGO_PKG_VERSION")));
            0
        }
        Ok(Parsed::Run(index, args, json)) => run(all[index], args, json),
        Err(_) if matches!(argv.first().map(String::as_str), Some("login" | "logout")) => {
            finish(Fail::Usage("ログインとログアウトは、アプリの画面で行います（コマンドは、アプリのログインを使います）".into()))
        }
        Err(fail) => finish(fail),
    }
}

fn run(spec: &spec::Spec, args: spec::Args, json: bool) -> i32 {
    if let Some(why) = spec::not_for_local(spec, args.get("--repo").as_deref()) {
        return finish(Fail::Failed(why));
    }
    if spec.danger == Danger::Confirm && !args.has("--yes") {
        let target = args.words.iter().cloned().chain(["--repo", "--folder", "--to", "--name", "--email"].iter().filter_map(|o| args.get(o))).collect::<Vec<_>>().join("・");
        let target = if target.is_empty() { target } else { format!("（{}）", target) };
        return finish(Fail::Confirm(format!(
            "まだ実行していません: {}{}\n元に戻せないか、ほかの人に影響する操作です。実行してよいかを使う人に確認してから、同じコマンドに --yes を付けてください",
            spec.about, target
        )));
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
        Ok(r) => r,
        Err(e) => return finish(Fail::Failed(format!("始められませんでした: {}", e))),
    };
    let result = runtime.block_on((spec.run)(args));
    crate::local::record::flush();
    // アプリの処理は、つながらないと送信待ちに並べて成功を返す。コマンドは終わると送信待ちが消えるので、失敗にする
    if crate::offline::unsent() {
        return finish(Fail::Failed(
            "GitHub につながりませんでした。書き込みが届いたかは分からないので、つながってから、今の状態を確認してやり直してください".into(),
        ));
    }
    match result {
        Ok(reply) => {
            for note in &reply.notes {
                warn(note);
            }
            let out = reply.stdout(json);
            if !out.is_empty() {
                say(&out);
            } else if reply.notes.is_empty() && reply.json.as_array().is_some_and(Vec::is_empty) {
                warn("0 件");
            }
            0
        }
        Err(fail) => finish(fail),
    }
}

/// 失敗を標準エラー出力に出して、終了コードを返す
fn finish(fail: Fail) -> i32 {
    match fail {
        Fail::Usage(message) => {
            warn(&format!("{}\n使い方は lifemanager --help で表示します", message));
            2
        }
        Fail::Failed(message) => {
            warn(&message);
            1
        }
        Fail::Confirm(message) => {
            warn(&message);
            3
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-164: 受け取る側が読むのをやめても、表示の失敗で止まらない（7-41）
    #[test]
    fn a_closed_pipe_does_not_stop_the_command() {
        struct Closed;
        impl std::io::Write for Closed {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
        }
        put(Closed, "表示");
        let mut out = Vec::new();
        put(&mut out, "表示");
        assert_eq!(out, "表示\n".as_bytes());
    }
    use std::collections::{BTreeMap, BTreeSet};

    /// アプリの処理の名前（lib.rs の generate_handler! に並べたもの）
    fn handlers() -> BTreeSet<String> {
        let source = include_str!("../lib.rs");
        let start = source.find("generate_handler![").unwrap() + "generate_handler![".len();
        let end = start + source[start..].find(']').unwrap();
        source[start..end]
            .lines()
            .map(|l| l.split("//").next().unwrap_or("").trim().trim_end_matches(','))
            .filter(|l| !l.is_empty())
            .map(|l| l.rsplit("::").next().unwrap_or(l).to_string())
            .collect()
    }

    // UT-134（1.1 単体テスト仕様書）: アプリの処理は、全部コマンドの表にあるか、わけを書いて外してある（変更 23）
    #[test]
    fn every_app_command_is_in_the_table_or_excluded() {
        let handlers = handlers();
        assert!(handlers.len() > 200, "{}", handlers.len());
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for s in table::all() {
            for c in s.covers {
                assert!(handlers.contains(*c), "{} の {} は、アプリの処理にありません", s.name, c);
                assert!(seen.insert(c.to_string(), s.name.to_string()).is_none(), "{} が 2 つのコマンドにあります", c);
            }
        }
        for (name, why) in table::EXCLUDED {
            assert!(handlers.contains(*name) && !why.is_empty(), "{}", name);
            assert!(!seen.contains_key(*name), "{} は、コマンドにも除外にもあります", name);
        }
        let excluded: BTreeSet<&str> = table::EXCLUDED.iter().map(|(n, _)| *n).collect();
        let missing: Vec<&String> = handlers.iter().filter(|h| !seen.contains_key(*h) && !excluded.contains(h.as_str())).collect();
        assert!(missing.is_empty(), "コマンドの表にない処理: {:?}（コマンドを作るか、table::EXCLUDED にわけを書く）", missing);
    }

    // UT-135: 表の中が食い違っていない（名前が重ならない・分野の説明がある・書き込むコマンドが読むだけになっていない）
    #[test]
    fn the_table_is_consistent() {
        let all = table::all();
        let names: BTreeSet<&str> = all.iter().map(|s| s.name).collect();
        assert_eq!(names.len(), all.len());
        for s in &all {
            let group = s.name.split(' ').next().unwrap();
            assert!(table::GROUPS.iter().any(|(g, _)| *g == group), "{} の分野の説明がありません", s.name);
            assert!(s.name.split(' ').count() <= 2 && !s.about.is_empty());
            let opts: BTreeSet<&str> = s.opts.iter().map(|o| o.name).collect();
            assert_eq!(opts.len(), s.opts.len(), "{} のオプションが重なっています", s.name);
            assert!(s.opts.iter().all(|o| o.name.starts_with("--") && !["--json", "--yes", "--help"].contains(&o.name)), "{}", s.name);
            let writes = ["create", "edit", "delete", "close", "comment", "save", "add", "remove", "set"].iter().any(|w| s.name.ends_with(&format!(" {}", w)));
            assert!(!writes || s.danger != Danger::Read, "{} は書き込むのに、読むだけになっています", s.name);
        }
    }

    #[test]
    fn the_guide_has_no_front_matter() {
        assert_eq!(without_front("---\r\nname: x\r\n---\r\n\r\n# 題\r\n"), "# 題\n");
        assert!(GUIDE.starts_with("# "));
    }

    // UT-160: AI に渡す手順の例は、そのまま実行できるコマンドになっている。GitHub にしかない分野の名前が、分野の一覧にある
    #[test]
    fn every_example_in_the_guide_is_a_real_command() {
        let all = table::all();
        let mut seen = 0;
        for line in GUIDE.lines().filter_map(|l| l.strip_prefix("lifemanager ")) {
            // 引用符の中の空白では分けない
            let mut words = vec![String::new()];
            let mut quoted = false;
            for c in line.chars() {
                match c {
                    '\'' => quoted = !quoted,
                    ' ' if !quoted => words.push(String::new()),
                    c => words.last_mut().unwrap().push(c),
                }
            }
            if let Err(e) = spec::parse(&all, &words) {
                panic!("手順の例が読めません: lifemanager {}（{:?}）", line, e);
            }
            seen += 1;
        }
        assert!(seen > 10, "{} 件", seen);
        for (group, _) in spec::GITHUB_ONLY {
            assert!(table::GROUPS.iter().any(|(g, _)| *g == group), "{} という分野はありません", group);
        }
    }
}
