//! この PC の git の操作（「作業をする」・ブランチ・全体図でできること）
use super::project::{folder_by, register};
use super::team::commits;
use crate::cli::folder::{explain, hide_secret, no_secret, Place, IN_FOLDER, IN_REPO};
use crate::cli::project::{account_session, body_of, parse};
use crate::cli::spec::{flag, one, required, usage, Args, Danger, Fail, Opt, Reply, Spec, BODY, BODY_FILE};
use crate::cli::view;
use crate::git::commands as git;
use crate::git::publish::{parse_github, FolderState};
use crate::git::runner::{run, GitRun};
use serde_json::{json, Value};
use std::path::Path;

const NEW_FOLDER: Opt = required("--folder", "フォルダ", "作品のフォルダ");
const BRANCH: Opt = one("--branch", "ブランチ", "今のブランチではなく、このブランチ（切り替えない）");
const STASH_OR_BRING: [Opt; 2] = [flag("--stash", "変更を退避して、今のブランチに残す"), flag("--bring", "変更を持っていく")];

macro_rules! spec {
    ($name:literal, [$($word:literal),*], $about:literal, [$($opt:expr),*], $danger:ident, [$($cover:literal),*], $run:expr) => {
        Spec { name: $name, words: &[$($word),*], about: $about, opts: &[$($opt),*], danger: Danger::$danger, covers: &[$($cover),*], run: |a| Box::pin($run(a)) }
    };
}

pub const TABLE: &[Spec] = &[
    // 準備
    spec!("git setup", [], "Git が使えるか（バージョン・コミットに使う名前とメールアドレス）を表示する", [], Read, ["git_setup_status", "git_version"], setup),
    spec!("git install", [], "この PC に Git をインストールする（数分かかる。管理者の確認が出る）", [], Confirm, ["git_install"], install),
    spec!("git set-identity", [], "コミットに使う名前とメールアドレスを決める（この PC の全部のリポジトリで使う）", [required("--name", "名前", "コミットに残る名前"), required("--email", "メールアドレス", "コミットに残るメールアドレス")], Confirm, ["git_set_identity"], set_identity),
    spec!("git check-folder", ["フォルダ"], "フォルダの様子（git のリポジトリか・コミットとファイルの数・origin）を表示する", [], Read, ["git_folder_state", "git_check_folder"], check_folder),
    spec!("git clone", ["OWNER/REPO"], "リポジトリをこの PC にクローンして、プロジェクトの作業フォルダにする（GitHub にないリポジトリは、OWNER/REPO の代わりに URL を書く）", [required("--to", "フォルダ", "親のフォルダ（なければ作る。この中に、リポジトリの名前のフォルダができる）")], Write, ["git_clone_url", "git_clone"], clone),
    spec!("git init", [], "フォルダを git のリポジトリにする", [NEW_FOLDER, one("--gitignore", "visualstudio|unity|unreal|none", ".gitignore のひな形を置いて、最初のコミットもする"), one("--message", "文", "最初のコミットの文（省略すると「最初のコミット」）")], Write, ["git_init", "git_publish_prepare"], init),
    spec!("git publish", [], "フォルダのコミットを、GitHub の空のリポジトリへ送って、プロジェクトの作業フォルダにする", [NEW_FOLDER, required("--to", "OWNER/REPO", "送る先（project create-repo で作れる。GitHub のほかは URL）"), flag("--replace-origin", "origin がほかのリポジトリでも、この送り先に変える")], Confirm, ["git_publish_push", "git_remote_exists"], publish),
    spec!("git use-account", [], "このフォルダの git が、アプリのアカウントで GitHub とやりとりするようにする", [IN_REPO, IN_FOLDER], Write, ["git_use_account"], use_account),
    // 読む
    spec!("git status", [], "ブランチ・送っていないコミット・途中の操作・変更のあるファイルを表示する", [IN_REPO, IN_FOLDER], Read, ["git_status"], status),
    spec!("git diff", ["[ファイル…]"], "変更の差分を表示する（新しいファイルも。省略すると全部）", [IN_REPO, IN_FOLDER, flag("--staged", "ステージしたものだけ"), flag("--unstaged", "ステージしていないものだけ")], Read, ["git_diff"], diff),
    spec!("git log", [], "この PC の git の履歴を、新しい順に表示する（全部のブランチ）", [IN_REPO, IN_FOLDER, one("--limit", "数", "表示する数（省略すると 30）")], Read, ["git_history"], log),
    spec!("git show", ["コミット"], "コミットの内容（メッセージと差分）を表示する", [IN_REPO, IN_FOLDER], Read, ["git_show"], show),
    spec!("git my-commits", [], "この日から自分が作ったコミットの数を表示する（マージは数えない）", [IN_REPO, IN_FOLDER, required("--since", "YYYY-MM-DD", "この日から")], Read, ["git_my_commits_since"], my_commits),
    // コミットと同期
    spec!("git stage", ["[ファイル…]"], "コミットに入れるファイルを選ぶ", [IN_REPO, IN_FOLDER, flag("--all", "変更を全部")], Write, ["git_stage"], stage),
    spec!("git unstage", ["[ファイル…]"], "コミットに入れるのをやめる（変更は残る）", [IN_REPO, IN_FOLDER, flag("--all", "全部")], Write, ["git_unstage"], unstage),
    spec!("git commit", [], "ステージしたものをコミットする（大きすぎるファイルと、ツールが作るフォルダがあると止まる）", [IN_REPO, IN_FOLDER, one("--message", "要約", "1 行目（マージの途中は省略できる）"), BODY, BODY_FILE, one("--issue", "番号", "タスクにつなげる（要約の後ろに (#番号) を付ける）"), flag("--closes", "既定のブランチに入ったら --issue のタスクを完了にする"), flag("--all", "先に、変更を全部ステージする"), flag("--amend", "直前のコミットを作り直す（まだプッシュしていないものだけ）"), flag("--allow-empty", "変更がなくても作る")], Write, ["git_commit", "git_commit_watch"], commit),
    spec!("git push", [], "GitHub にプッシュする（GitHub にまだないブランチは公開する）", [IN_REPO, IN_FOLDER, BRANCH], Write, ["git_push", "git_push_branch"], push),
    spec!("git pull", [], "GitHub の最新を取り込む（取り込み方はマージ）", [IN_REPO, IN_FOLDER, BRANCH, flag("--stash", "変更を退避してからプルし、退避を戻す")], Write, ["git_pull", "git_pull_branch"], pull),
    spec!("git fetch", [], "GitHub の今の様子を読む（作業フォルダのファイルは変わらない）", [IN_REPO, IN_FOLDER, BRANCH], Write, ["git_fetch", "git_fetch_branch"], fetch),
    // 退避・破棄・無視
    spec!("git stashes", [], "退避してある変更を表示する", [IN_REPO, IN_FOLDER], Read, ["git_stashes"], stashes),
    spec!("git stash", [], "変更を退避する（新しいファイルも）", [IN_REPO, IN_FOLDER, one("--message", "文", "あとで見分けるための文")], Write, ["git_stash_push"], stash),
    spec!("git stash-pop", ["[番号]"], "退避した変更を戻す（番号は git stashes で表示する。省略すると 0 = いちばん新しいもの）", [IN_REPO, IN_FOLDER], Write, ["git_stash_pop"], stash_pop),
    spec!("git stash-drop", ["番号"], "退避した変更を戻さずに削除する", [IN_REPO, IN_FOLDER], Confirm, ["git_stash_drop"], stash_drop),
    spec!("git discard", [], "コミットしていない変更を全部捨てる（戻せない）", [IN_REPO, IN_FOLDER, flag("--include-new", "git に追加していない新しいファイルも削除する")], Confirm, ["git_discard_all"], discard),
    spec!("git ignore", ["パターン"], ".gitignore にパターンを 1 行書き足す（/build/ や *.log など）", [IN_REPO, IN_FOLDER, flag("--untrack", "もう git で管理しているファイルを、管理から外す（ファイルは PC に残る）")], Write, ["git_ignore_add", "git_ignore_tracked"], ignore),
    // ブランチとコミット
    spec!("git branches", [], "この PC のブランチを表示する", [IN_REPO, IN_FOLDER], Read, ["git_branches"], branches),
    spec!("git switch", ["ブランチ"], "ブランチを切り替える（変更があるときは --stash か --bring が必要）", [IN_REPO, IN_FOLDER, STASH_OR_BRING[0], STASH_OR_BRING[1]], Write, ["git_switch"], switch),
    spec!("git create-branch", ["ブランチ"], "ブランチを作って切り替える（変更はそのまま持っていく）", [IN_REPO, IN_FOLDER, one("--from", "ブランチかコミット", "作る元（省略すると、今のコミット）")], Write, [], create_branch),
    spec!("git detach", ["コミット"], "コミットそのものを取り出す（ブランチから切り離される。変更があるときは --stash か --bring が必要）", [IN_REPO, IN_FOLDER, STASH_OR_BRING[0], STASH_OR_BRING[1]], Write, ["git_detach"], detach),
    spec!("git rename-branch", ["今の名前", "新しい名前"], "この PC のブランチの名前を変える", [IN_REPO, IN_FOLDER], Write, ["git_rename_branch"], rename_branch),
    spec!("git delete-branch", ["ブランチ"], "この PC のブランチを削除する（マージしていないコミットがあると止まる）", [IN_REPO, IN_FOLDER], Write, ["git_delete_branch"], delete_branch),
    spec!("git force-delete-branch", ["ブランチ"], "この PC のブランチを、マージしていないコミットがあっても削除する", [IN_REPO, IN_FOLDER], Confirm, [], force_delete_branch),
    spec!("git set-upstream", ["ブランチ"], "GitHub の同じ名前のブランチを、プッシュとプルの相手にする", [IN_REPO, IN_FOLDER], Write, ["git_set_upstream"], set_upstream),
    spec!("git tag", ["タグ"], "この PC の git にタグを付ける（GitHub には送らない）", [IN_REPO, IN_FOLDER, one("--at", "コミット", "付けるコミット（省略すると、今のコミット）")], Write, ["git_tag"], tag),
    spec!("git merge", ["ブランチ"], "ブランチを、今のブランチに取り込む（GitHub のものは origin/ブランチ）", [IN_REPO, IN_FOLDER], Write, ["git_merge"], merge),
    spec!("git rebase", ["ブランチ"], "今のブランチのコミットを、ブランチの先に付け替える（まだプッシュしていないブランチだけ）", [IN_REPO, IN_FOLDER], Write, ["git_rebase"], rebase),
    spec!("git cherry-pick", ["コミット"], "コミットの変更を、今のブランチにもう一度取り込む", [IN_REPO, IN_FOLDER], Write, ["git_cherry_pick"], cherry_pick),
    spec!("git revert", ["コミット"], "コミットの変更を打ち消すコミットを作る（履歴は残る）", [IN_REPO, IN_FOLDER], Write, ["git_revert"], revert),
    spec!("git reset", ["コミット"], "今のブランチをコミットまで戻す（変更はファイルに残る。まだプッシュしていないコミットだけ）", [IN_REPO, IN_FOLDER, flag("--soft", "変更をステージしたままにする")], Write, ["git_reset"], reset),
    spec!("git reset-hard", ["コミット"], "今のブランチをコミットまで戻して、変更も捨てる", [IN_REPO, IN_FOLDER], Confirm, [], reset_hard),
    // 競合
    spec!("git conflicts", ["[ファイル…]"], "競合しているファイルと、その場所（両方の中身）を表示する", [IN_REPO, IN_FOLDER], Read, ["git_conflict_file"], conflicts),
    spec!("git resolve", ["ファイル"], "競合したファイルを、直したことにする（リベースの途中は、ours が付け替える先、theirs が自分のコミットになる）", [IN_REPO, IN_FOLDER, flag("--edited", "自分で直したファイルの中身にする（競合の印が残っていると止まる）"), one("--take", "ours|theirs|delete", "今のブランチの中身・取り込む側の中身・ファイルを消す、のどれかにする")], Write, ["git_resolve_conflict", "git_take_side"], resolve),
    spec!("git continue", [], "競合を全部直したあと、途中の操作（マージ・リベースなど）を先へ進める", [IN_REPO, IN_FOLDER], Write, ["git_continue"], go_on),
    spec!("git abort", [], "途中の操作（マージ・リベースなど）をやめて、始める前に戻す（直した競合も消える）", [IN_REPO, IN_FOLDER], Confirm, ["git_abort"], abort),
];

