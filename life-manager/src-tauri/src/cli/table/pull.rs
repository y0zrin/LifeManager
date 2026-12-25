//! プルリク
use super::issue::{explain, set_status, written};
use crate::cli::project::{body_of, Project};
use crate::cli::spec::{flag, many, number_of, one, required, usage, Args, Danger, Fail, Reply, Spec, BODY, BODY_FILE, REPO};
use crate::cli::{payload, view};
use crate::github::history::{format_patches, format_stat};
use crate::github::{actions, pulls};
use serde_json::{json, Value};

pub const TABLE: &[Spec] = &[
    Spec {
        name: "pull list",
        words: &[],
        about: "プルリクの一覧を表示する（開いているものは、承認した人とチェックの結果も出す）",
        opts: &[
            REPO,
            one("--state", "open|merged|closed|all", "開いているもの（省略したとき）・マージしたもの・マージせずに閉じたもの・全部"),
            one("--head", "ブランチ", "このブランチから出したもの（開いているもの。なければ、いちばん新しいもの）"),
            one("--limit", "数", "表示する数（省略すると全部）"),
        ],
        danger: Danger::Read,
        covers: &["list_pulls", "pull_verdicts", "commits_checks", "branch_pull"],
        run: |a| Box::pin(pull_list(a)),
    },
    Spec {
        name: "pull show",
        words: &["番号"],
        about: "プルリクの中身（本文・会話・レビュー・マージできるか）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["pull_detail"],
        run: |a| Box::pin(show(a)),
    },
    Spec {
        name: "pull diff",
        words: &["番号"],
        about: "プルリクで変更したファイルと差分を表示する",
        opts: &[REPO, flag("--stat", "ファイルの名前と、行の数だけを表示する"), one("--path", "パス", "このファイル（フォルダなら、その中のファイル）だけを表示する")],
        danger: Danger::Read,
        covers: &["pull_files"],
        run: |a| Box::pin(diff(a)),
    },
    Spec {
        name: "pull commits",
        words: &["番号"],
        about: "プルリクに入っているコミットを表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["pull_commits"],
        run: |a| Box::pin(commits(a)),
    },
    Spec {
        name: "pull checks",
        words: &["番号"],
        about: "プルリクのチェック（Actions など）の結果を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["commit_checks"],
        run: |a| Box::pin(checks(a)),
    },
    Spec {
        name: "pull info",
        words: &[],
        about: "プルリクを作成・マージするときに使う情報（ブランチの一覧・既定のブランチ・使えるマージの方法）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["pull_repo_info"],
        run: |a| Box::pin(info(a)),
    },
    Spec {
        name: "pull compare",
        words: &[],
        about: "プルリクを作成する前に、GitHub にある 2 つのブランチの違いを表示する",
        opts: &[
            REPO,
            required("--head", "ブランチ", "変更のあるブランチ"),
            one("--base", "ブランチ", "マージする先（省略すると既定のブランチ）"),
            flag("--diff", "差分も表示する"),
        ],
        danger: Danger::Read,
        covers: &["compare_branches"],
        run: |a| Box::pin(compare(a)),
    },
    Spec {
        name: "pull create",
        words: &[],
        about: "プルリクを作成する（ブランチは、先に GitHub へプッシュしておく）",
        opts: &[
            REPO,
            required("--head", "ブランチ", "変更のあるブランチ"),
            one("--base", "ブランチ", "マージする先（省略すると既定のブランチ）"),
            one("--title", "題", "題（省略すると、--closes のタスクの題か、最後のコミットの 1 行目）"),
            BODY,
            BODY_FILE,
            many("--closes", "番号", "マージしたときに閉じるタスク（本文に Closes を書き、状態を「チェック待ち」にする）"),
            many("--reviewer", "名前", "レビューを頼む人"),
            flag("--draft", "下書きで作成する"),
        ],
        danger: Danger::Write,
        covers: &["create_pull"],
        run: |a| Box::pin(create(a)),
    },
    Spec {
        name: "pull edit",
        words: &["番号"],
        about: "プルリクの題と本文を変更する",
        opts: &[REPO, one("--title", "題", "新しい題"), BODY, BODY_FILE],
        danger: Danger::Write,
        covers: &["update_pull"],
        run: |a| Box::pin(edit(a)),
    },
    Spec {
        name: "pull close",
        words: &["番号"],
        about: "プルリクを、マージせずに閉じる",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(set_state(a, "closed")),
    },
    Spec {
        name: "pull reopen",
        words: &["番号"],
        about: "マージせずに閉じたプルリクを、開き直す",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(set_state(a, "open")),
    },
    Spec {
        name: "pull merge",
        words: &["番号"],
        about: "プルリクをマージする",
        opts: &[
            REPO,
            one("--method", "merge|squash|rebase", "マージの方法（省略すると、リポジトリで使えるものを merge・squash・rebase の順に選ぶ）"),
            flag("--delete-branch", "マージしたあとに、GitHub のブランチを削除する"),
        ],
        danger: Danger::Confirm,
        covers: &["merge_pull"],
        run: |a| Box::pin(merge(a)),
    },
    Spec {
        name: "pull review",
        words: &["番号"],
        about: "レビューを送る（承認・修正の依頼・コメント）。送ったレビューは削除できない",
        opts: &[REPO, flag("--approve", "承認する"), flag("--request-changes", "修正を依頼する"), flag("--comment", "コメントだけを送る"), BODY, BODY_FILE],
        danger: Danger::Confirm,
        covers: &["review_pull"],
        run: |a| Box::pin(review(a)),
    },
    Spec {
        name: "pull comment",
        words: &["番号"],
        about: "プルリクにコメントを追加する（--path と --line を付けると、差分の行に付ける）",
        opts: &[
            REPO,
            BODY,
            BODY_FILE,
            one("--path", "パス", "コメントを付けるファイル"),
            one("--line", "行の番号", "コメントを付ける行（変更したあとの番号）"),
            flag("--old", "変更する前の行に付ける（消した行など。--line は変更する前の番号）"),
        ],
        danger: Danger::Write,
        covers: &["comment_pull", "comment_pull_line"],
        run: |a| Box::pin(comment(a)),
    },
    Spec {
        name: "pull edit-comment",
        words: &["番号", "コメントの番号"],
        about: "プルリクの会話の、自分のコメントを編集する（コメントの番号は pull show 番号 で確認する。レビューと行のコメントは編集できない）",
        opts: &[REPO, BODY, BODY_FILE],
        danger: Danger::Write,
        covers: &["edit_pull_comment"],
        run: |a| Box::pin(edit_comment(a)),
    },
    Spec {
        name: "pull reviewers",
        words: &["番号"],
        about: "レビューを頼む人を追加する・取り消す",
        opts: &[REPO, many("--add", "名前", "レビューを頼む人"), many("--remove", "名前", "頼むのを取り消す人")],
        danger: Danger::Write,
        covers: &["set_pull_reviewers"],
        run: |a| Box::pin(reviewers(a)),
    },
    Spec {
        name: "pull update-branch",
        words: &["番号"],
        about: "マージする先の新しいコミットを、GitHub の上でプルリクのブランチに取り込む",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &["update_pull_branch"],
        run: |a| Box::pin(update_branch(a)),
    },
    Spec {
        name: "pull draft",
        words: &["番号"],
        about: "プルリクを下書きにする（--off で、レビューを頼める状態にする）",
        opts: &[REPO, flag("--off", "下書きをやめる")],
        danger: Danger::Write,
        covers: &["set_pull_draft"],
        run: |a| Box::pin(draft(a)),
    },
    Spec {
        name: "pull delete-branch",
        words: &["番号"],
        about: "マージしたか閉じたプルリクの、GitHub のブランチを削除する",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["delete_pull_branch"],
        run: |a| Box::pin(branch(a, false)),
    },
    Spec {
        name: "pull restore-branch",
        words: &["番号"],
        about: "削除したプルリクのブランチを、最後のコミットから作り直す",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &["restore_pull_branch"],
        run: |a| Box::pin(branch(a, true)),
    },
];

