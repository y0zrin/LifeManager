//! タスクの作業（画面の「作業をする」と同じ流れ）。ブランチとタスクの状態をそろえて変える
use super::git::{find_work_stash, work_stash};
use super::issue::{explain, set_status};
use crate::cli::branch::{branch_name_for, continue_on, number_in};
use crate::cli::folder::{self, Place};
use crate::cli::project::{list, parse, Project};
use crate::cli::spec::{flag, one, required, usage, Args, Danger, Fail, Reply, Spec, REPO};
use crate::cli::view;
use crate::git::commands as git;
use crate::git::runner::run;
use crate::git::RepoStatus;
use crate::github::pulls;
use serde_json::{json, Value};
use std::path::Path;

pub const TABLE: &[Spec] = &[
    Spec {
        name: "work status",
        words: &[],
        about: "今のブランチと、そのタスク・変更・プルリクを表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &[],
        run: |a| Box::pin(status(a)),
    },
    Spec {
        name: "work start",
        words: &["番号"],
        about: "タスクの作業を始める（タスクのブランチを作るか切り替えて、自分を担当にし、状態を「進行中」にする。作ったブランチには「作業開始しました」のコミットを付け、GitHub のプロジェクトではすぐ送る）",
        opts: &[
            REPO,
            one("--branch", "ブランチ", "使うブランチ（省略すると、続きのブランチか、題名から作った名前）"),
            flag("--here", "今のブランチで始める"),
            flag("--stash", "変更を退避して、今のブランチに残す（そのブランチの作業に戻ったときに戻る）"),
        ],
        danger: Danger::Write,
        covers: &["git_first_commit"],
        run: |a| Box::pin(start(a)),
    },
    Spec {
        name: "work stop",
        words: &["番号"],
        about: "タスクの作業を止める（ブランチを GitHub に送り、状態を「未着手」に戻し、続きの場所をコメントして、既定のブランチに戻る）",
        opts: &[REPO, one("--branch", "ブランチ", "作業のブランチ（今のブランチが、そのタスクのものと見分けられないとき）")],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(leave(a, None)),
    },
    Spec {
        name: "work hand-over",
        words: &["番号"],
        about: "タスクの作業をほかのメンバーに引き継ぐ（ブランチを GitHub に送り、担当を変え、続きの場所をコメントして、既定のブランチに戻る）",
        opts: &[REPO, required("--to", "名前", "引き継ぐ相手"), one("--branch", "ブランチ", "作業のブランチ（今のブランチが、そのタスクのものと見分けられないとき）")],
        danger: Danger::Write,
        covers: &[],
        run: |a| {
            let to = a.need("--to").trim_start_matches('@').to_string();
            Box::pin(leave(a, Some(to)))
        },
    },
    Spec {
        name: "work back",
        words: &[],
        about: "既定のブランチ（main など）に戻って、最新にする",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(back(a)),
    },
    Spec {
        name: "work drop-branch",
        words: &[],
        about: "終えた作業のブランチ（今のブランチ）を、この PC から削除して、既定のブランチに戻る（送っていないコミットは、先に GitHub に送る）",
        opts: &[REPO, flag("--github", "GitHub のブランチも削除する（管理者だけ）"), flag("--lose-commits", "マージしていないコミットが消えてもよい（--github のときと、この PC だけのプロジェクト）")],
        danger: Danger::Confirm,
        covers: &[],
        run: |a| Box::pin(drop_branch(a)),
    },
];

/// 既定のブランチ（src/lib/workChoice.ts の defaultBranchOf と同じ）
fn default_branch(st: &RepoStatus, branches: &[String]) -> String {
    let has = |n: &str| branches.iter().any(|b| b == n);
    match &st.default_branch {
        Some(b) => b.clone(),
        None if has("main") => "main".into(),
        None if has("master") => "master".into(),
        None if st.head.is_empty() && !st.branch.is_empty() => st.branch.clone(),
        None => "master".into(),
    }
}

/// 作業フォルダの今の様子
struct Now {
    st: RepoStatus,
    branches: Vec<String>,
    default: String,
}

impl Now {
    async fn read(folder: &str) -> Result<Now, String> {
        let st = git::git_status(folder.to_string()).await?;
        let branches: Vec<String> = git::git_branches(folder.to_string()).await?.into_iter().map(|b| b.name).collect();
        let default = default_branch(&st, &branches);
        Ok(Now { st, branches, default })
    }

    /// 既定のブランチでないブランチにいる
    fn on_work_branch(&self) -> bool {
        !self.st.branch.is_empty() && self.st.branch != self.default
    }

    fn published(&self) -> bool {
        self.st.upstream.as_deref() == Some(format!("origin/{}", self.st.branch).as_str())
    }

    fn unsent(&self) -> bool {
        if self.published() { self.st.ahead > 0 } else { self.st.unpushed > 0 }
    }
}