fn said(e: String) -> Fail {
    explain(&e).into()
}

// --- 準備 ---

async fn setup(_: Args) -> Result<Reply, Fail> {
    let s = git::git_setup_status().await?;
    let word = |v: &Option<String>| v.clone().unwrap_or_else(|| "決まっていません".into());
    let git = s.git.clone().unwrap_or_else(|| "インストールしていません（git install でインストールできます）".into());
    let ready = s.git.is_some() && s.user_name.is_some() && s.user_email.is_some();
    let text = format!("Git: {}\n名前: {}\nメールアドレス: {}", git, word(&s.user_name), word(&s.user_email));
    let mut reply = Reply::json(json!({ "ready": ready, "git": s.git, "name": s.user_name, "email": s.user_email, "installer": s.installer })).text(text);
    if s.git.is_some() && !ready {
        reply = reply.note("コミットするには、git set-identity で名前とメールアドレスを決めてください");
    }
    Ok(reply)
}

async fn install(_: Args) -> Result<Reply, Fail> {
    if let Some(version) = git::git_setup_status().await?.git {
        return Ok(Reply::json(json!({ "git": version, "already": true })).text(&version).note("Git は、もうインストールしてあります"));
    }
    let run = git::git_install().await.map_err(said)?;
    let now = git::git_setup_status().await?.git;
    Ok(Reply::json(json!({ "git": now, "command": run.command, "already": false })).text(now.unwrap_or(run.command)).note("Git をインストールしました"))
}

async fn set_identity(args: Args) -> Result<Reply, Fail> {
    let (name, email) = (args.need("--name"), args.need("--email"));
    let before = git::git_setup_status().await?;
    let run = git::git_set_identity(name.clone(), email.clone()).await.map_err(said)?;
    let old = match (&before.user_name, &before.user_email) {
        (None, None) => "決まっていませんでした".into(),
        (n, e) => format!("{} <{}>", n.as_deref().unwrap_or(""), e.as_deref().unwrap_or("")),
    };
    let reply = Reply::json(json!({ "command": run.command, "name": name, "email": email, "before": { "name": before.user_name, "email": before.user_email } }));
    Ok(reply.text(format!("{} <{}>", name, email)).note(format!("コミットに使う名前とメールアドレスを決めました（前: {}）", old)))
}

fn full_path(path: &str) -> Result<String, Fail> {
    super::project::existing_folder(path)
}