/// 本文の「Closes #45」「fixes: #3」など（マージすると、そのタスクを閉じる言葉）の番号。画面の src/lib/pulls.ts の closingIssues と同じ
pub fn closing_issues(body: &str) -> Vec<i64> {
    const WORDS: [&str; 9] = ["close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved"];
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut found: Vec<i64> = Vec::new();
    for (at, _) in body.match_indices('#') {
        let digits: String = body[at + 1..].chars().take_while(char::is_ascii_digit).collect();
        let after = body[at + 1 + digits.len()..].chars().next();
        let before = body[..at].trim_end();
        // 番号の前には、空白が要る（「closes#1」は GitHub も閉じない）
        if digits.is_empty() || after.is_some_and(is_word) || before.len() == at {
            continue;
        }
        let before = before.strip_suffix(':').unwrap_or(before).trim_end();
        let word: String = before.chars().rev().take_while(|c| is_word(*c)).collect::<Vec<_>>().into_iter().rev().collect();
        if let Some(n) = digits.parse::<i64>().ok().filter(|n| WORDS.contains(&word.to_lowercase().as_str()) && !found.contains(n)) {
            found.push(n);
        }
    }
    found
}

/// 本文に、閉じるタスクの Closes がなければ、頭に足す
fn with_closes(body: &str, closes: &[i64]) -> String {
    let already = closing_issues(body);
    let lines: Vec<String> = closes.iter().filter(|n| !already.contains(n)).map(|n| format!("Closes #{}", n)).collect();
    [lines.join("\n"), body.to_string()].into_iter().filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("\n\n")
}