/// 何かを変える前に、作業を始められる様子かを見る
fn ready(folder: &str, now: &Now) -> Result<(), String> {
    if let Some(op) = &now.st.operation {
        return Err(format!("{} の途中です。git continue で終えるか、git abort でやめてから、やり直してください", op));
    }
    if now.st.conflicted {
        return Err("競合しているファイルがあります。先に git resolve で直してください".into());
    }
    if now.st.branch.is_empty() {
        return Err("ブランチから切り離されています。先に git switch でブランチに切り替えてください".into());
    }
    run(Path::new(folder), &["var", "GIT_COMMITTER_IDENT"]).map_err(|_| "コミットに使う名前とメールアドレスが決まっていません。先に git set-identity で決めてください".to_string())?;
    Ok(())
}

/// タスクのブランチへの入り方
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// もう今のブランチ
    Here,
    /// この PC にある
    Switch,
    /// GitHub にだけある
    Track,
    /// どこにもないので作る
    Create,
}

async fn on_github(folder: &str, name: &str) -> Result<bool, String> {
    match git::git_fetch_branch(folder.to_string(), name.to_string()).await {
        Ok(_) => Ok(true),
        Err(e) if e.contains("couldn't find remote ref") => Ok(false),
        // つながらないなどで分からないときに作ると、GitHub の同じ名前のブランチと分かれてしまう
        Err(e) => Err(e),
    }
}

async fn way_to(folder: &str, now: &Now, name: &str, local: bool) -> Result<Way, String> {
    if now.st.branch == name {
        return Ok(Way::Here);
    }
    if now.branches.iter().any(|b| b == name) {
        return Ok(Way::Switch);
    }
    Ok(if !local && on_github(folder, name).await? { Way::Track } else { Way::Create })
}

/// ブランチに入った結果
struct Entered {
    /// 新しく作った（作業の始まりのコミットを付ける）
    created: bool,
    done: Vec<String>,
    /// 戻せなかった退避などの注意
    warn: Vec<String>,
}

/// タスクのブランチに入る（作る・切り替える）。変更があるときの決まりは画面と同じ:
/// 既定のブランチから作るときは変更を持っていき、ほかは退避する（コマンドでは --stash を付けたときだけ）
async fn enter(folder: &str, now: &Now, name: &str, way: Way, local: bool, stash: bool) -> Result<Entered, String> {
    let at = || folder.to_string();
    let mut out = Entered { created: false, done: Vec::new(), warn: Vec::new() };
    if way == Way::Here {
        return Ok(out);
    }
    let changes = now.st.files.len();
    let carry = way == Way::Create && !now.on_work_branch();
    if changes > 0 && !carry && !stash {
        return Err(format!("{} に、コミットしていない変更が {} ファイルあります。先にコミットするか、--stash を付けてください（変更を退避し、このブランチの作業に戻ったときに戻します）", now.st.branch, changes));
    }
    if way == Way::Create && now.st.head.is_empty() {
        git::git_first_commit(at(), "最初のコミット".into()).await?;
        out.done.push("空の最初のコミットを作りました".into());
    }
    // 退避の前に、GitHub から読むものを読んでおく（つながらないときに、退避だけして止まらないように）
    let start = match way {
        Way::Create if now.on_work_branch() && !local => {
            git::git_fetch(at()).await?;
            Some(format!("origin/{}", now.default))
        }
        Way::Create if now.on_work_branch() => Some(now.default.clone()),
        _ => None,
    };
    match way {
        Way::Track => {
            git::git_pull_branch(at(), name.into()).await?;
        }
        // この PC と GitHub で分かれていても切り替える（あとでプルして取り込む）
        Way::Switch if !local => match git::git_pull_branch(at(), name.into()).await {
            Err(e) if e.contains("couldn't find remote ref") => {}
            Err(e) if e.contains("分かれています") => out.warn.push(format!("{0} と GitHub の {0} が分かれています。git pull で取り込んでください", name)),
            Err(e) => out.warn.push(format!("{} を GitHub の最新にできませんでした: {}", name, folder::explain(&e))),
            Ok(_) => {}
        },
        _ => {}
    }
    let stashed = stash && changes > 0 && !carry;
    if stashed {
        git::git_stash_push(at(), work_stash(&now.st.branch)).await?;
        out.done.push(format!("変更 {} ファイルを退避しました（{} の作業に戻ったときに戻します）", changes, now.st.branch));
    }
    let switched = git::git_switch(at(), name.into(), way == Way::Create, start).await;
    switched.map_err(|e| format!("{}{}", e, if stashed { "\n変更は退避したままです（git stash-pop で戻します）" } else { "" }))?;
    out.created = way == Way::Create;
    out.done.push(if out.created { format!("ブランチ「{}」を作って切り替えました", name) } else { format!("ブランチ「{}」に切り替えました", name) });
    if carry && changes > 0 {
        out.done.push(format!("変更 {} ファイルは、そのまま持ってきました", changes));
    }
    if let Some(i) = find_work_stash(folder, name).await? {
        match git::git_stash_pop(at(), i).await {
            Ok(_) => out.done.push("前に退避した変更を戻しました".into()),
            Err(e) => out.warn.push(format!("前に退避した変更を戻せませんでした（退避は残っています）: {}", folder::explain(&e))),
        }
    }
    Ok(out)
}