async fn check_folder(args: Args) -> Result<Reply, Fail> {
    let path = full_path(&args.words[0])?;
    let s = git::git_folder_state(path.clone()).await.map_err(said)?;
    let origin = s.origin.as_deref().map(hide_secret);
    let project = s.origin.as_deref().and_then(parse_github).map(|(o, r)| format!("{}/{}", o, r));
    let state = match (&s.is_repo, &s.inside) {
        (true, _) => format!("git のリポジトリ（ブランチ {}、コミット {} 件）", s.branch, s.commits),
        (false, Some(top)) => format!("git のリポジトリ {} の中のフォルダ", hide_secret(top)),
        (false, None) => "git のリポジトリではない".into(),
    };
    let text = format!("{}\n{}\norigin: {}\nファイル: {} 件（.gitignore は{}）", path, state, origin.as_deref().unwrap_or("なし"), s.files, if s.has_gitignore { "ある" } else { "ない" });
    Ok(Reply::json(json!({ "folder": path, "is_repo": s.is_repo, "inside": s.inside, "branch": s.branch, "commits": s.commits, "files": s.files, "has_gitignore": s.has_gitignore, "origin": origin, "repo": project })).text(text))
}

/// アプリのアカウントの名前（ログインしていなければ None）
async fn app_login() -> Option<String> {
    let session = account_session().ok()?;
    let client = session.lock().await.clone()?;
    parse(&client.get_authenticated_user().await.ok()?).ok()?["login"].as_str().map(String::from)
}

async fn clone(args: Args) -> Result<Reply, Fail> {
    let from = args.words[0].clone();
    no_secret(&from)?;
    let to = args.need("--to");
    let github = parse_github(&from);
    if let Some((o, r)) = &github {
        if let Some(there) = folder_by(o, r)?.filter(|f| Path::new(f).is_dir()) {
            return Err(format!("{}/{} の作業フォルダは、もう {} に決まっています。別の場所に作るときは、先に project folder --repo {}/{} --clear で外してください", o, r, there, o, r).into());
        }
    }
    std::fs::create_dir_all(to.trim()).map_err(|e| format!("フォルダ {} を作れませんでした: {}", to, e))?;
    let parent = full_path(&to)?;
    let login = if github.is_some() { app_login().await } else { None };
    let got = git::git_clone_url(parent, from.clone(), login.clone()).await.map_err(said)?;
    let mut reply = Reply::json(json!({ "folder": got.path, "command": hide_secret(&got.run.command), "repo": Value::Null })).text(&got.path);
    reply = reply.note(format!("{} をクローンしました", from));
    match (github, login) {
        (Some((o, r)), Some(_)) => {
            let (full, already) = register(&o, &r, Some(got.path.clone())).await?;
            reply = reply.note(format!("{} の作業フォルダにしました{}", full, if already { "" } else { "（プロジェクトの一覧にも追加しました）" }));
            reply.json["repo"] = json!(full);
        }
        (Some(_), None) => reply = reply.note("アプリにログインしていないので、プロジェクトの一覧には追加していません"),
        _ => {}
    }
    Ok(reply)
}

/// ほかのリポジトリの中には作らない
fn not_inside(s: &FolderState) -> Result<(), Fail> {
    match &s.inside {
        Some(top) => Err(format!("このフォルダは、リポジトリ {} の中にあります。リポジトリの中に別のリポジトリは作れません", top).into()),
        None => Ok(()),
    }
}

async fn init(args: Args) -> Result<Reply, Fail> {
    let folder = full_path(&args.need("--folder"))?;
    let state = git::git_folder_state(folder.clone()).await.map_err(said)?;
    not_inside(&state)?;
    let place = Place { folder: folder.clone(), local: false };
    let Some(template) = args.get("--gitignore") else {
        if args.get("--message").is_some() {
            return usage("--message は、最初のコミットもするとき（--gitignore を付けるとき）だけ使えます。ひな形がいらなければ --gitignore none にしてください");
        }
        if state.is_repo {
            return Ok(place.ran(GitRun { command: String::new(), output: folder }, "もう git のリポジトリです"));
        }
        let run = git::git_init(folder).await.map_err(said)?;
        return Ok(place.ran(run, "git のリポジトリにしました"));
    };
    if !["visualstudio", "unity", "unreal", "none"].contains(&template.as_str()) {
        return usage(format!("--gitignore は visualstudio・unity・unreal・none のどれかです（{} は使えません）", template));
    }
    if state.commits > 0 {
        return Err("もうコミットがあります。変更は git commit でコミットしてください".into());
    }
    let run = git::git_publish_prepare(folder, template, args.get("--message").unwrap_or_default()).await.map_err(said)?;
    Ok(place.ran(run, "git のリポジトリにして、最初のコミットをしました"))
}

async fn publish(args: Args) -> Result<Reply, Fail> {
    let to = args.need("--to");
    no_secret(&to)?;
    let folder = full_path(&args.need("--folder"))?;
    let state = git::git_folder_state(folder.clone()).await.map_err(said)?;
    not_inside(&state)?;
    if !state.is_repo || state.commits == 0 {
        return Err("送るコミットがありません。先に git init --folder フォルダ --gitignore ひな形 で最初のコミットをしてください".into());
    }
    let github = parse_github(&to);
    let origin = state.origin.as_deref();
    let same = match &github {
        Some((o, r)) => origin.and_then(parse_github).is_some_and(|(x, y)| x.eq_ignore_ascii_case(o) && y.eq_ignore_ascii_case(r)),
        None => origin == Some(to.as_str()),
    };
    if let Some(now) = origin.filter(|_| !same && !args.has("--replace-origin")) {
        return Err(format!("このフォルダの origin は {} です。{} へ送り先を変えるときは --replace-origin を付けてください", hide_secret(now), to).into());
    }
    let url = github.as_ref().map(|(o, r)| format!("https://github.com/{}/{}.git", o, r)).unwrap_or(to.clone());
    if !git::git_remote_exists(url.clone()).await.map_err(said)? {
        return Err(format!("{} が見つかりません。GitHub に作るときは project create-repo を使います", to).into());
    }
    let login = if github.is_some() { app_login().await } else { None };
    let place = Place { folder: folder.clone(), local: false };
    let run = git::git_publish_push(folder.clone(), url, login.clone()).await.map_err(said)?;
    let mut reply = place.ran(run, format!("{} に送りました", to));
    if let (Some((o, r)), Some(_)) = (github, login) {
        let (full, _) = register(&o, &r, Some(folder)).await?;
        reply.json["repo"] = json!(full);
        reply = reply.note(format!("{} の作業フォルダにしました", full));
    }
    Ok(reply)
}

async fn use_account(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    place.github()?;
    let Some(login) = app_login().await else { return Err(crate::cli::project::NOT_LOGGED_IN.into()) };
    let run = git::git_use_account(place.at(), login).await.map_err(said)?;
    Ok(place.ran(run, ""))
}

// --- 読む ---

fn state_name(code: &str) -> &str {
    match code {
        "A" | "?" => "新しい",
        "M" => "変更",
        "D" => "削除",
        "R" => "名前の変更",
        "C" => "コピー",
        "T" => "種類の変更",
        other => other,
    }
}

/// コミットの前に止めるもの（大きすぎるファイル・ツールが作るフォルダ）。消したものは見ない
async fn watched(folder: &str, st: &Value, staged_only: bool) -> Result<Vec<Value>, Fail> {
    let gone = |f: &&Value| f["staged"] == "D" || f["unstaged"] == "D";
    let files = st["files"].as_array().into_iter().flatten();
    let paths: Vec<String> = files.filter(|f| !gone(f) && (!staged_only || !matches!(f["staged"].as_str(), None | Some("" | "U")))).filter_map(|f| view::text(f, "path")).collect();
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    Ok(json!(git::git_commit_watch(folder.to_string(), paths).await.map_err(said)?).as_array().cloned().unwrap_or_default())
}