fn state_of(p: &Value) -> &'static str {
    match (p["merged"] == true, p["state"] == "closed", p["draft"] == true) {
        (true, _, _) => "merged",
        (_, true, _) => "closed",
        (_, _, true) => "draft",
        _ => "open",
    }
}

fn state_name(p: &Value) -> &'static str {
    match state_of(p) {
        "merged" => "マージ済み",
        "closed" => "閉じた",
        "draft" => "下書き",
        _ => "開いている",
    }
}

/// 一覧の 1 行「#12 [開いている] 題  head → base  @a  承認: b  チェック: 失敗 1」
fn line(p: &Value) -> String {
    let word = |key: &str| p[key].as_str().unwrap_or("").to_string();
    let mut out = format!("#{} [{}] {}  {} → {}  @{}", p["number"], state_name(p), word("title"), word("head"), word("base"), word("user"));
    for (key, name) in [("approved", "承認"), ("changes_requested", "修正の依頼")] {
        let people = view::words(&p["verdicts"][key]);
        if !people.is_empty() {
            out.push_str(&format!("  {}: {}", name, people.join("・")));
        }
    }
    let counts: Vec<String> = [("failure", "失敗"), ("pending", "実行中"), ("success", "成功")]
        .iter()
        .filter_map(|(key, name)| p["checks"][key].as_u64().filter(|n| *n > 0).map(|n| format!("{} {}", name, n)))
        .collect();
    if !counts.is_empty() {
        out.push_str(&format!("  チェック: {}", counts.join("・")));
    }
    out
}

async fn pull_list(args: Args) -> Result<Reply, Fail> {
    let state = args.get("--state").unwrap_or_else(|| if args.get("--head").is_some() { "all" } else { "open" }.into());
    if !["open", "merged", "closed", "all"].contains(&state.as_str()) {
        return usage(format!("--state は open・merged・closed・all のどれかです（{} は使えません）", state));
    }
    let limit = args.number_opt("--limit")?.unwrap_or(i64::MAX) as usize;
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let mut all = match args.get("--head") {
        Some(b) => pulls::branch_pull(s.clone(), o.clone(), r.clone(), b).await.map_err(explain)?.into_iter().collect(),
        None => pulls::list_pulls(s.clone(), o.clone(), r.clone()).await.map_err(explain)?,
    };
    all.retain(|x| state == "all" || state == state_of(x) || (state == "open" && state_of(x) == "draft"));
    let total = all.len();
    all.truncate(limit);
    if args.get("--head").is_none() {
        // アプリの一覧と同じく、開いているものだけ、30 件まで。読めなければ付けない
        let open: Vec<&Value> = all.iter().filter(|x| x["state"] == "open").collect();
        let numbers = open.iter().filter_map(|x| x["number"].as_u64()).collect();
        let shas = open.iter().filter_map(|x| view::text(x, "head_sha")).collect();
        let (verdicts, checks) = tokio::join!(pulls::pull_verdicts(s.clone(), o.clone(), r.clone(), numbers), actions::commits_checks(s, o, r, shas));
        let (verdicts, checks) = (verdicts.unwrap_or_default(), checks.unwrap_or_default());
        for x in all.iter_mut().filter(|x| x["state"] == "open") {
            x["verdicts"] = verdicts.get(&x["number"].to_string()).cloned().unwrap_or_default();
            x["checks"] = checks.get(x["head_sha"].as_str().unwrap_or("")).cloned().unwrap_or_default();
        }
    }
    for x in all.iter_mut() {
        if let Some(map) = x.as_object_mut() {
            map.remove("body");
        }
    }
    let all: Vec<Value> = all.into_iter().map(view::lean).collect();
    let text = all.iter().map(line).collect::<Vec<_>>().join("\n");
    let shown = all.len();
    let note = if shown < total { format!("{} 件（{} 件のうち）", shown, total) } else { format!("{} 件", shown) };
    Ok(Reply::json(Value::Array(all)).text(text).note(note))
}