/// 作ったブランチに、作業の始まりのコミットを付ける（ステージしたものがあれば付けない）
async fn mark_start(folder: &str, who: &str, number: i64) -> Result<bool, String> {
    let st = git::git_status(folder.to_string()).await?;
    if st.files.iter().any(|f| !f.staged.is_empty()) {
        return Ok(false);
    }
    git::git_commit(folder.to_string(), vec![format!("{} が作業開始しました (#{})", who, number)], false, true).await?;
    Ok(true)
}

/// このブランチのコミットの 1 行目（既定のブランチにあるものは除く）
fn own_subjects(folder: &str, now: &Now) -> Vec<String> {
    let base = [format!("origin/{}", now.default), now.default.clone()].into_iter().find(|b| run(Path::new(folder), &["rev-parse", "--verify", "--quiet", b]).is_ok());
    let range = base.map(|b| format!("{}..HEAD", b)).unwrap_or_else(|| "HEAD".into());
    run(Path::new(folder), &["log", "--format=%s", &range]).map(|r| r.output.lines().map(String::from).collect()).unwrap_or_default()
}

/// ブランチがどのタスクのものか。題名から作った名前 → 作業の始まりのコミット → 名前の中の番号、の順に見る。
/// 「4-55 …」のように番号で始まる題名があるので、名前の中の番号は、ほかで分からないときだけ使う
fn issue_of(all: &[Value], branch: &str, subjects: &[String]) -> Option<i64> {
    let number = |i: &Value| i["number"].as_i64().unwrap_or(0);
    let titled: Vec<&Value> = all.iter().filter(|i| branch_name_for(number(i), i["title"].as_str().unwrap_or("")) == branch).collect();
    if let Some(i) = titled.iter().find(|i| i["state"] == "open").or(titled.first()) {
        return Some(number(i));
    }
    let started = |s: &String| s.split_once(" が作業開始しました (#").and_then(|(_, n)| n.strip_suffix(')')?.parse::<i64>().ok());
    // git log は新しい順なので、最後に見つかるものが、ブランチを作ったときのコミット
    let found = subjects.iter().rev().find_map(started).or_else(|| number_in(branch))?;
    all.iter().any(|i| number(i) == found).then_some(found)
}

/// 今のブランチが、そのタスクの作業のブランチか（分からないときは、コミットの文の (#番号) を見る）
fn belongs(all: &[Value], branch: &str, subjects: &[String], number: i64, title: &str) -> bool {
    if branch == branch_name_for(number, title) {
        return true;
    }
    match issue_of(all, branch, subjects) {
        Some(n) => n == number,
        None => subjects.iter().any(|s| s.contains(&format!("(#{})", number))),
    }
}

async fn all_issues(p: &Project) -> Result<Vec<Value>, Fail> {
    let (h, s, o, r) = p.parts();
    Ok(list(&crate::list_issues(h, s, o, r, Some("all".into()), Some(false)).await.map_err(explain)?)?)
}

/// 既定のブランチに戻って、最新にする
async fn to_default(folder: &str, default: &str, local: bool) -> Result<Vec<String>, String> {
    git::git_switch(folder.to_string(), default.to_string(), false, None).await?;
    if local {
        return Ok(vec![format!("{} に戻りました", default)]);
    }
    Ok(vec![match git::git_pull(folder.to_string()).await {
        Ok(_) => format!("{} に戻って、最新にしました", default),
        Err(e) => format!("{} に戻りました。注意: 最新にできませんでした: {}", default, folder::explain(&e)),
    }])
}

// --- コマンド ---

/// 途中で止まったときは、そこまでにできたことを付けて失敗にする
fn stopped(e: String, done: &[String]) -> Fail {
    failed(e, done, "同じコマンドをもう一度実行すると、続きから行います")
}

/// もう一度実行すると二重になる（コメントなど）コマンドが、途中で止まったとき
fn halted(e: String, done: &[String]) -> Fail {
    failed(e, done, "同じコマンドをもう一度実行せずに、work status と issue show で今の様子を確認して、残りの操作だけを行ってください")
}

fn failed(e: String, done: &[String], next: &str) -> Fail {
    let e = folder::explain(&e);
    if done.is_empty() {
        return e.into();
    }
    format!("{}\n\nここまでにできたこと:\n{}\n{}", e, done.iter().map(|d| format!("- {}", d)).collect::<Vec<_>>().join("\n"), next).into()
}

async fn open_issue(p: &Project, number: i64) -> Result<Value, Fail> {
    let issue = p.issue(number).await.map_err(explain)?;
    if !issue["pull_request"].is_null() {
        return Err(format!("#{} はプルリクです。タスクの番号を指定してください", number).into());
    }
    if issue["state"] != "open" {
        return Err(format!("#{} は閉じています。作業するときは、先に issue reopen で開き直してください", number).into());
    }
    Ok(issue)
}

/// 止めた・引き継いだときのコメントにある、続きのブランチ（いちばん新しいもの。チームの人が書いたものだけ）
async fn handed(p: &Project, number: i64) -> Result<Option<String>, String> {
    let (h, s, o, r) = p.parts();
    let comments = list(&crate::list_comments(h, s, o, r, number).await?)?;
    let found = |c: &Value| c["body"].as_str().and_then(continue_on).map(String::from);
    if !comments.iter().any(|c| found(c).is_some()) {
        return Ok(None);
    }
    let (h, s, o, r) = p.parts();
    let team = view::names(&json!({ "all": list(&crate::list_collaborators(h, s, o, r).await.unwrap_or_else(|_| "[]".into()))? }), "all", "login");
    let by_team = |c: &Value| {
        matches!(c["author_association"].as_str(), Some("OWNER" | "MEMBER" | "COLLABORATOR")) || c["user"]["login"].as_str().is_some_and(|l| team.iter().any(|t| t.eq_ignore_ascii_case(l)))
    };
    Ok(comments.iter().rev().filter(|c| by_team(c)).find_map(found))
}