fn watch_line(w: &Value) -> String {
    let path = w["path"].as_str().unwrap_or("");
    match w["kind"].as_str() {
        Some("large") => format!("{} は大きすぎます（{:.0} MB。GitHub は 100 MB より大きいファイルを受け付けません）", path, w["size"].as_f64().unwrap_or(0.0) / 1048576.0),
        _ => format!("{}/ は {} が作るフォルダなので、コミットしません（{} ファイル）。git ignore \"/{}/\" で無視できます", path, w["tool"].as_str().unwrap_or("ツール"), w["files"], path),
    }
}

async fn status(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let mut st = json!(git::git_status(place.at()).await.map_err(said)?);
    let watch = watched(&place.folder, &st, false).await?;
    let word = |key: &str| st[key].as_str().unwrap_or("").to_string();
    let mut lines = vec![match word("branch").as_str() {
        "" => format!("ブランチから切り離されています（{}）", word("head")),
        b if place.local => format!("ブランチ: {}", b),
        b => match st["upstream"].as_str() {
            Some(u) => format!("ブランチ: {}（{} より {} コミット先、{} コミット後）", b, u, st["ahead"], st["behind"]),
            None => format!("ブランチ: {}（まだ GitHub にない。送っていないコミット {} 件）", b, st["unpushed"]),
        },
    }];
    lines.push(if word("head").is_empty() { "まだコミットがありません".into() } else { format!("最後のコミット: {} {}", word("head"), word("last_subject")) });
    if let Some(op) = st["operation"].as_str() {
        lines.push(format!("途中の操作: {}（git continue で先へ進め、git abort でやめる）", op));
    }
    for f in st["files"].as_array().into_iter().flatten() {
        let count = |key: &str| if f[key].is_null() { String::new() } else { format!("  +{} −{}", f[key]["added"], f[key]["deleted"]) };
        let (path, staged, unstaged) = (f["path"].as_str().unwrap_or(""), f["staged"].as_str().unwrap_or(""), f["unstaged"].as_str().unwrap_or(""));
        if staged == "U" {
            lines.push(format!("  [競合] {}", path));
            continue;
        }
        if !staged.is_empty() {
            lines.push(format!("  [ステージ済み・{}] {}{}", state_name(staged), path, count("staged_lines")));
        }
        if !unstaged.is_empty() {
            lines.push(format!("  [{}] {}{}", state_name(unstaged), path, count("unstaged_lines")));
        }
    }
    if st["files"].as_array().is_none_or(|f| f.is_empty()) {
        lines.push("変更はありません".into());
    }
    st["folder"] = json!(place.folder);
    st["watch"] = json!(watch);
    let mut reply = Reply::json(st).text(lines.join("\n"));
    reply.notes = watch.iter().map(|w| format!("注意: {}", watch_line(w))).collect();
    Ok(reply)
}

async fn diff(args: Args) -> Result<Reply, Fail> {
    if args.has("--staged") && args.has("--unstaged") {
        return usage("--staged と --unstaged は、どちらか 1 つを指定してください");
    }
    let place = Place::open(&args).await?;
    let st = git::git_status(place.at()).await.map_err(said)?;
    let words: Vec<String> = args.words.iter().map(|w| w.replace('\\', "/")).collect();
    if let Some(none) = words.iter().find(|w| !st.files.iter().any(|f| f.path == **w)) {
        return Err(format!("{} に変更はありません（リポジトリのいちばん上からのパスで指定してください。変更のあるファイルは git status で表示します）", none).into());
    }
    let chosen: Vec<_> = st.files.iter().filter(|f| words.is_empty() || words.contains(&f.path)).collect();
    if chosen.len() > 100 {
        return Err(format!("変更のあるファイルが {} 件あります。見るファイルを指定してください", chosen.len()).into());
    }
    let mut out = Vec::new();
    for f in chosen {
        let conflicted = f.staged == "U";
        if !conflicted && !f.staged.is_empty() && !args.has("--unstaged") {
            out.push(("staged", f.path.clone(), git::git_diff(place.at(), f.path.clone(), true, false).await.map_err(said)?.output));
        }
        if (conflicted || !f.unstaged.is_empty()) && !args.has("--staged") {
            out.push(("unstaged", f.path.clone(), git::git_diff(place.at(), f.path.clone(), false, f.unstaged == "?").await.map_err(said)?.output));
        }
    }
    let text: Vec<String> = out.iter().map(|(side, path, d)| format!("### {}{}\n{}", path, if *side == "staged" { "（ステージ済み）" } else { "" }, d.trim_end())).collect();
    let items: Vec<Value> = out.iter().map(|(side, path, d)| json!({ "path": path, "side": side, "diff": d })).collect();
    Ok(Reply::json(json!(items)).text(if text.is_empty() { "変更はありません".into() } else { text.join("\n\n") }))
}

async fn log(args: Args) -> Result<Reply, Fail> {
    let limit = args.number_opt("--limit")?.unwrap_or(30) as usize;
    let place = Place::open(&args).await?;
    Ok(commits(json!(git::git_history(place.at()).await.map_err(said)?), limit))
}

async fn show(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let got = git::git_show(place.at(), args.words[0].clone()).await.map_err(said)?;
    Ok(Reply::json(json!({ "output": got.output })).text(got.output.trim_end()))
}

async fn my_commits(args: Args) -> Result<Reply, Fail> {
    let since = crate::cli::change::date("--since", &args.need("--since"))?;
    let place = Place::open(&args).await?;
    // 時刻を付けないと、git は「その日の今の時刻」から数える
    let count = git::git_my_commits_since(place.at(), format!("{}T00:00:00", since)).await.map_err(said)?;
    Ok(Reply::json(json!({ "since": since, "commits": count })).text(format!("{} 件", count)))
}

// --- コミットと同期 ---

/// ファイルの引数か --all（どちらか 1 つ）
fn chosen_files(args: &Args) -> Result<Vec<String>, Fail> {
    match (args.words.is_empty(), args.has("--all")) {
        (true, false) => usage("ファイル（リポジトリのいちばん上からのパス）か --all を指定してください"),
        (false, true) => usage("ファイルと --all は、どちらか 1 つを指定してください"),
        (true, true) => Ok(vec![".".into()]),
        (false, false) => Ok(args.words.clone()),
    }
}

async fn staged_reply(place: &Place, run: GitRun) -> Result<Reply, Fail> {
    let st = git::git_status(place.at()).await.map_err(said)?;
    let staged: Vec<&str> = st.files.iter().filter(|f| !f.staged.is_empty() && f.staged != "U").map(|f| f.path.as_str()).collect();
    let mut reply = place.ran(run, format!("ステージ済み: {} ファイル", staged.len()));
    reply.json["staged"] = json!(staged);
    Ok(reply)
}

async fn stage(args: Args) -> Result<Reply, Fail> {
    let files = chosen_files(&args)?;
    let place = Place::open(&args).await?;
    // 競合したファイルをステージすると「直した」ことになるので、ここでは受け付けない
    if git::git_status(place.at()).await.map_err(said)?.conflicted {
        return Err("競合しているファイルがあります。先に git resolve で直してください".into());
    }
    let run = git::git_stage(place.at(), files).await.map_err(said)?;
    staged_reply(&place, run).await
}