/// プルリク 1 件。GitHub がマージできるかを計算している間は null が返るので、少し待って 1 回だけ読み直す
async fn read(p: &Project, number: i64) -> Result<Value, Fail> {
    let (_, s, o, r) = p.parts();
    let got = pulls::pull_detail(s.clone(), o.clone(), r.clone(), number as u64).await.map_err(explain)?;
    if got["state"] == "open" && got["mergeable"].is_null() {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        return Ok(pulls::pull_detail(s, o, r, number as u64).await.map_err(explain)?);
    }
    Ok(got)
}

/// マージできるか（GitHub の mergeable_state）
fn merge_state(p: &Value) -> &'static str {
    match (p["mergeable"].as_bool(), p["mergeable_state"].as_str().unwrap_or("")) {
        (Some(false), _) | (_, "dirty") => "マージする先と競合しているので、マージできない",
        (_, "draft") => "下書きなので、マージできない",
        (_, "blocked") => "リポジトリの決まり（承認やチェックなど）を満たしていないので、マージできない",
        (_, "behind") => "マージする先のコミットを取り込むまで、マージできない（pull update-branch）",
        (_, "unstable") => "マージできる（終わっていないか、失敗したチェックがある）",
        (Some(true), _) => "マージできる",
        _ => "GitHub が計算している",
    }
}

async fn show(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let mut got = view::lean(read(&p, number).await?);
    let word = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_string();
    let mut text = format!(
        "#{} [{}] {}\n{} → {}  @{}  {} コミット・{} ファイル（+{} −{}）\n{}\n",
        number,
        state_name(&got),
        word(&got, "title"),
        word(&got, "head"),
        word(&got, "base"),
        word(&got, "user"),
        got["commits"],
        got["changed_files"],
        got["additions"],
        got["deletions"],
        word(&got, "url")
    );
    if got["state"] == "open" {
        text.push_str(&format!("{}\n", merge_state(&got)));
        got["merge_state"] = json!(merge_state(&got));
    }
    for (people, name) in [
        (view::words(&got["verdicts"]["approved"]), "承認した人"),
        (view::words(&got["verdicts"]["changes_requested"]), "修正を依頼した人"),
        (view::words(&got["requested_reviewers"]), "レビューを頼まれている人"),
    ] {
        if !people.is_empty() {
            text.push_str(&format!("{}: {}\n", name, people.join("・")));
        }
    }
    let closes = closing_issues(&word(&got, "body"));
    if !closes.is_empty() {
        got["closes"] = json!(closes);
    }
    text.push_str(&format!("\n{}\n", word(&got, "body").trim_end()));
    for e in got["conversation"].as_array().into_iter().flatten().filter(|e| e["event"] == "commented" || e["event"] == "reviewed") {
        let kind = match e["state"].as_str() {
            Some("APPROVED") => "（承認）",
            Some("CHANGES_REQUESTED") => "（修正の依頼）",
            Some(_) => "（レビュー）",
            None => "",
        };
        let id = if e["event"] == "commented" { format!("（コメントの番号: {}）", e["id"]) } else { String::new() };
        text.push_str(&format!("\n--- {} {}{}{}\n{}\n", word(e, "actor"), view::time(&e["at"]), kind, id, word(e, "body").trim_end()));
        for c in e["comments"].as_array().into_iter().flatten() {
            text.push_str(&format!("  {}:{} {}\n", word(c, "path"), c["line"], word(c, "body").trim_end().replace('\n', "\n  ")));
        }
    }
    Ok(Reply::json(got).text(text.trim_end()))
}

/// ファイルの一覧と差分の結果
fn files_reply(files: Vec<Value>, with_patches: bool) -> Reply {
    let mut text = format_stat(&files);
    if with_patches {
        text.push_str(&format_patches(&files));
    }
    let files = files.into_iter().map(|mut f| {
        if let (false, Some(map)) = (with_patches, f.as_object_mut()) {
            map.remove("patch");
        }
        view::lean(f)
    });
    Reply::json(Value::Array(files.collect())).text(text.trim_end())
}

async fn diff(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let mut files = pulls::pull_files(s, o, r, number as u64).await.map_err(explain)?;
    if let Some(path) = args.get("--path") {
        let path = path.replace('\\', "/");
        let folder = format!("{}/", path.trim_end_matches('/'));
        files.retain(|f| f["filename"].as_str().is_some_and(|n| n == path || n.starts_with(&folder)));
        if files.is_empty() {
            return Err(format!("このプルリクでは、{} を変更していません", path).into());
        }
    }
    Ok(files_reply(files, !args.has("--stat")))
}