/// 使うブランチ: 指定したもの → 続きのブランチ → issue-番号（前の名前） → 題名から作った名前
async fn choose(p: &Project, folder: &str, now: &Now, args: &Args, number: i64, title: &str) -> Result<(String, Way), Fail> {
    let local = p.is_local();
    if args.has("--here") {
        return Ok((now.st.branch.clone(), Way::Here));
    }
    if let Some(name) = args.get("--branch") {
        let way = way_to(folder, now, &name, local).await.map_err(|e| folder::explain(&e))?;
        return Ok((name, way));
    }
    let own = branch_name_for(number, title);
    if let Some(name) = handed(p, number).await.map_err(explain)? {
        let way = way_to(folder, now, &name, local).await.map_err(|e| folder::explain(&e))?;
        // 続きのブランチが消されているか、ほかのタスクの題名のブランチなら、このタスクのブランチを使う
        if way != Way::Create && !others_branch(p, number, &name).await? {
            return Ok((name, way));
        }
    }
    let old = format!("issue-{}", number);
    let name = if now.branches.contains(&old) { old } else { own };
    let way = way_to(folder, now, &name, local).await.map_err(|e| folder::explain(&e))?;
    Ok((name, way))
}

async fn others_branch(p: &Project, number: i64, name: &str) -> Result<bool, Fail> {
    Ok(all_issues(p).await?.iter().any(|i| i["number"] != number && branch_name_for(i["number"].as_i64().unwrap_or(0), i["title"].as_str().unwrap_or("")) == name))
}

async fn start(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    if args.has("--here") && args.get("--branch").is_some() {
        return usage("--here と --branch は、どちらか 1 つを指定してください");
    }
    let p = Project::open(&args)?;
    let place = Place::of(&p.owner, &p.repo).await?;
    let (folder, local) = (place.folder.as_str(), p.is_local());
    let now = Now::read(folder).await.map_err(|e| folder::explain(&e))?;
    ready(folder, &now)?;
    let issue = open_issue(&p, number).await?;
    let title = issue["title"].as_str().unwrap_or("").to_string();
    let me = p.login().await.map_err(explain)?;
    let (name, way) = choose(&p, folder, &now, &args, number, &title).await?;

    let entered = enter(folder, &now, &name, way, local, args.has("--stash")).await.map_err(|e| stopped(e, &[]))?;
    let (mut done, mut warn) = (entered.done, entered.warn);
    // 自分を担当にして「進行中」に
    if !view::names(&issue, "assignees", "login").iter().any(|a| a.eq_ignore_ascii_case(&me)) {
        let mut people = view::names(&issue, "assignees", "login");
        people.push(me.clone());
        let (h, s, o, r) = p.parts();
        let got = crate::update_issue(h, s, o, r, number, None, None, None, None, None, Some(people), None, None, None).await.map_err(|e| stopped(explain(e), &done))?;
        if view::names(&parse(&got)?, "assignees", "login").iter().any(|a| a.eq_ignore_ascii_case(&me)) {
            done.push(format!("#{} の担当に {} を追加しました", number, me));
        } else {
            warn.push(format!("GitHub は、#{} の担当に {} を追加しませんでした（書き込む権限を確認してください）", number, me));
        }
    }
    set_status(&p, number, "進行中").await.map_err(|e| stopped(explain(e), &done))?;
    done.push(format!("#{} の状態を「進行中」にしました", number));
    if entered.created && mark_start(folder, &me, number).await.map_err(|e| stopped(e, &done))? {
        done.push("作業の始まりをコミットしました".into());
    }
    // 途中で引き継いでも続けられるように、作業のブランチはすぐ GitHub に送る（前に送れずに止まったときも、ここで送る）
    let after = Now::read(folder).await.map_err(|e| stopped(e, &done))?;
    if !local && after.on_work_branch() && !after.published() {
        git::git_push(folder.to_string()).await.map_err(|e| stopped(e, &done))?;
        done.push(format!("{} を GitHub に送りました", after.st.branch));
    }
    let mut reply = Reply::json(json!({ "repo": p.full(), "number": number, "title": title, "folder": folder, "branch": after.st.branch, "created": entered.created, "done": done, "warnings": warn }));
    reply = reply.text(format!("#{} {}\nブランチ: {}\nフォルダ: {}", number, title, after.st.branch, folder));
    reply.notes = done;
    reply.notes.extend(warn.iter().map(|w| format!("注意: {}", w)));
    Ok(reply)
}