async fn unstage(args: Args) -> Result<Reply, Fail> {
    let files = chosen_files(&args)?;
    let place = Place::open(&args).await?;
    let run = git::git_unstage(place.at(), files).await.map_err(said)?;
    staged_reply(&place, run).await
}

/// 要約に、タスクの番号を付ける（もう書いてあれば付けない。アプリと同じ形）
fn with_issue(summary: &str, number: i64) -> String {
    let tag = format!("#{}", number);
    let written = summary.match_indices(&tag).any(|(i, _)| !summary[i + tag.len()..].starts_with(|c: char| c.is_ascii_digit()));
    if written {
        summary.to_string()
    } else {
        format!("{} ({})", summary, tag)
    }
}

async fn commit(args: Args) -> Result<Reply, Fail> {
    let issue = args.number_opt("--issue")?;
    if args.has("--closes") && issue.is_none() {
        return usage("--closes は、--issue 番号 と一緒に指定してください");
    }
    let body = body_of(&args)?;
    let place = Place::open(&args).await?;
    if args.has("--closes") {
        place.github()?;
    }
    let st = git::git_status(place.at()).await.map_err(said)?;
    if st.conflicted {
        return Err("競合しているファイルがあります。先に git resolve で直してください".into());
    }
    let Some(summary) = args.get("--message").or_else(|| st.merge_message.clone()).filter(|m| !m.trim().is_empty()) else {
        return usage("--message 要約 を指定してください");
    };
    if args.has("--amend") && !place.local && !st.head.is_empty() && st.unpushed == 0 {
        return Err("直前のコミットは、もうプッシュしてあります。作り直すとほかの人の履歴とずれるので、新しいコミットで直してください".into());
    }
    let found = watched(&place.folder, &json!(st), !args.has("--all")).await?;
    if !found.is_empty() {
        return Err(format!("コミットしていません。\n{}\n無視するか（git ignore）、ステージを外してから（git unstage）、やり直してください", found.iter().map(watch_line).collect::<Vec<_>>().join("\n")).into());
    }
    if args.has("--all") {
        git::git_stage(place.at(), vec![".".into()]).await.map_err(said)?;
    }
    let mut messages = vec![issue.map(|n| with_issue(summary.trim(), n)).unwrap_or(summary)];
    messages.extend(body.filter(|b| !b.trim().is_empty()));
    if args.has("--closes") {
        messages.extend(issue.map(|n| format!("Closes #{}", n)));
    }
    let run = git::git_commit(place.at(), messages, args.has("--amend"), args.has("--allow-empty")).await.map_err(said)?;
    let now = git::git_status(place.at()).await.map_err(said)?;
    let left = if place.local { String::new() } else { format!("（まだ送っていないコミット {} 件）", now.unpushed) };
    let mut reply = place.ran(run, format!("{} に {} をコミットしました{}", now.branch, now.head, left));
    reply.json["commit"] = json!(now.head);
    reply.json["branch"] = json!(now.branch);
    reply.json["unpushed"] = json!(now.unpushed);
    Ok(reply)
}

async fn push(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    place.github()?;
    let (run, name) = match args.get("--branch") {
        Some(b) => (git::git_push_branch(place.at(), b.clone()).await, b),
        None => (git::git_push(place.at()).await, git::git_status(place.at()).await.map_err(said)?.branch),
    };
    Ok(place.ran(run.map_err(said)?, format!("{} を GitHub に送りました", name)))
}

/// プルの前の変更を退避するときの文（アプリと同じ）
const BEFORE_PULL: &str = "プルの前の変更";

async fn pull(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    place.github()?;
    let st = git::git_status(place.at()).await.map_err(said)?;
    if let Some(b) = args.get("--branch").filter(|b| *b != st.branch) {
        if args.has("--stash") {
            return usage("--stash は、今のブランチをプルするときだけ使えます");
        }
        let run = git::git_pull_branch(place.at(), b.clone()).await.map_err(said)?;
        let note = match run.output.as_str() {
            git::PULL_CREATED => format!("{} をこの PC に作りました（切り替えていません）", b),
            git::PULL_LOCAL_AHEAD => format!("{} は、この PC の方が進んでいます（まだプッシュしていないコミットがあります）", b),
            _ => format!("{} を GitHub の最新にしました（切り替えていません）", b),
        };
        return Ok(place.ran(GitRun { command: run.command, output: String::new() }, note));
    }
    let mut stashed = false;
    if args.has("--stash") && !st.files.is_empty() {
        let before = git::git_stashes(place.at()).await.map_err(said)?.len();
        git::git_stash_push(place.at(), BEFORE_PULL.into()).await.map_err(said)?;
        // 改行の違いだけの変更などは退避されない。そのまま戻すと、前からある退避を戻してしまう
        stashed = git::git_stashes(place.at()).await.map_err(said)?.len() > before;
    }
    let run = match git::git_pull(place.at()).await {
        Ok(run) => run,
        Err(e) => {
            let blocked = e.contains("would be overwritten by");
            let conflicted = git::git_status(place.at()).await.map_err(said)?.conflicted;
            let mut why = match place.stopped(e).await {
                Fail::Failed(m) => m,
                other => return Err(other),
            };
            if blocked {
                why.push_str("\n→ この PC の変更が上書きされるので、git が止めました。変更を退避してからプルするときは --stash を付けてください");
            }
            if stashed {
                // 競合していなければ、退避をすぐ戻す
                let back = !conflicted && git::git_stash_pop(place.at(), 0).await.is_ok();
                why.push_str(if back { "\n退避した変更は戻しました" } else { "\nプルの前の変更は、退避したままです（git stash-pop で戻します）" });
            }
            return Err(why.into());
        }
    };
    if stashed {
        if let Err(e) = git::git_stash_pop(place.at(), 0).await {
            return Err(place.stopped(format!("プルはできましたが、退避した変更を戻せませんでした（退避は残っています）\n{}", e)).await);
        }
    }
    Ok(place.ran(run, if stashed { "GitHub の最新を取り込みました（退避した変更は戻しました）" } else { "GitHub の最新を取り込みました" }))
}

async fn fetch(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    place.github()?;
    let run = match args.get("--branch") {
        Some(b) => git::git_fetch_branch(place.at(), b).await,
        None => git::git_fetch(place.at()).await,
    };
    Ok(place.ran(run.map_err(said)?, "GitHub から読みました"))
}

// --- 退避・破棄・無視 ---

async fn stashes(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let all = json!(git::git_stashes(place.at()).await.map_err(said)?);
    let mut lines: Vec<String> = all.as_array().into_iter().flatten().map(|s| format!("{}  {}  {}（{} ファイル）", s["index"], view::time(&s["date"]), s["message"].as_str().unwrap_or(""), s["files"])).collect();
    if lines.is_empty() {
        lines.push("退避はありません".into());
    }
    Ok(Reply::json(all).text(lines.join("\n")))
}

async fn stash(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    if git::git_status(place.at()).await.map_err(said)?.files.is_empty() {
        return Err("退避する変更はありません".into());
    }
    let run = git::git_stash_push(place.at(), args.get("--message").unwrap_or_default()).await.map_err(said)?;
    Ok(place.ran(run, "変更を退避しました（git stash-pop で戻します）"))
}

/// 退避の番号（0 から）
fn stash_index(word: Option<&String>) -> Result<u32, Fail> {
    let Some(word) = word else { return Ok(0) };
    word.parse().or_else(|_| usage(format!("退避の番号は 0 以上の数で指定してください（{} は使えません。番号は git stashes で表示します）", word)))
}