/// コミットの 1 行「abc1234 2026-12-22 19:00 名前  件名」
fn commit_line(c: &Value) -> String {
    let sha: String = c["sha"].as_str().unwrap_or("").chars().take(7).collect();
    let author = c["author"].as_str().or(c["author_name"].as_str()).unwrap_or("");
    format!("{} {} {}  {}", sha, view::time(&c["date"]), author, view::first_line(&c["message"]))
}

async fn commits(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let all: Vec<Value> = pulls::pull_commits(s, o, r, number as u64).await.map_err(explain)?.into_iter().map(view::lean).collect();
    let text = all.iter().map(commit_line).collect::<Vec<_>>().join("\n");
    Ok(Reply::json(Value::Array(all)).text(text))
}

async fn checks(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let sha = view::text(&read(&p, number).await?, "head_sha").unwrap_or_default();
    let (_, s, o, r) = p.parts();
    let got = view::lean(actions::commit_checks(s, o, r, sha).await.map_err(explain)?);
    let mut lines: Vec<String> = Vec::new();
    for c in got["checks"].as_array().into_iter().flatten() {
        lines.push(format!("{}  {}", super::actions::result_name(c["status"].as_str(), c["conclusion"].as_str()), c["name"].as_str().unwrap_or("")));
    }
    for c in got["statuses"].as_array().into_iter().flatten() {
        lines.push(format!("{}  {}", super::actions::result_name(None, c["state"].as_str()), c["context"].as_str().unwrap_or("")));
    }
    if lines.is_empty() {
        lines.push("チェックはありません".into());
    }
    Ok(Reply::json(got).text(lines.join("\n")))
}

async fn info(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    Ok(Reply::json(pulls::pull_repo_info(s, o, r).await.map_err(explain)?))
}

/// マージする先（省略すると既定のブランチ）
async fn base_of(p: &Project, args: &Args) -> Result<String, Fail> {
    if let Some(b) = args.get("--base") {
        return Ok(b);
    }
    let (_, s, o, r) = p.parts();
    let info = pulls::pull_repo_info(s, o, r).await.map_err(explain)?;
    Ok(view::text(&info, "default_branch").unwrap_or_else(|| "main".into()))
}

async fn compare(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (head, base) = (args.need("--head"), base_of(&p, &args).await?);
    let (_, s, o, r) = p.parts();
    let got = pulls::compare_branches(s, o, r, base.clone(), head.clone()).await.map_err(explain)?;
    let commits: Vec<Value> = got["commits"].as_array().into_iter().flatten().cloned().map(view::lean).collect();
    let files = files_reply(got["files"].as_array().cloned().unwrap_or_default(), args.has("--diff"));
    let mut text = format!("{} は {} より {} コミット先、{} コミット後\n", head, base, got["ahead_by"], got["behind_by"]);
    for c in &commits {
        text.push_str(&format!("{}\n", commit_line(c)));
    }
    text.push_str(files.text.as_deref().unwrap_or(""));
    let json = json!({ "head": head, "base": base, "status": got["status"], "ahead_by": got["ahead_by"], "behind_by": got["behind_by"], "commits": commits, "files": files.json });
    Ok(Reply::json(json).text(text.trim_end()))
}

async fn create(args: Args) -> Result<Reply, Fail> {
    let text = body_of(&args)?;
    let closes = args.all("--closes").iter().map(|n| number_of(n)).collect::<Result<Vec<i64>, Fail>>()?;
    let p = Project::open(&args)?;
    let (head, base) = (args.need("--head"), base_of(&p, &args).await?);
    let (_, s, o, r) = p.parts();
    let mut title = args.get("--title").unwrap_or_default();
    for (i, n) in closes.iter().enumerate() {
        let issue = p.issue(*n).await.map_err(explain)?;
        if i == 0 && title.is_empty() {
            title = view::text(&issue, "title").unwrap_or_default();
        }
    }
    if title.is_empty() {
        let c = pulls::compare_branches(s.clone(), o.clone(), r.clone(), base.clone(), head.clone()).await.map_err(explain)?;
        title = c["commits"].as_array().and_then(|a| a.last()).map(|c| view::first_line(&c["message"]).to_string()).unwrap_or_default();
    }
    let people: Vec<String> = args.all("--reviewer").iter().map(|n| n.trim_start_matches('@').to_string()).collect();
    let body = with_closes(&text.unwrap_or_default(), &closes);
    let made = pulls::create_pull(s, o, r, title, head, base, body, args.has("--draft"), people).await.map_err(explain)?;
    let pull = view::lean(made["pull"].clone());
    let mut notes = vec![format!("{} にプルリク #{} を作成しました", p.full(), pull["number"])];
    if let Some(why) = made["reviewers_error"].as_str() {
        notes.push(format!("注意: レビューは頼めませんでした: {}", why));
    }
    for n in &closes {
        match set_status(&p, *n, "チェック待ち").await {
            Ok(()) => notes.push(format!("#{} の状態を「チェック待ち」にしました", n)),
            Err(e) => notes.push(format!("注意: #{} の状態は変更できませんでした: {}", n, explain(e))),
        }
    }
    let (number, url) = (pull["number"].clone(), pull["url"].clone());
    let mut reply = written(&p, &number, &url, json!({ "pull": pull, "closes": closes, "reviewers_error": made["reviewers_error"] })).await?;
    reply.notes.extend(notes);
    Ok(reply)
}