/// 作業を止める（to がないとき）・引き継ぐ
async fn leave(args: Args, to: Option<String>) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let place = Place::of(&p.owner, &p.repo).await?;
    if to.is_some() {
        place.github()?;
    }
    let (folder, local) = (place.folder.as_str(), p.is_local());
    let now = Now::read(folder).await.map_err(|e| folder::explain(&e))?;
    ready(folder, &now)?;
    if !now.st.files.is_empty() {
        return Err(format!("コミットしていない変更が {} ファイルあります。先に git commit でコミットしてください", now.st.files.len()).into());
    }
    let issue = open_issue(&p, number).await?;
    let title = issue["title"].as_str().unwrap_or("").to_string();
    let on_branch = now.on_work_branch();
    if on_branch && args.get("--branch").as_deref() != Some(now.st.branch.as_str()) && !belongs(&all_issues(&p).await?, &now.st.branch, &own_subjects(folder, &now), number, &title) {
        return Err(format!("今のブランチ「{0}」が、#{1} の作業のブランチか分かりませんでした。#{1} のブランチに切り替えるか、このブランチでよければ --branch {0} を付けてください", now.st.branch, number).into());
    }
    if args.get("--branch").is_some_and(|b| b != now.st.branch) {
        return usage(format!("--branch には、今のブランチ（{}）を指定してください。ほかのブランチの作業は、git switch で切り替えてから行います", now.st.branch));
    }
    // 作業のブランチから離れているときに止めると、送っていないコミットと続きの場所が伝わらない
    if let Some(own) = [branch_name_for(number, &title), format!("issue-{}", number)].into_iter().find(|b| !on_branch && now.branches.contains(b)) {
        return Err(format!("#{} の作業のブランチ「{}」が、この PC にあります。git switch で切り替えてから、やり直してください", number, own).into());
    }
    let to = match to {
        Some(name) => {
            let (h, s, o, r) = p.parts();
            let team = view::names(&json!({ "all": list(&crate::list_collaborators(h, s, o, r).await.map_err(explain)?)? }), "all", "login");
            let Some(found) = team.iter().find(|t| t.eq_ignore_ascii_case(&name)) else {
                return Err(format!("{} は、{} のメンバーではありません（引き継げる人: {}）", name, p.full(), team.join("・")).into());
            };
            Some(found.clone())
        }
        None => None,
    };

    let mut done = Vec::new();
    if !local && (on_branch || now.unsent()) {
        git::git_push(folder.to_string()).await.map_err(|e| halted(e, &done))?;
        done.push(format!("{} を GitHub に送りました", now.st.branch));
    }
    match &to {
        None => {
            set_status(&p, number, "未着手").await.map_err(|e| halted(explain(e), &done))?;
            done.push(format!("#{} の状態を「未着手」にしました", number));
        }
        Some(name) => {
            let (h, s, o, r) = p.parts();
            crate::update_issue(h, s, o, r, number, None, None, None, None, None, Some(vec![name.clone()]), None, None, None).await.map_err(|e| halted(explain(e), &done))?;
            done.push(format!("#{} の担当を {} にしました", number, name));
        }
    }
    // 続きのブランチの文は、アプリが読んで「続ける」に使うので、形を変えない
    let mut text = match &to {
        None => "作業を止めました。".to_string(),
        Some(name) => format!("@{} さんに引き継ぎます。", name),
    };
    if on_branch {
        text.push_str(&format!("続きはブランチ「{}」にあります。", now.st.branch));
    }
    let (h, s, o, r) = p.parts();
    crate::create_comment(h, s, o, r, number, text.clone(), None).await.map_err(|e| halted(explain(e), &done))?;
    done.push("続きの場所をコメントしました".into());
    if on_branch {
        done.extend(to_default(folder, &now.default, local).await.map_err(|e| halted(e, &done))?);
    }
    let mut reply = Reply::json(json!({ "repo": p.full(), "number": number, "branch": on_branch.then_some(&now.st.branch), "to": to, "comment": text, "done": done })).text(text);
    reply.notes = done;
    Ok(reply)
}

async fn status(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let place = Place::of(&p.owner, &p.repo).await?;
    let now = Now::read(&place.folder).await.map_err(|e| folder::explain(&e))?;
    let branch = now.st.branch.clone();
    let (mut issue, mut pull) = (Value::Null, Value::Null);
    if now.on_work_branch() {
        let all = all_issues(&p).await?;
        let found = issue_of(&all, &branch, &own_subjects(&place.folder, &now));
        issue = all.iter().find(|i| found.is_some() && i["number"].as_i64() == found).map(view::issue).unwrap_or_default();
        if !p.is_local() {
            let (_, s, o, r) = p.parts();
            pull = pulls::branch_pull(s, o, r, branch.clone()).await.map_err(explain)?.map(view::lean).unwrap_or_default();
        }
    }
    let (changes, unsent) = (now.st.files.len(), !p.is_local() && now.unsent());
    let mut lines = vec![format!("ブランチ: {}{}", if branch.is_empty() { "（切り離されています）" } else { &branch }, if now.on_work_branch() { "" } else { "（作業のブランチではありません）" })];
    if !issue.is_null() {
        lines.push(format!("タスク: {}", view::issue_line(&issue)));
    }
    if !pull.is_null() {
        let state = if pull["merged"] == true || !pull["merged_at"].is_null() { "マージ済み" } else if pull["state"] == "closed" { "閉じた" } else { "開いている" };
        lines.push(format!("プルリク: #{} [{}] {}", pull["number"], state, pull["title"].as_str().unwrap_or("")));
    }
    lines.push(format!("コミットしていない変更: {} ファイル{}", changes, if now.st.conflicted { "（競合あり）" } else { "" }));
    if unsent {
        lines.push("GitHub に送っていないコミットがあります".into());
    }
    lines.push(format!("フォルダ: {}", place.folder));
    let json = json!({ "repo": p.full(), "folder": place.folder, "branch": branch, "default_branch": now.default, "on_work_branch": now.on_work_branch(), "issue": issue, "pull": pull, "changes": changes, "conflicted": now.st.conflicted, "operation": now.st.operation, "unsent": unsent });
    Ok(Reply::json(json).text(lines.join("\n")))
}