async fn stash_pop(args: Args) -> Result<Reply, Fail> {
    let index = stash_index(args.words.first())?;
    let place = Place::open(&args).await?;
    match git::git_stash_pop(place.at(), index).await {
        Ok(run) => Ok(place.ran(run, "退避した変更を戻しました")),
        Err(e) => Err(place.stopped(e).await),
    }
}

async fn stash_drop(args: Args) -> Result<Reply, Fail> {
    let index = stash_index(args.words.first())?;
    let place = Place::open(&args).await?;
    Ok(place.ran(git::git_stash_drop(place.at(), index).await.map_err(said)?, "退避を削除しました"))
}

async fn discard(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let before = git::git_status(place.at()).await.map_err(said)?.files.len();
    if before == 0 {
        return Err("捨てる変更はありません".into());
    }
    let run = git::git_discard_all(place.at(), args.has("--include-new")).await.map_err(said)?;
    let left = git::git_status(place.at()).await.map_err(said)?.files.len();
    let note = if left > 0 { format!("（{} ファイルは残っています。新しいファイルも削除するときは --include-new を付けます）", left) } else { String::new() };
    Ok(place.ran(run, format!("変更を捨てました{}", note)))
}

/// .gitignore のパターンに当てはまるファイルを git rm で指定する形（先頭の / を取る）
fn pathspec_of(pattern: &str) -> &str {
    pattern.trim_start_matches('/')
}

/// C:/… の形か（.gitignore には、リポジトリの中のパスを書く）
fn changed_by_bash(pattern: &str) -> bool {
    let b = pattern.as_bytes();
    b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
}

async fn ignore(args: Args) -> Result<Reply, Fail> {
    let pattern = args.words[0].trim().to_string();
    if changed_by_bash(&pattern) {
        return usage(format!("{} は、この PC のパスになっています。Git Bash では / で始まる値がパスに変えられるので、コマンドの前に MSYS_NO_PATHCONV=1 を付けてください", pattern));
    }
    if pattern.starts_with('!') || pattern.starts_with('#') {
        return usage("「!」や「#」で始まる行は、.gitignore のファイルに直接書いてください");
    }
    let place = Place::open(&args).await?;
    let tracked = git::git_ignore_tracked(place.at(), pattern.clone()).await.map_err(said)?;
    let untrack = (args.has("--untrack") && !tracked.is_empty()).then(|| pathspec_of(&pattern).to_string());
    let run = git::git_ignore_add(place.at(), pattern.clone(), untrack, true).await.map_err(said)?;
    let left = git::git_ignore_tracked(place.at(), pattern).await.map_err(said)?;
    let mut reply = place.ran(run, "");
    if !left.is_empty() {
        reply = reply.note(format!("注意: {} ファイルは、もう git で管理しているので無視されません（{}{}）。管理から外すときは --untrack を付けてください", left.len(), left.iter().take(3).cloned().collect::<Vec<_>>().join("・"), if left.len() > 3 { " など" } else { "" }));
    }
    reply.json["still_tracked"] = json!(left);
    Ok(reply)
}

// --- ブランチとコミット ---

async fn branches(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let all = json!(git::git_branches(place.at()).await.map_err(said)?);
    let line = |b: &Value| {
        let word = |key: &str| b[key].as_str().unwrap_or("");
        let remote = match b["upstream"].as_str() {
            _ if place.local => String::new(),
            _ if b["gone"] == true => "  GitHub では削除されています".into(),
            Some(u) => format!("  {} より {} コミット先、{} コミット後", u, b["ahead"], b["behind"]),
            None => "  GitHub にない".into(),
        };
        format!("{} {}  {} {}  {}{}", if b["current"] == true { "*" } else { " " }, word("name"), word("head"), view::time(&b["date"]), word("subject"), remote)
    };
    let text: Vec<String> = all.as_array().into_iter().flatten().map(line).collect();
    Ok(Reply::json(all).text(text.join("\n")))
}

/// 変更を退避するときの文（アプリの「作業をする」と同じ。戻ったときに見つけられる）
pub fn work_stash(branch: &str) -> String {
    format!("{} の作業中", branch)
}

/// そのブランチを離れるときに退避した変更の番号（いちばん新しいもの。src/lib/workChoice.ts の findWorkStash と同じ）
pub async fn find_work_stash(folder: &str, branch: &str) -> Result<Option<u32>, String> {
    let want = format!("On {}: {}", branch, work_stash(branch));
    Ok(git::git_stashes(folder.to_string()).await?.into_iter().filter(|s| s.message == want).map(|s| s.index).min())
}

/// 変更があるときは、--stash か --bring を選んでもらう。退避したら true
async fn leave(place: &Place, args: &Args) -> Result<bool, Fail> {
    if args.has("--stash") && args.has("--bring") {
        return usage("--stash と --bring は、どちらか 1 つを指定してください");
    }
    let st = git::git_status(place.at()).await.map_err(said)?;
    if let Some(op) = &st.operation {
        return Err(format!("{} の途中です。git continue で終えるか、git abort でやめてから切り替えてください", op).into());
    }
    if st.files.is_empty() || args.has("--bring") {
        return Ok(false);
    }
    if !args.has("--stash") {
        return Err(format!("変更が {} ファイルあります。退避して今のブランチに残すなら --stash、持っていくなら --bring を付けるか、先にコミットしてください", st.files.len()).into());
    }
    let from = if st.branch.is_empty() { st.head } else { st.branch };
    git::git_stash_push(place.at(), work_stash(&from)).await.map_err(said)?;
    Ok(true)
}

/// 切り替えた結果に、退避のことを付ける
async fn moved(place: &Place, done: Result<GitRun, String>, stashed: bool, to: &str, what: String) -> Result<Reply, Fail> {
    let run = done.map_err(|e| format!("{}{}", explain(&e), if stashed { "\n変更は退避したままです（git stash-pop で戻します）" } else { "" }))?;
    let mut reply = place.ran(run, what);
    if stashed {
        reply = reply.note("変更は退避しました（元のブランチに戻ってから、git stash-pop で戻します）");
    }
    if let Some(i) = find_work_stash(&place.folder, to).await.map_err(said)? {
        reply = reply.note(format!("前にこのブランチで退避した変更があります（git stash-pop {} で戻します）", i));
    }
    Ok(reply)
}

async fn switch(args: Args) -> Result<Reply, Fail> {
    let to = args.words[0].trim().to_string();
    let place = Place::open(&args).await?;
    // 退避してから「そのブランチはない」で止まらないように、先に見る
    if !git::git_branches(place.at()).await.map_err(said)?.iter().any(|b| b.name == to) {
        return Err(format!("この PC に、ブランチ「{}」はありません（GitHub にあるものは git pull --branch {} で持ってきます。新しく作るときは git create-branch です）", to, to).into());
    }
    let stashed = leave(&place, &args).await?;
    let done = git::git_switch(place.at(), to.clone(), false, None).await;
    moved(&place, done, stashed, &to, format!("{} に切り替えました", to)).await
}

async fn create_branch(args: Args) -> Result<Reply, Fail> {
    let name = args.words[0].trim().to_string();
    let place = Place::open(&args).await?;
    let run = git::git_switch(place.at(), name.clone(), true, args.get("--from")).await.map_err(said)?;
    Ok(place.ran(run, format!("{} を作って切り替えました", name)))
}

async fn detach(args: Args) -> Result<Reply, Fail> {
    let to = args.words[0].clone();
    let place = Place::open(&args).await?;
    let stashed = leave(&place, &args).await?;
    let done = git::git_detach(place.at(), to.clone()).await;
    moved(&place, done, stashed, "", format!("{} を取り出しました。作業を始めるときは git create-branch でブランチを作ってください", to)).await
}