async fn change(args: &Args, title: Option<String>, body: Option<String>, state: Option<&str>, done: &str) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(args)?;
    let (_, s, o, r) = p.parts();
    let got = view::lean(pulls::update_pull(s, o, r, number as u64, title, body, state.map(String::from)).await.map_err(explain)?);
    let url = got["url"].clone();
    Ok(written(&p, &json!(number), &url, json!({ "pull": got })).await?.note(format!("{} のプルリク #{} を{}", p.full(), number, done)))
}

async fn edit(args: Args) -> Result<Reply, Fail> {
    let (title, body) = (args.get("--title"), body_of(&args)?);
    if title.is_none() && body.is_none() {
        return usage("--title か、--body・--body-file を指定してください");
    }
    change(&args, title, body, None, "変更しました").await
}

async fn set_state(args: Args, state: &'static str) -> Result<Reply, Fail> {
    change(&args, None, None, Some(state), if state == "open" { "開き直しました" } else { "閉じました" }).await
}

/// 使えるマージの方法から選ぶ
fn method_of(wanted: Option<String>, info: &Value) -> Result<String, Fail> {
    let allowed: Vec<&str> = [("merge", "allow_merge_commit"), ("squash", "allow_squash_merge"), ("rebase", "allow_rebase_merge")]
        .iter()
        .filter(|(_, key)| info[*key].as_bool().unwrap_or(true))
        .map(|(name, _)| *name)
        .collect();
    match wanted {
        None => Ok(allowed.first().unwrap_or(&"merge").to_string()),
        Some(m) if !["merge", "squash", "rebase"].contains(&m.as_str()) => usage(format!("--method は merge・squash・rebase のどれかです（{} は使えません）", m)),
        Some(m) if !allowed.contains(&m.as_str()) => Err(format!("このリポジトリでは {} でマージできません（使えるもの: {}）", m, allowed.join("・")).into()),
        Some(m) => Ok(m),
    }
}

async fn merge(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let info = pulls::pull_repo_info(s.clone(), o.clone(), r.clone()).await.map_err(explain)?;
    let method = method_of(args.get("--method"), &info)?;
    let pull = read(&p, number).await?;
    if pull["state"] != "open" {
        return Err(format!("プルリク #{} は開いていません（{}）", number, state_name(&pull)).into());
    }
    if pull["draft"] == true {
        return Err(format!("プルリク #{} は下書きなので、マージできません。先に pull draft {} --off で下書きをやめてください", number, number).into());
    }
    if pull["mergeable"] == false {
        return Err(format!("プルリク #{} は、{} と競合しているので、マージできません。ブランチで競合を直してプッシュしてください", number, pull["base"].as_str().unwrap_or("")).into());
    }
    let head = view::text(&pull, "head").unwrap_or_default();
    let delete = args.has("--delete-branch") && pull["same_repo"] == true && pull["head"] != info["default_branch"];
    let sha = view::text(&pull, "head_sha").unwrap_or_default();
    let done = pulls::merge_pull(s, o, r, number as u64, method.clone(), sha, delete.then(|| head.clone())).await.map_err(explain)?;
    let mut notes = vec![format!("{} のプルリク #{} を {} にマージしました（{}）", p.full(), number, pull["base"].as_str().unwrap_or(""), method)];
    if args.has("--delete-branch") {
        notes.push(match done["branch_error"].as_str() {
            Some(why) => format!("注意: ブランチ {} は削除できませんでした: {}", head, why),
            None if delete => format!("GitHub のブランチ {} を削除しました", head),
            None => format!("ブランチ {} は、ほかのリポジトリのものか、既定のブランチなので、削除していません", head),
        });
    }
    // GitHub が閉じるのは、既定のブランチにマージしたときだけ
    let closes = if pull["base"] == info["default_branch"] { closing_issues(pull["body"].as_str().unwrap_or("")) } else { Vec::new() };
    let closed = clear_status(&p, &closes).await;
    if !closed.is_empty() {
        notes.push(format!("閉じたタスク: {}", closed.iter().map(|n| format!("#{}", n)).collect::<Vec<_>>().join("・")));
    }
    let more = json!({ "method": method, "sha": done["sha"], "branch_deleted": done["branch_deleted"], "closed_issues": closed });
    let mut reply = written(&p, &json!(number), &pull["html_url"], more).await?;
    reply.notes.extend(notes);
    Ok(reply)
}