/// 変更が残っていれば止める（既定のブランチへ持っていかない）
fn clean(now: &Now) -> Result<(), Fail> {
    if now.st.files.is_empty() {
        return Ok(());
    }
    Err(format!("コミットしていない変更が {} ファイルあります。先に git commit でコミットするか、git stash で退避してください", now.st.files.len()).into())
}

async fn back(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let place = Place::of(&p.owner, &p.repo).await?;
    let now = Now::read(&place.folder).await.map_err(|e| folder::explain(&e))?;
    clean(&now)?;
    let done = to_default(&place.folder, &now.default, p.is_local()).await.map_err(|e| folder::explain(&e))?;
    let mut reply = Reply::json(json!({ "repo": p.full(), "branch": now.default, "before": now.st.branch, "done": done })).text(&now.default);
    reply.notes = done;
    Ok(reply)
}

/// ブランチを削除すると失われるコミットの数。kept（残るブランチ）にも、マージしたプルリクの先頭（merged）にも入っていないものを数える。
/// github が true なら、GitHub のブランチにだけあるコミット（ほかの人が送ったもの）も数える
fn lost_commits(folder: &str, branch: &str, github: bool, kept: &str, merged: Option<&str>) -> Result<u32, String> {
    let dir = Path::new(folder);
    let has = |r: &str| run(dir, &["rev-parse", "--verify", "--quiet", &format!("{}^{{commit}}", r)]).is_ok();
    let (here, there) = (format!("refs/heads/{}", branch), format!("refs/remotes/origin/{}", branch));
    let mut args = vec!["rev-list", "--count", here.as_str()];
    if github && has(&there) {
        args.push(&there);
    }
    args.extend(["--not", kept]);
    args.extend(merged.filter(|m| has(m)));
    let got = run(dir, &args)?;
    got.output.trim().parse().map_err(|_| format!("コミットの数を読めませんでした: {}", got.output))
}