async fn rename_branch(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let run = git::git_rename_branch(place.at(), args.words[0].clone(), args.words[1].clone()).await.map_err(said)?;
    Ok(place.ran(run, format!("{} の名前を {} に変えました（GitHub のブランチの名前は変わりません）", args.words[0], args.words[1])))
}

async fn remove_branch(args: Args, force: bool) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let run = git::git_delete_branch(place.at(), args.words[0].clone(), force).await.map_err(|e| {
        let more = if e.contains("not fully merged") { "\n→ マージしていないコミットがあります。それでも削除するときは git force-delete-branch です" } else { "" };
        format!("{}{}", explain(&e), more)
    })?;
    Ok(place.ran(run, format!("この PC の {} を削除しました（GitHub のブランチは残ります）", args.words[0])))
}

async fn delete_branch(args: Args) -> Result<Reply, Fail> {
    remove_branch(args, false).await
}

async fn force_delete_branch(args: Args) -> Result<Reply, Fail> {
    remove_branch(args, true).await
}

async fn set_upstream(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    place.github()?;
    let run = git::git_set_upstream(place.at(), args.words[0].clone()).await.map_err(said)?;
    Ok(place.ran(run, format!("{0} のプッシュとプルの相手を origin/{0} にしました", args.words[0])))
}

async fn tag(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let run = git::git_tag(place.at(), args.words[0].clone(), args.get("--at")).await.map_err(said)?;
    Ok(place.ran(run, format!("タグ {} を付けました", args.words[0])))
}

/// 競合で止まることのある操作の結果
async fn applied(place: Place, done: Result<GitRun, String>, note: String) -> Result<Reply, Fail> {
    match done {
        Ok(run) => Ok(place.ran(run, note)),
        Err(e) => Err(place.stopped(e).await),
    }
}

async fn merge(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let done = git::git_merge(place.at(), args.words[0].clone()).await;
    applied(place, done, format!("{} を取り込みました", args.words[0])).await
}

/// 作り直すコミットのうち、もう GitHub にあるものの数（target より先の、今のブランチのコミット）
fn pushed_after(folder: &str, target: &str) -> Result<u32, Fail> {
    let range = format!("{}..HEAD", target);
    let count = |more: &[&str]| -> Result<u32, String> {
        let got = run(Path::new(folder), &[&["rev-list", "--count"], more, &["--end-of-options", &range]].concat())?;
        got.output.trim().parse().map_err(|_| format!("コミットの数を読めませんでした: {}", got.output))
    };
    let all = count(&[]).map_err(said)?;
    Ok(all - count(&["--not", "--remotes", "--not"]).map_err(said)?.min(all))
}

/// もうプッシュしたコミットは作り直さない（ほかの人の履歴とずれるため）
fn not_pushed(folder: &str, target: &str, instead: &str) -> Result<(), Fail> {
    match pushed_after(folder, target)? {
        0 => Ok(()),
        n => Err(format!("もうプッシュしたコミットが {} 件入っています。作り直すとほかの人の履歴とずれるので、{}", n, instead).into()),
    }
}

async fn rebase(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    not_pushed(&place.folder, &args.words[0], "代わりに git merge で取り込んでください")?;
    let done = git::git_rebase(place.at(), args.words[0].clone()).await;
    applied(place, done, format!("今のブランチを {} の先に付け替えました", args.words[0])).await
}

async fn cherry_pick(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let done = git::git_cherry_pick(place.at(), args.words[0].clone()).await;
    applied(place, done, format!("{} の変更を取り込みました", args.words[0])).await
}

async fn revert(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let done = git::git_revert(place.at(), args.words[0].clone()).await;
    applied(place, done, format!("{} の変更を打ち消すコミットを作りました", args.words[0])).await
}

async fn back_to(args: Args, mode: &str) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    if mode != "hard" {
        not_pushed(&place.folder, &args.words[0], "変更を打ち消すときは git revert を使ってください")?;
    }
    let before = git::git_status(place.at()).await.map_err(said)?.head;
    let run = git::git_reset(place.at(), args.words[0].clone(), mode.into()).await.map_err(said)?;
    let mut reply = place.ran(run, format!("今のブランチを {} まで戻しました（前の先頭は {}）", args.words[0], before));
    reply.json["before"] = json!(before);
    Ok(reply)
}

async fn reset(args: Args) -> Result<Reply, Fail> {
    let mode = if args.has("--soft") { "soft" } else { "mixed" };
    back_to(args, mode).await
}

async fn reset_hard(args: Args) -> Result<Reply, Fail> {
    back_to(args, "hard").await
}

// --- 競合 ---

/// 競合の印で囲まれた 1 か所
#[derive(Debug, PartialEq)]
struct Clash {
    start: usize,
    end: usize,
    ours: String,
    theirs: String,
}

/// 競合の印を探す。印が残っていても形が崩れているときは、left が true
fn clashes(text: &str) -> (Vec<Clash>, bool) {
    let (mut found, mut left) = (Vec::new(), false);
    let mut now: Option<(Clash, u8)> = None;
    for (i, line) in text.lines().enumerate() {
        let is = |mark: &str| line.strip_prefix(mark).is_some_and(|r| r.is_empty() || r.starts_with(' '));
        if is("<<<<<<<") {
            left = true;
            now = Some((Clash { start: i + 1, end: 0, ours: String::new(), theirs: String::new() }, 0));
            continue;
        }
        left |= is(">>>>>>>");
        let Some((c, part)) = &mut now else { continue };
        if is("|||||||") && *part == 0 {
            *part = 1;
        } else if is("=======") && *part < 2 {
            *part = 2;
        } else if is(">>>>>>>") {
            c.end = i + 1;
            found.extend(now.take().map(|(c, _)| c));
        } else {
            let to = match *part {
                0 => &mut c.ours,
                1 => continue,
                _ => &mut c.theirs,
            };
            to.push_str(line);
            to.push('\n');
        }
    }
    (found, left)
}

/// 競合したファイルの中身（UTF-8 でない文字は「�」になる）。画像など、文字でないファイルは None。
/// 印は半角の英数字の行なので、Shift_JIS などのファイルでも場所は分かる
fn conflict_text(folder: &str, file: &str) -> Result<Option<String>, Fail> {
    match std::fs::read(Path::new(folder).join(file)) {
        Ok(bytes) if bytes.contains(&0) => Ok(None),
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) => Err(format!("{} を読めませんでした: {}", file, e).into()),
    }
}