/// マージで閉じたタスクから、状態のラベルを外す（アプリと同じ。GitHub が閉じるまで少しかかるので、10 秒まで待つ）。閉じたものを返す
async fn clear_status(p: &Project, numbers: &[i64]) -> Vec<i64> {
    let mut left = numbers.to_vec();
    let mut closed = Vec::new();
    for _ in 0..5 {
        if left.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        for n in left.clone() {
            let Ok(issue) = p.issue(n).await else { continue };
            if issue["state"] != "closed" {
                continue;
            }
            left.retain(|x| *x != n);
            closed.push(n);
            if let Some(labels) = payload::labels_on_close(&issue) {
                let (h, s, o, r) = p.parts();
                // 外せなくても、マージはできている
                let _ = crate::update_issue(h, s, o, r, n, None, None, None, Some(labels), None, None, None, None, None).await;
            }
        }
    }
    closed
}

/// 書き込んだプルリクの結果
async fn wrote(p: &Project, number: i64, more: Value, note: String) -> Result<Reply, Fail> {
    let url = format!("https://github.com/{}/pull/{}", p.full(), number);
    Ok(written(p, &json!(number), &json!(url), more).await?.note(note))
}

async fn review(args: Args) -> Result<Reply, Fail> {
    let chosen: Vec<(&str, &str)> = [("--approve", "APPROVE"), ("--request-changes", "REQUEST_CHANGES"), ("--comment", "COMMENT")].into_iter().filter(|(f, _)| args.has(f)).collect();
    let [(_, event)] = chosen[..] else {
        return usage("--approve・--request-changes・--comment のどれか 1 つを指定してください");
    };
    let number = args.number(0)?;
    let body = body_of(&args)?.unwrap_or_default();
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    pulls::review_pull(s, o, r, number as u64, event.into(), body).await.map_err(explain)?;
    let what = match event {
        "APPROVE" => "を承認しました",
        "REQUEST_CHANGES" => "に修正を依頼しました",
        _ => "にレビューを送りました",
    };
    wrote(&p, number, json!({ "review": event }), format!("{} のプルリク #{} {}", p.full(), number, what)).await
}

async fn comment(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let Some(body) = body_of(&args)?.filter(|b| !b.trim().is_empty()) else {
        return usage("--body か --body-file（コメントの本文）を指定してください");
    };
    let (path, line) = (args.get("--path"), args.number_opt("--line")?);
    if path.is_some() != line.is_some() || (args.has("--old") && line.is_none()) {
        return usage("差分の行に付けるときは、--path と --line の両方を指定してください");
    }
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    match (path, line) {
        (Some(path), Some(line)) => {
            let sha = view::text(&read(&p, number).await?, "head_sha").unwrap_or_default();
            let side = if args.has("--old") { "LEFT" } else { "RIGHT" };
            pulls::comment_pull_line(s, o, r, number as u64, sha, path.replace('\\', "/"), line as u64, side.into(), body).await.map_err(explain)?;
        }
        _ => pulls::comment_pull(s, o, r, number as u64, body).await.map_err(explain)?,
    }
    wrote(&p, number, json!({}), format!("{} のプルリク #{} にコメントを追加しました", p.full(), number)).await
}

async fn edit_comment(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let (id, body, _) = super::issue::comment_to_edit(&p, &args).await?;
    let (_, s, o, r) = p.parts();
    pulls::edit_pull_comment(s, o, r, id as u64, body).await.map_err(explain)?;
    wrote(&p, number, json!({ "comment_id": id }), format!("{} のプルリク #{} のコメントを編集しました", p.full(), number)).await
}