async fn drop_branch(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let place = Place::of(&p.owner, &p.repo).await?;
    let (folder, local) = (place.folder.as_str(), p.is_local());
    let github = args.has("--github");
    if github {
        place.github()?;
    }
    let now = Now::read(folder).await.map_err(|e| folder::explain(&e))?;
    clean(&now)?;
    let name = now.st.branch.clone();
    if !now.on_work_branch() {
        return Err(format!("作業のブランチにいません（今は {}）。削除するブランチに切り替えてから実行してください", if name.is_empty() { "切り離されています" } else { &name }).into());
    }
    let (_, s, o, r) = p.parts();
    if github && pulls::pull_repo_info(s.clone(), o.clone(), r.clone()).await.map_err(explain)?["is_admin"] != true {
        return Err("GitHub のブランチを削除できるのは、リポジトリの管理者だけです。--github を付けなければ、この PC からだけ削除します".into());
    }
    let mut merged = None;
    if !local {
        // ほかの人が送ったコミットや、もう削除された GitHub のブランチが分かるように、先に読む
        git::git_fetch(folder.to_string()).await.map_err(|e| folder::explain(&e))?;
        let pull = pulls::branch_pull(s.clone(), o.clone(), r.clone(), name.clone()).await.map_err(explain)?.unwrap_or_default();
        merged = pull["head_sha"].as_str().filter(|_| pull["merged"] == true).map(String::from);
    }
    let count = |kept: &str| lost_commits(folder, &name, github, kept, merged.as_deref()).map_err(|e| folder::explain(&e));
    let mut done = Vec::new();
    if github {
        let lost = count(&format!("refs/remotes/origin/{}", now.default))?;
        if lost > 0 && !args.has("--lose-commits") {
            return Err(format!("{} には、マージしていないコミットが {} 件あります（GitHub にだけあるものも数えています）。消えてもよいときだけ --lose-commits を付けてください", name, lost).into());
        }
    } else if local {
        // GitHub に送れないので、取り込んでいないコミットは戻せなくなる
        let lost = count(&format!("refs/heads/{}", now.default))?;
        if lost > 0 && !args.has("--lose-commits") {
            return Err(format!("{0} には、{1} に取り込んでいないコミットが {2} 件あります。取り込むときは git switch {1} のあとに git merge {0} を実行し、git delete-branch {0} で削除します。消えてもよいときだけ --lose-commits を付けてください", name, now.default, lost).into());
        }
    } else if count("--remotes")? > 0 {
        git::git_push(folder.to_string()).await.map_err(|e| halted(e, &done))?;
        done.push(format!("{} を GitHub に送りました", name));
    }
    done.extend(to_default(folder, &now.default, local).await.map_err(|e| halted(e, &done))?);
    git::git_delete_branch(folder.to_string(), name.clone(), true).await.map_err(|e| halted(e, &done))?;
    done.push(format!("この PC の {} を削除しました（先頭のコミットは {}）", name, now.st.head));
    if github {
        match pulls::delete_pull_branch(s, o, r, name.clone()).await {
            Ok(()) => done.push(format!("GitHub の {} を削除しました", name)),
            // マージのときに GitHub で削除してあれば、もうない
            Err(e) if ["Reference does not exist", "Not Found", "404", "422", "見つかりません"].iter().any(|x| e.contains(x)) => done.push(format!("GitHub の {} は、もう削除してあります", name)),
            Err(e) => return Err(halted(explain(e), &done)),
        }
        // この PC の控え（origin/…）も片付ける
        let _ = git::git_fetch(folder.to_string()).await;
    }
    let mut reply = Reply::json(json!({ "repo": p.full(), "deleted": name, "head": now.st.head, "branch": now.default, "github": github, "done": done })).text(&now.default);
    reply.notes = done;
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::scenario_tests::{block, commit_all, git as sh, init_repo, read, s, team, write, Sandbox};
    use std::path::PathBuf;

    fn now(dir: &PathBuf) -> Now {
        block(Now::read(&s(dir))).unwrap()
    }

    /// タスクのブランチに入る（作ったら、始まりのコミットを付けて送る）
    fn go(dir: &PathBuf, name: &str, stash: bool, local: bool) -> Result<(Way, Entered), String> {
        block(async {
            let at = Now::read(&s(dir)).await?;
            ready(&s(dir), &at)?;
            let way = way_to(&s(dir), &at, name, local).await?;
            let entered = enter(&s(dir), &at, name, way, local, stash).await?;
            if entered.created {
                mark_start(&s(dir), "Aoki", 7).await?;
                if !local {
                    git::git_push(s(dir)).await?;
                }
            }
            Ok((way, entered))
        })
    }

    // UT-153（1.1 単体テスト仕様書）: 作業を始める・ほかの作業に移る・戻る（本物の git で。変更 23）
    #[test]
    fn starts_switches_and_returns() {
        let t = team("cli-work");
        // B さんが main を進めておく
        write(&t.b, "b.txt", "B\n");
        commit_all(&t.b, "B の変更");
        sh(&t.b, &["push", "-q"]);

        // 既定のブランチから作る: 変更は持っていき、作ったブランチはすぐ GitHub に送る
        write(&t.a, "new.txt", "書きかけ\n");
        let (way, _) = go(&t.a, "敵を直す", false, false).unwrap();
        let at = now(&t.a);
        assert_eq!((way, at.st.branch.as_str(), at.default.as_str()), (Way::Create, "敵を直す", "main"));
        assert!(at.on_work_branch() && at.published() && !at.unsent());
        assert_eq!((at.st.files.len(), at.st.last_subject.as_str()), (1, "Aoki が作業開始しました (#7)"));
        let subjects = own_subjects(&s(&t.a), &at);
        let all = [json!({ "number": 7, "title": "題名を変えた", "state": "open" })];
        assert!(belongs(&all, "敵を直す", &subjects, 7, "題名を変えた") && !belongs(&all, "敵を直す", &subjects, 8, "ほか"));

        // 変更があるときは、--stash を付けないと別の作業に移らない
        let why = go(&t.a, "音を付ける", false, false).err().unwrap();
        assert!(why.contains("--stash"), "{}", why);
        assert_eq!(now(&t.a).st.branch, "敵を直す");

        // 付けると退避して、GitHub の既定のブランチの最新から作る（前の作業のコミットは入らない）
        go(&t.a, "音を付ける", true, false).unwrap();
        assert!(t.a.join("b.txt").exists() && !t.a.join("new.txt").exists());
        assert!(!sh(&t.a, &["log", "--format=%D %s", "HEAD~1"]).contains("敵を直す"));

        // 戻ると、退避した変更も戻る
        let (way, entered) = go(&t.a, "敵を直す", false, false).unwrap();
        assert_eq!((way, entered.created), (Way::Switch, false));
        assert_eq!(read(&t.a, "new.txt"), "書きかけ\n");
        assert_eq!(block(find_work_stash(&s(&t.a), "敵を直す")).unwrap(), None);

        // B さんは、GitHub にだけあるブランチで続ける
        let (way, _) = go(&t.b, "敵を直す", false, false).unwrap();
        let b = now(&t.b);
        assert_eq!((way, b.st.branch.as_str(), b.st.behind), (Way::Track, "敵を直す", 0));
        assert_eq!(go(&t.b, "敵を直す", false, false).unwrap().0, Way::Here);
    }

    // UT-154: 進めない様子（途中の操作・切り離し）では何も変えない。空のリポジトリ・この PC だけのプロジェクトでも始められる
    #[test]
    fn refuses_or_starts_from_nothing() {
        let sb = Sandbox::new("cli-work-local");
        let dir = sb.dir("game");
        init_repo(&dir);
        write(&dir, "a.txt", "1\n");
        let (way, entered) = go(&dir, "はじめ", false, true).unwrap();
        assert_eq!(way, Way::Create);
        assert!(entered.done[0].contains("最初のコミット"), "{:?}", entered.done);
        assert_eq!((now(&dir).st.branch.as_str(), now(&dir).default.as_str()), ("はじめ", "main"));
        commit_all(&dir, "1");
        // 既定のブランチに戻る（GitHub からは取り込まない）
        assert_eq!(block(to_default(&s(&dir), "main", true)).unwrap(), ["main に戻りました"]);

        // 競合したまま
        write(&dir, "a.txt", "2\n");
        commit_all(&dir, "2");
        assert!(crate::git::runner::run(&dir, &["merge", "はじめ"]).is_err());
        assert!(go(&dir, "次", true, true).err().unwrap().contains("merge の途中"));
        sh(&dir, &["merge", "--abort"]);
        sh(&dir, &["switch", "-q", "--detach", "HEAD"]);
        assert!(go(&dir, "次", true, true).err().unwrap().contains("切り離されています"));
    }

    // UT-156: ブランチを削除すると失われるコミットを数える（マージのあとに足したもの・ほかの人が送ったもの・スカッシュ）
    #[test]
    fn counts_commits_that_would_be_lost() {
        let t = team("cli-lost");
        go(&t.a, "敵", false, false).unwrap();
        write(&t.a, "e.txt", "1\n");
        commit_all(&t.a, "1");
        sh(&t.a, &["push", "-q"]);
        let head = |dir: &PathBuf| sh(dir, &["rev-parse", "HEAD"]).trim().to_string();
        let merged = head(&t.a);
        let lost = |github: bool, kept: &str, merged: Option<&str>| {
            sh(&t.a, &["fetch", "-q", "--all", "--prune"]);
            lost_commits(&s(&t.a), "敵", github, kept, merged).unwrap()
        };
        let main = "refs/remotes/origin/main";
        // マージしていなければ 2 件（始まりのコミットも）。送ってあれば、この PC からだけ削除しても失われない
        assert_eq!((lost(true, main, None), lost(false, "--remotes", None)), (2, 0));
        // スカッシュでマージした（main に同じコミットは入らない）
        assert_eq!(lost(true, main, Some(&merged)), 0);
        // マージのあとに足して、送った
        write(&t.a, "e.txt", "2\n");
        commit_all(&t.a, "2");
        assert_eq!((lost(true, main, Some(&merged)), lost(false, "--remotes", None)), (1, 1));
        sh(&t.a, &["push", "-q"]);
        assert_eq!((lost(true, main, Some(&merged)), lost(false, "--remotes", None)), (1, 0));
        // B さんが同じブランチに送った（この PC にはまだない）
        let merged = head(&t.a);
        go(&t.b, "敵", false, false).unwrap();
        write(&t.b, "f.txt", "B\n");
        commit_all(&t.b, "B");
        sh(&t.b, &["push", "-q"]);
        assert_eq!((lost(true, main, Some(&merged)), lost(false, "--remotes", None)), (1, 0));
        // main に取り込んで、GitHub のブランチを削除したあと
        sh(&t.b, &["push", "-q", "origin", "敵:main"]);
        sh(&t.b, &["push", "-q", "origin", "--delete", "敵"]);
        assert_eq!((lost(true, main, None), lost(false, "--remotes", None)), (0, 0));
    }

    // UT-157: 番号で始まる題名（4-55 …）のブランチを、#4 のものと取り違えない
    #[test]
    fn finds_the_issue_of_a_branch() {
        let all = [json!({ "number": 4, "title": "古いタスク", "state": "open" }), json!({ "number": 22, "title": "4-55 敵を直す", "state": "closed" }), json!({ "number": 30, "title": "4-56 新しい題", "state": "open" })];
        let none: Vec<String> = Vec::new();
        assert_eq!(issue_of(&all, "4-55-敵を直す", &none), Some(22));
        assert!(!belongs(&all, "4-55-敵を直す", &none, 4, "古いタスク"));
        // 題名を変えたあとは、始まりのコミットで分かる
        let subjects = vec!["直した (#4)".to_string(), "Aoki が作業開始しました (#30)".to_string()];
        assert_eq!(issue_of(&all, "4-56-前の題", &subjects), Some(30));
        assert_eq!(issue_of(&all, "issue-4", &none), Some(4));
        assert_eq!(issue_of(&all, "issue-99", &none), None);
        assert!(belongs(&all, "ためし", &["x (#30)".to_string()], 30, "4-56 新しい題"));
    }

    #[test]
    fn chooses_the_default_branch_like_the_app() {
        let sb = Sandbox::new("cli-default");
        let dir = sb.dir("r");
        init_repo(&dir);
        let st = now(&dir).st;
        assert_eq!(default_branch(&st, &[]), "main");
        assert_eq!(default_branch(&st, &["master".into()]), "master");
        assert_eq!(default_branch(&st, &["master".into(), "main".into()]), "main");
        assert_eq!(default_branch(&RepoStatus { default_branch: Some("dev".into()), ..st }, &["main".into()]), "dev");
    }
}