async fn conflicts(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let st = git::git_status(place.at()).await.map_err(said)?;
    let all: Vec<String> = st.files.iter().filter(|f| f.staged == "U").map(|f| f.path.clone()).collect();
    let words: Vec<String> = args.words.iter().map(|w| w.replace('\\', "/")).collect();
    if let Some(none) = words.iter().find(|w| !all.contains(w)) {
        return Err(format!("{} は競合していません（競合しているもの: {}）", none, if all.is_empty() { "なし".into() } else { all.join("・") }).into());
    }
    let (mut out, mut lines) = (Vec::new(), Vec::new());
    for file in all.iter().filter(|f| words.is_empty() || words.contains(f)) {
        let got = git::git_conflict_file(place.at(), file.clone()).await.map_err(said)?;
        let text = if got.missing { None } else { conflict_text(&place.folder, file)? };
        let parts = text.as_deref().map(|t| clashes(t).0).unwrap_or_default();
        lines.push(match (got.missing, &text) {
            (true, _) => format!("{}: 片方で消されています（--take で選ぶ）", file),
            (_, None) => format!("{}: 文字でないファイル（--take で選ぶ）", file),
            _ if got.binary => format!("{}: {} か所（UTF-8 でないファイルなので、日本語は正しく表示できません。同じ文字コードのまま直してください）", file, parts.len()),
            _ => format!("{}: {} か所", file, parts.len()),
        });
        for c in &parts {
            lines.push(format!("  {}〜{} 行目\n  --- ours（今のブランチ）\n{}  --- theirs（取り込む側）\n{}", c.start, c.end, c.ours, c.theirs));
        }
        let parts: Vec<Value> = parts.iter().map(|c| json!({ "start_line": c.start, "end_line": c.end, "ours": c.ours, "theirs": c.theirs })).collect();
        out.push(json!({ "path": file, "binary": !got.missing && text.is_none(), "utf8": !got.binary, "missing": got.missing, "parts": parts }));
    }
    if lines.is_empty() {
        lines.push("競合はありません".into());
    }
    let mut reply = Reply::json(json!({ "operation": st.operation, "from": st.merge_from, "files": out })).text(lines.join("\n"));
    if st.operation.as_deref() == Some("rebase") {
        reply = reply.note("リベースの途中なので、ours が付け替える先、theirs が自分のコミットです");
    }
    Ok(reply)
}

async fn resolve(args: Args) -> Result<Reply, Fail> {
    let file = args.words[0].replace('\\', "/");
    let take = args.get("--take");
    if args.has("--edited") == take.is_some() {
        return usage("--edited（自分で直した）か --take ours|theirs|delete の、どちらか 1 つを指定してください");
    }
    if let Some(wrong) = take.as_deref().filter(|t| !["ours", "theirs", "delete"].contains(t)) {
        return usage(format!("--take は ours・theirs・delete のどれかです（{} は使えません）", wrong));
    }
    let place = Place::open(&args).await?;
    let conflicted = |st: crate::git::RepoStatus| -> Vec<String> { st.files.into_iter().filter(|f| f.staged == "U").map(|f| f.path).collect() };
    let before = conflicted(git::git_status(place.at()).await.map_err(said)?);
    if !before.contains(&file) {
        return Err(format!("{} は競合していません（競合しているもの: {}）", file, if before.is_empty() { "なし".into() } else { before.join("・") }).into());
    }
    let run = match take {
        Some(side) => git::git_take_side(place.at(), file.clone(), side).await,
        None => {
            let got = git::git_conflict_file(place.at(), file.clone()).await.map_err(said)?;
            if got.missing {
                return Err(format!("{} は作業フォルダにありません。消したままにするときは --take delete です", file).into());
            }
            if conflict_text(&place.folder, &file)?.is_some_and(|t| clashes(&t).1) {
                return Err(format!("{} に、競合の印（<<<<<<< や >>>>>>>）が残っています。直してからやり直してください", file).into());
            }
            if got.binary {
                git::git_stage(place.at(), vec![file.clone()]).await
            } else {
                git::git_resolve_conflict(place.at(), file.clone(), got.text).await
            }
        }
    };
    let run = run.map_err(said)?;
    let now = git::git_status(place.at()).await.map_err(said)?;
    let next = if now.operation.is_some() { "git continue で先へ進めます" } else { "競合は全部直りました" };
    let left = conflicted(now);
    let mut reply = place.ran(run, format!("{} を直しました（{}）", file, if left.is_empty() { next.to_string() } else { format!("残り: {}", left.join("・")) }));
    reply.json["left"] = json!(left);
    Ok(reply)
}

async fn go_on(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let st = git::git_status(place.at()).await.map_err(said)?;
    let Some(op) = st.operation.clone() else { return Err("途中で止まっている操作はありません".into()) };
    if st.conflicted {
        let files: Vec<&str> = st.files.iter().filter(|f| f.staged == "U").map(|f| f.path.as_str()).collect();
        return Err(format!("まだ競合しているファイルがあります: {}（git resolve で直してください）", files.join("・")).into());
    }
    // マージは、コミットすると終わる
    let done = if op == "merge" {
        git::git_commit(place.at(), vec![st.merge_message.unwrap_or_else(|| "マージ".into())], false, false).await
    } else {
        git::git_continue(place.at(), op.clone()).await
    };
    applied(place, done, format!("{} を先へ進めました", op)).await
}

async fn abort(args: Args) -> Result<Reply, Fail> {
    let place = Place::open(&args).await?;
    let Some(op) = git::git_status(place.at()).await.map_err(said)?.operation else { return Err("途中で止まっている操作はありません".into()) };
    let run = git::git_abort(place.at(), op.clone()).await.map_err(said)?;
    Ok(place.ran(run, format!("{} をやめて、始める前に戻しました", op)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-151（1.1 単体テスト仕様書）: 競合の場所を読む・印が残っていれば見つける（変更 23）
    #[test]
    fn finds_conflict_marks() {
        let text = "a\n<<<<<<< HEAD\n自分\n||||||| base\n元\n=======\n相手 1\n相手 2\n>>>>>>> origin/main\nb\n";
        assert_eq!(clashes(text), (vec![Clash { start: 2, end: 9, ours: "自分\n".into(), theirs: "相手 1\n相手 2\n".into() }], true));
        // 見出しの線（=======）だけなら、競合ではない
        assert_eq!(clashes("題\n=======\n本文\n"), (vec![], false));
        assert!(clashes("a\n>>>>>>> main\n").1);
        assert!(clashes("a\r\n<<<<<<< HEAD\r\nx\r\n").1);
    }

    // UT-155: Shift_JIS のファイルでも競合の印を見つける・Git Bash が変えたパターンを受け取らない
    #[test]
    fn finds_marks_in_any_encoding() {
        let sb = crate::git::scenario_tests::Sandbox::new("cli-sjis");
        let dir = sb.dir("r");
        crate::git::scenario_tests::init_repo(&dir);
        // 「表示」の Shift_JIS（0x95 0x5C 0x8E 0xA6）
        std::fs::write(dir.join("a.cpp"), b"<<<<<<< HEAD\r\n// \x95\x5c\x8e\xa6\r\n=======\r\nint b;\r\n>>>>>>> x\r\n").unwrap();
        std::fs::write(dir.join("b.png"), b"\x89PNG\0<<<<<<< ").unwrap();
        let folder = dir.to_string_lossy();
        let (parts, left) = clashes(&conflict_text(&folder, "a.cpp").unwrap().unwrap());
        assert_eq!((parts.len(), parts[0].theirs.as_str(), left), (1, "int b;\n", true));
        assert_eq!(conflict_text(&folder, "b.png"), Ok(None));
        assert!(changed_by_bash("C:/Program Files/Git/Library/") && changed_by_bash("d:\\x"));
        assert!(!changed_by_bash("/Library/") && !changed_by_bash("*.log") && !changed_by_bash("a:b"));
    }

    #[test]
    fn adds_the_issue_number_once() {
        assert_eq!(with_issue("敵を直す", 12), "敵を直す (#12)");
        assert_eq!(with_issue("敵を直す (#12)", 12), "敵を直す (#12)");
        assert_eq!(with_issue("#123 の続き", 12), "#123 の続き (#12)");
    }

    #[test]
    fn reads_the_stash_number() {
        assert_eq!(stash_index(None), Ok(0));
        assert_eq!(stash_index(Some(&"2".into())), Ok(2));
        assert!(stash_index(Some(&"x".into())).is_err());
    }
}