async fn reviewers(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let people = |name: &str| args.all(name).iter().map(|n| n.trim_start_matches('@').to_string()).collect::<Vec<String>>();
    let (add, remove) = (people("--add"), people("--remove"));
    if add.is_empty() && remove.is_empty() {
        return usage("--add か --remove を指定してください");
    }
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    pulls::set_pull_reviewers(s, o, r, number as u64, add.clone(), remove.clone()).await.map_err(explain)?;
    wrote(&p, number, json!({ "added": add, "removed": remove }), format!("{} のプルリク #{} の、レビューを頼む人を変更しました", p.full(), number)).await
}

async fn update_branch(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let pull = read(&p, number).await?;
    let (_, s, o, r) = p.parts();
    pulls::update_pull_branch(s, o, r, number as u64, view::text(&pull, "head_sha").unwrap_or_default()).await.map_err(explain)?;
    let word = |key: &str| pull[key].as_str().unwrap_or("");
    wrote(&p, number, json!({}), format!("{} に {} のコミットを取り込むよう、GitHub に頼みました", word("head"), word("base"))).await
}

async fn draft(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let on = !args.has("--off");
    let p = Project::open(&args)?;
    let pull = read(&p, number).await?;
    pulls::set_pull_draft(p.session.clone(), view::text(&pull, "node_id").unwrap_or_default(), on).await.map_err(explain)?;
    let what = if on { "下書きにしました" } else { "レビューを頼める状態にしました" };
    wrote(&p, number, json!({ "draft": on }), format!("{} のプルリク #{} を{}", p.full(), number, what)).await
}

async fn branch(args: Args, restore: bool) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let pull = read(&p, number).await?;
    let head = view::text(&pull, "head").unwrap_or_default();
    if pull["state"] == "open" {
        return Err(format!("プルリク #{} は、まだ開いています。マージするか閉じてから実行してください", number).into());
    }
    if pull["same_repo"] != true {
        return Err(format!("ブランチ {} は、ほかのリポジトリのものなので、変更できません", head).into());
    }
    let (_, s, o, r) = p.parts();
    if restore {
        pulls::restore_pull_branch(s, o, r, head.clone(), view::text(&pull, "head_sha").unwrap_or_default()).await.map_err(explain)?;
    } else {
        pulls::delete_pull_branch(s, o, r, head.clone()).await.map_err(explain)?;
    }
    let what = if restore { "作り直しました" } else { "削除しました（pull restore-branch で作り直せます）" };
    wrote(&p, number, json!({ "branch": head }), format!("GitHub のブランチ {} を{}", head, what)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-145（1.1 単体テスト仕様書）: マージで閉じるタスクの読み取りと、本文への追加（変更 23）
    #[test]
    fn reads_and_adds_closing_words() {
        assert_eq!(closing_issues("Closes #45\nfixes: #3 と Resolved #45、close #7。"), [45, 3, 7]);
        assert_eq!(closing_issues("encloses #1 closes#2 closes #3a #4 see #5 closes #"), Vec::<i64>::new());
        assert_eq!(with_closes("中身", &[1, 2]), "Closes #1\nCloses #2\n\n中身");
        assert_eq!(with_closes("fix #1 です", &[1]), "fix #1 です");
        assert_eq!(with_closes("", &[1]), "Closes #1");
        assert_eq!(with_closes("中身", &[]), "中身");
    }

    #[test]
    fn chooses_a_merge_method_the_repository_allows() {
        let info = json!({ "allow_merge_commit": false, "allow_squash_merge": true, "allow_rebase_merge": true });
        assert_eq!(method_of(None, &info), Ok("squash".into()));
        assert_eq!(method_of(Some("rebase".into()), &info), Ok("rebase".into()));
        assert!(matches!(method_of(Some("merge".into()), &info), Err(Fail::Failed(_))));
        assert!(matches!(method_of(Some("x".into()), &info), Err(Fail::Usage(_))));
        assert_eq!(method_of(None, &json!({})), Ok("merge".into()));
    }

    #[test]
    fn shows_a_pull_in_one_line() {
        let p = json!({ "number": 3, "title": "題", "state": "open", "draft": false, "merged": false, "head": "a", "base": "main", "user": "me",
            "verdicts": { "approved": ["x"], "changes_requested": [] }, "checks": { "success": 2, "failure": 1, "pending": 0 } });
        assert_eq!(line(&p), "#3 [開いている] 題  a → main  @me  承認: x  チェック: 失敗 1・成功 2");
        assert_eq!(state_of(&json!({ "state": "closed", "merged": true })), "merged");
        assert_eq!(state_of(&json!({ "state": "open", "draft": true })), "draft");
    }
}
