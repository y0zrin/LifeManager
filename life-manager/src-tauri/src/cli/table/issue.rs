//! タスク（GitHub の Issue。ローカルのみのプロジェクトでは、そのタスク）
use crate::cli::change::{self, DEPENDS, DUE, ESTIMATE, MILESTONE, PARENT, PRIORITY, PROGRESS, RELATED, SECTION, START, STATUS, TYPE};
use crate::cli::project::{body_of, list, parse, Project};
use crate::cli::spec::{flag, many, one, required, usage, yaml, Args, Danger, Fail, Opt, Reply, Spec, BODY, BODY_FILE, REPO};
use crate::cli::{payload, view};
use crate::marks;
use serde_json::{json, Value};

const ASSIGNEE: Opt = many("--assignee", "名前", "担当者（@me は自分）");

pub const TABLE: &[Spec] = &[
    Spec {
        name: "issue list",
        words: &[],
        about: "タスクの一覧を表示する",
        opts: &[
            REPO,
            one("--state", "open|closed|all", "開いているもの（省略したとき）・閉じたもの・全部"),
            one("--search", "文字", "題か本文に入っている文字（番号でもよい）"),
            one("--type", "種別", "種別（イシュー・バグ・メモ・ルーチン）"),
            one("--status", "状態", "状態（未整理・未着手・進行中 など）"),
            one("--priority", "高|中|低", "優先度"),
            one("--section", "セクション", "セクション（プログラマー など）"),
            many("--label", "ラベル", "このラベルが全部付いているもの"),
            one("--assignee", "名前", "担当者（@me は自分、none は担当なし）"),
            one("--milestone", "名前", "マイルストーン（none はなし）"),
            one("--due-by", "YYYY-MM-DD", "この日までに期限が来るもの"),
            flag("--overdue", "期限が過ぎたもの"),
            one("--sort", "new|old|updated|priority|due", "並び（省略すると新しい順）"),
            one("--limit", "数", "表示する数（省略すると全部）"),
            one("--view", "名前", "保存した見方の条件を使う（lifemanager config show views で表示する。ほかの条件は、これに加わる）"),
        ],
        danger: Danger::Read,
        covers: &["list_issues", "refresh_issues"],
        run: |a| Box::pin(issues(a)),
    },
    Spec {
        name: "issue show",
        words: &["番号"],
        about: "タスクの中身（本文・子のタスク）を表示する",
        opts: &[REPO, flag("--comments", "コメントも表示する"), flag("--related", "関連のタスクを、ほかのタスクの側に書いてあるものも探して表示する")],
        danger: Danger::Read,
        covers: &["list_comments", "list_sub_issues"],
        run: |a| Box::pin(show(a)),
    },
    Spec {
        name: "issue history",
        words: &["番号"],
        about: "タスクの変更の履歴を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["list_issue_timeline"],
        run: |a| Box::pin(history(a)),
    },
    Spec {
        name: "issue create",
        words: &[],
        about: "タスクを作成する（種別を省略するとイシュー、状態を省略すると未整理になる）",
        opts: &[
            REPO,
            required("--title", "題", "タスクの題"),
            BODY,
            BODY_FILE,
            one("--template", "ファイル名", "テンプレートの題の頭・ラベル・本文を使う（lifemanager template list で表示する）"),
            TYPE,
            STATUS,
            PRIORITY,
            SECTION,
            ESTIMATE,
            many("--label", "ラベル", "ほかのラベル（lifemanager label list にある名前）"),
            ASSIGNEE,
            MILESTONE,
            START,
            DUE,
            DEPENDS,
            RELATED,
            PROGRESS,
            PARENT,
        ],
        danger: Danger::Write,
        covers: &["create_issue"],
        run: |a| Box::pin(create(a)),
    },
    Spec {
        name: "issue comment",
        words: &["番号"],
        about: "タスクにコメントを追加する",
        opts: &[REPO, BODY, BODY_FILE],
        danger: Danger::Write,
        covers: &["create_comment"],
        run: |a| Box::pin(comment(a)),
    },
    Spec {
        name: "issue edit-comment",
        words: &["番号", "コメントの番号"],
        about: "自分のコメントを編集する（コメントの番号は issue show 番号 --comments で確認する。🆘・解決・引き継ぎのコメントは編集できない）",
        opts: &[REPO, BODY, BODY_FILE],
        danger: Danger::Write,
        covers: &["update_comment"],
        run: |a| Box::pin(edit_comment(a)),
    },
    Spec {
        name: "issue edit",
        words: &["番号…"],
        about: "タスクを変更する（指定した項目だけが変わる。番号を並べると、全部に同じ変更をする）",
        opts: &[
            REPO,
            one("--title", "題", "タスクの題"),
            one("--body", "本文", "本文を書き直す（日程・先行などは、そのまま残る）"),
            BODY_FILE,
            TYPE,
            STATUS,
            PRIORITY,
            SECTION,
            ESTIMATE,
            many("--add-label", "ラベル", "ラベルを追加する（lifemanager label list にある名前）"),
            many("--remove-label", "ラベル", "ラベルを外す"),
            many("--assignee", "名前", "担当者を書き直す（@me は自分、none で全員外す）"),
            many("--add-assignee", "名前", "担当者を追加する"),
            many("--remove-assignee", "名前", "担当者を外す"),
            MILESTONE,
            START,
            DUE,
            DEPENDS,
            RELATED,
            PROGRESS,
            PARENT,
        ],
        danger: Danger::Write,
        covers: &["update_issue", "add_sub_issue", "remove_sub_issue"],
        run: |a| Box::pin(edit(a)),
    },
    Spec {
        name: "issue ask-help",
        words: &["番号"],
        about: "タスクで助けを求める（🆘 のコメントを書く。呼ばれた人のアプリに通知が出る）",
        opts: &[REPO, many("--to", "名前", "呼ぶ人（lifemanager project members で表示する）"), one("--body", "本文", "困っていること"), BODY_FILE],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(help(a, true)),
    },
    Spec {
        name: "issue help-done",
        words: &["番号"],
        about: "助けを求めたことが解決したと書く（✅ のコメント）",
        opts: &[REPO, many("--to", "名前", "助けを求める相手")],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(help(a, false)),
    },
    Spec {
        name: "issue check",
        words: &["番号", "項目…"],
        about: "本文のチェック（- [ ]）を付ける。項目は、書いてある文の始めの部分で指定する",
        opts: &[REPO, flag("--off", "チェックを外す")],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(check(a)),
    },
    Spec {
        name: "issue close",
        words: &["番号…"],
        about: "タスクを閉じる",
        opts: &[
            REPO,
            one("--reason", "completed|not-planned|duplicate", "完了（省略したとき）・予定なし・重複"),
            one("--of", "番号", "重複の元のタスク（--reason duplicate のとき）"),
        ],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(close(a)),
    },
    Spec {
        name: "issue reopen",
        words: &["番号…"],
        about: "閉じたタスクを開き直す（状態は未整理になる）",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &[],
        run: |a| Box::pin(reopen(a)),
    },
];

/// GitHub のエラーを、直し方の分かる文にする
pub fn explain(e: String) -> String {
    payload::describe_error(&e)
}

async fn issues(args: Args) -> Result<Reply, Fail> {
    let (state, sort) = (args.get("--state"), args.get("--sort"));
    if let Some(wrong) = state.as_deref().filter(|s| !["open", "closed", "all"].contains(s)) {
        return usage(format!("--state は open・closed・all のどれかです（{} は使えません）", wrong));
    }
    if let Some(wrong) = sort.as_deref().filter(|s| !["new", "old", "updated", "priority", "due"].contains(s)) {
        return usage(format!("--sort は new・old・updated・priority・due のどれかです（{} は使えません）", wrong));
    }
    let limit = args.number_opt("--limit")?.map(|n| n as usize);
    let p = Project::open(&args)?;
    let view = match args.get("--view") {
        Some(name) => Some(saved_view(&p, &name).await?),
        None => None,
    };
    let from_view = |key: &str| view.as_ref().and_then(|v| v[key].as_str().filter(|x| !x.is_empty()).map(String::from));
    let state = state.or(from_view("state")).unwrap_or_else(|| "open".into());
    let sort = sort.or(from_view("sort")).unwrap_or_else(|| "new".into());
    let asked_me = args.get("--assignee").as_deref() == Some("@me");
    let me = if asked_me || from_view("assignee").as_deref() == Some("@me") { Some(p.login().await.map_err(explain)?) } else { None };
    let (h, s, o, r) = p.parts();
    let raw = list(&crate::list_issues(h, s, o, r, Some(state.clone()), Some(false)).await.map_err(explain)?)?;
    let truncated = raw.len() >= 1000 && !p.is_local();
    let filter = Filter { args: &args, me: me.clone().filter(|_| asked_me), today: chrono::Local::now().format("%Y-%m-%d").to_string() };
    let mut found: Vec<Value> = raw
        .iter()
        .filter(|i| filter.matches_text(i) && view.as_ref().is_none_or(|v| in_view(i, v, me.as_deref())))
        .map(view::issue)
        .filter(|i| filter.matches(i))
        .collect();
    sort_issues(&mut found, &sort);
    let total = found.len();
    if let Some(n) = limit {
        found.truncate(n);
    }
    let lines: Vec<String> = found.iter().map(view::issue_line).collect();
    let mut reply = Reply::json(Value::Array(found)).text(lines.join("\n"));
    reply = reply.note(if lines.len() < total { format!("{} 件（{} 件のうち）", lines.len(), total) } else { format!("{} 件", total) });
    if truncated {
        reply = reply.note("GitHub から読めるのは 1000 件までなので、古いタスクは出ていません");
    }
    Ok(reply)
}

async fn saved_view(p: &Project, name: &str) -> Result<Value, Fail> {
    let (h, s, o, r) = p.parts();
    let all = list(&crate::get_saved_views(h, s, o, r).await.map_err(explain)?)?;
    let names: Vec<&str> = all.iter().filter_map(|v| v["name"].as_str()).collect();
    let found = all.iter().find(|v| v["name"].as_str() == Some(name)).cloned();
    found.ok_or_else(|| format!("保存した見方「{}」がありません（あるもの: {}）", name, if names.is_empty() { "なし".into() } else { names.join("・") }).into())
}

/// 保存した見方の条件に合うか（画面の taskList.ts の matchesLabelFilters と同じ: 種類ごとに どれか／すべて、種類どうしは両方）
fn in_view(raw: &Value, view: &Value, me: Option<&str>) -> bool {
    let labels = view::names(raw, "labels", "name");
    let by_label = view["filters"].as_object().into_iter().flat_map(|f| f.values()).all(|f| {
        let values: Vec<&str> = f["values"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
        let has = |v: &&str| labels.iter().any(|l| l == v);
        values.is_empty() || if f["mode"] == "all" { values.iter().all(has) } else { values.iter().any(has) }
    });
    let assignee = match view["assignee"].as_str().unwrap_or("") {
        "" => true,
        who => view::names(raw, "assignees", "login").iter().any(|a| a == if who == "@me" { me.unwrap_or("") } else { who }),
    };
    let milestone = match &view["milestone"] {
        Value::Null => true,
        m if m == "none" => raw["milestone"].is_null(),
        m => raw["milestone"]["number"] == *m,
    };
    by_label && assignee && milestone
}

struct Filter<'a> {
    args: &'a Args,
    me: Option<String>,
    today: String,
}

impl Filter<'_> {
    fn matches_text(&self, raw: &Value) -> bool {
        let Some(q) = self.args.get("--search").map(|q| q.to_lowercase()) else { return true };
        let has = |key: &str| raw[key].as_str().is_some_and(|t| t.to_lowercase().contains(&q));
        q.trim_start_matches('#').parse::<i64>().is_ok_and(|n| raw["number"] == n) || has("title") || has("body")
    }

    fn matches(&self, i: &Value) -> bool {
        let same = |opt: &str, prefix: &str, key: &str| self.args.get(opt).is_none_or(|v| i[key].as_str() == Some(v.strip_prefix(prefix).unwrap_or(&v)));
        let labels: Vec<&str> = i["labels"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).collect();
        let assignees: Vec<&str> = i["assignees"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).collect();
        let assignee = match self.me.clone().or_else(|| self.args.get("--assignee")) {
            None => true,
            Some(a) if a == "none" => assignees.is_empty(),
            Some(a) => assignees.iter().any(|x| x.eq_ignore_ascii_case(&a)),
        };
        let milestone = match self.args.get("--milestone") {
            None => true,
            Some(m) if m == "none" => i["milestone"].is_null(),
            Some(m) => i["milestone"].as_str() == Some(&m),
        };
        let due = i["due"].as_str();
        same("--type", "種別:", "type")
            && same("--status", "状態:", "status")
            && same("--priority", "優先:", "priority")
            && same("--section", "セクション:", "section")
            && self.args.all("--label").iter().all(|l| labels.contains(&l.as_str()))
            && assignee
            && milestone
            && self.args.get("--due-by").is_none_or(|d| due.is_some_and(|x| x <= d.as_str()))
            && (!self.args.has("--overdue") || (i["state"] == "open" && due.is_some_and(|x| x < self.today.as_str())))
    }
}

/// 並べる（画面の sortIssues と同じ決まり。優先のないタスクは「中」と同じ）
fn sort_issues(list: &mut [Value], key: &str) {
    let text = |i: &Value, k: &str| i[k].as_str().unwrap_or("").to_string();
    let number = |i: &Value| i["number"].as_i64().unwrap_or(0);
    let rank = |i: &Value| match i["priority"].as_str() {
        Some("高") => 0,
        Some("低") => 2,
        _ => 1,
    };
    let due = |i: &Value| i["due"].as_str().unwrap_or("9999").to_string();
    list.sort_by(|a, b| {
        let newer = number(b).cmp(&number(a));
        match key {
            "old" => text(a, "created_at").cmp(&text(b, "created_at")).then(number(a).cmp(&number(b))),
            "updated" => text(b, "updated_at").cmp(&text(a, "updated_at")).then(newer),
            "priority" => rank(a).cmp(&rank(b)).then(newer),
            "due" => due(a).cmp(&due(b)).then(rank(a).cmp(&rank(b))).then(newer),
            _ => text(b, "created_at").cmp(&text(a, "created_at")).then(newer),
        }
    });
}

async fn show(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let raw = p.issue(number).await.map_err(explain)?;
    let mut out = view::issue(&raw);
    let (body, _) = marks::split(raw["body"].as_str().unwrap_or(""));
    let mut text = format!("{}\n{}\n", view::issue_line(&out), yaml(&out));
    out["body"] = json!(body);
    if !body.is_empty() {
        text.push_str(&format!("\n{}\n", body));
    }
    if !out["sub_issues"].is_null() {
        let (h, s, o, r) = p.parts();
        let children: Vec<Value> = list(&crate::list_sub_issues(h, s, o, r, number).await.map_err(explain)?)?.iter().map(view::issue).collect();
        text.push_str("\n子のタスク:\n");
        for c in &children {
            text.push_str(&format!("  {}\n", view::issue_line(c)));
        }
        out["children"] = Value::Array(children);
    }
    if args.has("--related") {
        let (h, s, o, r) = p.parts();
        let all = list(&crate::list_issues(h, s, o, r, Some("all".into()), Some(false)).await.map_err(explain)?)?;
        let mine = marks::related(raw["body"].as_str().unwrap_or(""));
        let linked = |i: &&Value| i["number"].as_i64().is_some_and(|n| n != number && (mine.contains(&n) || marks::related(i["body"].as_str().unwrap_or("")).contains(&number)));
        let related: Vec<Value> = all.iter().filter(linked).map(view::issue).collect();
        text.push_str("\n関連のタスク:\n");
        for r in &related {
            text.push_str(&format!("  {}\n", view::issue_line(r)));
        }
        out["related_issues"] = Value::Array(related);
    }
    if args.has("--comments") {
        let (h, s, o, r) = p.parts();
        let comments: Vec<Value> = list(&crate::list_comments(h, s, o, r, number).await.map_err(explain)?)?.iter().map(view::comment).collect();
        for c in &comments {
            text.push_str(&format!("\n--- {} {}（コメントの番号: {}）\n{}\n", c["author"].as_str().unwrap_or(""), view::time(&c["created_at"]), c["id"], c["body"].as_str().unwrap_or("")));
        }
        out["comments"] = Value::Array(comments);
    }
    Ok(Reply::json(out).text(text.trim_end()))
}

async fn history(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let got = parse(&crate::list_issue_timeline(h, s, o, r, number as u32).await.map_err(explain)?)?;
    Ok(Reply::json(Value::Array(got["events"].as_array().into_iter().flatten().filter_map(view::event).collect())))
}

/// マイルストーンの名前か番号から、番号を決める
pub async fn milestone_of(p: &Project, wanted: &str) -> Result<i64, Fail> {
    let (h, s, o, r) = p.parts();
    let mut all = list(&crate::list_milestones(h.clone(), s.clone(), o.clone(), r.clone()).await.map_err(explain)?)?;
    all.extend(list(&crate::list_closed_milestones(h, s, o, r).await.map_err(explain)?)?);
    Ok(payload::find_milestone(&all, wanted)? as i64)
}

/// --milestone の番号（none は 0 ＝ 外す）
async fn milestone_opt(p: &Project, args: &Args) -> Result<Option<i64>, Fail> {
    match args.get("--milestone") {
        None => Ok(None),
        Some(m) if m == "none" => Ok(Some(0)),
        Some(m) => milestone_of(p, &m).await.map(Some),
    }
}

/// 自分の名前（担当者のオプションに @me があるときだけ読む）
async fn me_of(p: &Project, args: &Args) -> Result<String, Fail> {
    let asked = ["--assignee", "--add-assignee", "--remove-assignee"].iter().any(|o| args.all(o).iter().any(|a| a == "@me"));
    if asked {
        p.login().await.map_err(|e| explain(e).into())
    } else {
        Ok(String::new())
    }
}

/// 見積もりに単位がないときの単位（リポジトリの設定。なければポイント）
async fn unit_of(p: &Project, args: &Args) -> Result<String, Fail> {
    if args.get("--estimate").is_none_or(|v| v == "none" || marks::estimate_label(&v, "").is_some_and(|l| !l.ends_with("pt"))) {
        return Ok("pt".into());
    }
    let (h, s, o, r) = p.parts();
    let config = parse(&crate::get_estimate_config(h, s, o, r).await.map_err(explain)?)?;
    Ok(config["unit"].as_str().unwrap_or("pt").to_string())
}

/// 付けるラベルが、リポジトリにあるかを確認する。見積もりのラベルは、アプリと同じ色で先に作る
async fn check_labels(p: &Project, wanted: &[String]) -> Result<(), Fail> {
    if wanted.is_empty() {
        return Ok(());
    }
    let (h, s, o, r) = p.parts();
    let existing: Vec<String> = list(&crate::list_labels(h.clone(), s.clone(), o.clone(), r.clone()).await.map_err(explain)?)?.iter().filter_map(|l| view::text(l, "name")).collect();
    let mut unknown = change::unknown_labels(wanted, &existing, &[]);
    if unknown.iter().any(|l| l.starts_with("状態:")) {
        // ボードで追加した状態は、まだだれも使っていないと、ラベルがない
        let board = parse(&crate::get_board_config(h.clone(), s.clone(), o.clone(), r.clone()).await.map_err(explain)?)?;
        unknown = change::unknown_labels(&unknown, &existing, &view::names(&board, "columns", "key"));
    }
    if !unknown.is_empty() {
        return Err(format!(
            "リポジトリにないラベルです: {}（一覧は lifemanager label list、新しく作るときは lifemanager label create。リポジトリの持ち主に限ります）",
            unknown.join("・")
        )
        .into());
    }
    for l in wanted.iter().filter(|l| marks::estimate(l).is_some() && !existing.contains(l)) {
        // 作れなくても、付けるときに GitHub が作る（色が付かないだけ）
        let _ = crate::create_label(h.clone(), s.clone(), o.clone(), r.clone(), l.clone(), "39C5CF".into(), "見積もり".into()).await;
    }
    Ok(())
}

/// 親を付け替える（none なら外す）。current は今の親
async fn set_parent(p: &Project, args: &Args, number: i64, current: Option<i64>) -> Result<(), Fail> {
    let Some(wanted) = args.get("--parent") else { return Ok(()) };
    let (h, s, o, r) = p.parts();
    if wanted == "none" {
        if let Some(parent) = current {
            crate::remove_sub_issue(h, s, o, r, parent, number).await.map_err(explain)?;
        }
        return Ok(());
    }
    let parent = crate::cli::spec::number_of(&wanted)?;
    if Some(parent) != current {
        crate::add_sub_issue(h, s, o, r, parent, number, Some(true)).await.map_err(explain)?;
    }
    Ok(())
}

/// 書き込みの結果（だれが・どこに・何番）
pub async fn written(p: &Project, number: &Value, url: &Value, extra: Value) -> Result<Reply, Fail> {
    let mut json = json!({ "login": p.login().await.unwrap_or_default(), "repo": p.full(), "number": number, "url": url });
    if let (Some(to), Value::Object(more)) = (json.as_object_mut(), extra) {
        to.extend(more);
    }
    let url = url.as_str().map(|u| format!(" {}", u)).unwrap_or_default();
    Ok(Reply::json(json).text(format!("#{}{}", number, url)))
}

/// 開いているタスクの状態を変える（「チェック待ち」など。もうその状態なら何もしない）
pub async fn set_status(p: &Project, number: i64, status: &str) -> Result<(), String> {
    let issue = p.issue(number).await?;
    let (mut labels, wanted) = (view::names(&issue, "labels", "name"), format!("状態:{}", status));
    if issue["state"] != "open" || labels.contains(&wanted) {
        return Ok(());
    }
    labels.retain(|l| !l.starts_with("状態:"));
    labels.push(wanted);
    let (h, s, o, r) = p.parts();
    crate::update_issue(h, s, o, r, number, None, None, None, Some(labels), None, None, None, None, None).await.map(|_| ())
}

/// 付かなかったものがあれば、案内を付ける
fn with_dropped(reply: Reply, dropped: &[String]) -> Reply {
    if dropped.is_empty() {
        return reply;
    }
    reply.note(format!("注意: GitHub は {} を付けませんでした。リポジトリに書き込む権限と、担当者がリポジトリのメンバーかを確認してください", dropped.join("・")))
}

/// 番号ごとに実行して、結果をまとめる（1 つならその結果、2 つ以上なら並び）。途中で失敗したら、終わった番号も伝える
async fn each<F, Fut>(args: &Args, run: F) -> Result<Reply, Fail>
where
    F: Fn(i64) -> Fut,
    Fut: std::future::Future<Output = Result<Reply, Fail>>,
{
    let numbers = (0..args.words.len()).map(|i| args.number(i)).collect::<Result<Vec<i64>, Fail>>()?;
    let mut done: Vec<Reply> = Vec::new();
    for n in &numbers {
        match run(*n).await {
            Ok(r) => done.push(r),
            Err(Fail::Failed(why)) if !done.is_empty() => {
                let ok: Vec<String> = numbers[..done.len()].iter().map(|n| format!("#{}", n)).collect();
                return Err(format!("#{} で失敗しました: {}\n{} は終わっています。残りはまだ実行していません", n, why, ok.join("・")).into());
            }
            Err(e) => return Err(e),
        }
    }
    if done.len() == 1 {
        return Ok(done.remove(0));
    }
    let text: Vec<String> = done.iter().map(|r| r.stdout(false)).collect();
    let notes = done.iter().flat_map(|r| r.notes.clone()).collect();
    Ok(Reply { json: Value::Array(done.into_iter().map(|r| r.json).collect()), text: Some(text.join("\n")), notes })
}

async fn create(args: Args) -> Result<Reply, Fail> {
    let mut text = body_of(&args)?;
    let p = Project::open(&args)?;
    let mut title = args.need("--title");
    let mut base = args.all("--label");
    if let Some(file) = args.get("--template") {
        let (h, s, o, r) = p.parts();
        let all = crate::list_issue_templates(h, s, o, r).await.map_err(explain)?;
        let Some(t) = all.iter().find(|t| t.file == file || t.name == file) else {
            let names: Vec<&str> = all.iter().map(|t| t.file.as_str()).collect();
            return Err(format!("テンプレート「{}」がありません（あるもの: {}）", file, if names.is_empty() { "なし".into() } else { names.join("・") }).into());
        };
        base.extend(t.labels.iter().cloned());
        if !title.starts_with(t.title.trim()) {
            title = format!("{}{}", t.title, title);
        }
        text = text.or_else(|| Some(t.body.clone()));
    }
    let labels = payload::task_labels(&change::labels(&args, &base, &unit_of(&p, &args).await?)?);
    let body = change::body(&args, "", text, None)?;
    let assignees = change::assignees(&args, &[], &me_of(&p, &args).await?).unwrap_or_default();
    let milestone = milestone_opt(&p, &args).await?.filter(|m| *m != 0);
    check_labels(&p, &labels).await?;
    let (h, s, o, r) = p.parts();
    let people = if assignees.is_empty() { None } else { Some(assignees.clone()) };
    let made = parse(&crate::create_issue(h, s, o, r, title, body, labels.clone(), milestone, people, None).await.map_err(explain)?)?;
    let number = made["number"].as_i64().unwrap_or(0);
    if let Err(e) = set_parent(&p, &args, number, None).await {
        let why = match e {
            Fail::Usage(m) | Fail::Failed(m) | Fail::Confirm(m) => m,
        };
        return Err(format!("タスク #{} は作成しましたが、親を付けられませんでした: {}", number, why).into());
    }
    let dropped = payload::dropped_fields(&labels, &assignees, milestone.map(|m| m as u32), &made);
    let reply = written(&p, &made["number"], &made["html_url"], json!({ "dropped": dropped, "issue": view::issue(&made) })).await?;
    Ok(with_dropped(reply.note(format!("{} にタスク #{} を作成しました", p.full(), number)), &dropped))
}

async fn edit(args: Args) -> Result<Reply, Fail> {
    let text = body_of(&args)?;
    if args.words.len() > 1 && (text.is_some() || args.get("--title").is_some()) {
        return usage("題と本文は、番号が 1 つのときだけ変更できます");
    }
    if !args.any_value_except(&["--repo"]) {
        return usage("変更する項目を指定してください（使える項目は lifemanager issue edit --help で表示します）");
    }
    let p = Project::open(&args)?;
    let (unit, me, milestone) = (unit_of(&p, &args).await?, me_of(&p, &args).await?, milestone_opt(&p, &args).await?);
    let (p, args, text, unit, me) = (&p, &args, &text, &unit, &me);
    each(args, |n| async move {
        let raw = p.issue(n).await.map_err(explain)?;
        let (now_labels, now_body) = (view::names(&raw, "labels", "name"), raw["body"].as_str().unwrap_or(""));
        let labels = Some(change::labels(args, &now_labels, unit)?).filter(|l| *l != now_labels);
        let body = Some(change::body(args, now_body, text.clone(), Some(n))?).filter(|b| b != now_body);
        let assignees = change::assignees(args, &view::names(&raw, "assignees", "login"), me);
        let added: Vec<String> = labels.iter().flatten().filter(|l| !now_labels.contains(l)).cloned().collect();
        check_labels(p, &added).await?;
        let title = args.get("--title");
        let mut done = raw.clone();
        if title.is_some() || labels.is_some() || body.is_some() || assignees.is_some() || milestone.is_some() {
            let (h, s, o, r) = p.parts();
            done = parse(&crate::update_issue(h, s, o, r, n, title, body, None, labels.clone(), milestone, assignees.clone(), None, None, None).await.map_err(explain)?)?;
        }
        let parent = view::number_in_url(raw["parent_issue_url"].as_str());
        set_parent(p, args, n, parent).await?;
        let dropped = payload::dropped_fields(&labels.unwrap_or_default(), &assignees.unwrap_or_default(), milestone.filter(|m| *m != 0).map(|m| m as u32), &done);
        let reply = written(p, &json!(n), &done["html_url"], json!({ "dropped": dropped, "issue": view::issue(&done) })).await?;
        Ok(with_dropped(reply.note(format!("{} の #{} を変更しました", p.full(), n)), &dropped))
    })
    .await
}

async fn check(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let raw = p.issue(number).await.map_err(explain)?;
    let now = raw["body"].as_str().unwrap_or("").to_string();
    let mut body = now.clone();
    for item in &args.words[1..] {
        body = marks::check(&body, item, !args.has("--off"))?;
    }
    let (h, s, o, r) = p.parts();
    if body != now {
        crate::update_issue(h, s, o, r, number, None, Some(body.clone()), None, None, None, None, None, None, None).await.map_err(explain)?;
    }
    let (done, left) = (body.matches("- [x]").count(), body.matches("- [ ]").count());
    let reply = written(&p, &json!(number), &raw["html_url"], json!({ "checked": done, "total": done + left })).await?;
    Ok(reply.note(format!("{} の #{} のチェック: {}/{}", p.full(), number, done, done + left)))
}

async fn comment(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let Some(body) = body_of(&args)?.filter(|b| !b.trim().is_empty()) else {
        return usage("--body か --body-file（コメントの本文）を指定してください");
    };
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let made = parse(&crate::create_comment(h, s, o, r, number, body, None).await.map_err(explain)?)?;
    let reply = written(&p, &json!(number), &made["html_url"], json!({ "comment_id": made["id"] })).await?;
    Ok(reply.note(format!("{} の #{} にコメントを追加しました", p.full(), number)))
}

/// 編集してよいコメントか（その番号のタスクかプルリクにある・自分が書いた・アプリが決まった形で読み取るコメントではない。#567）。
/// GitHub は、書き込める人ならほかの人のコメントも編集でき、番号が違っていても受け付けるので、送る前に見る
fn editable<'a>(comments: &'a [Value], me: &str, number: i64, id: i64) -> Result<&'a Value, String> {
    let Some(c) = comments.iter().find(|c| c["id"].as_i64() == Some(id)) else {
        return Err(format!("#{} に、番号 {} のコメントはありません", number, id));
    };
    let author = c["user"]["login"].as_str().unwrap_or("");
    if me.is_empty() || !author.eq_ignore_ascii_case(me) {
        return Err(format!("このコメントを書いたのは @{} です。編集できるのは、自分のコメントに限ります", author));
    }
    if marks::is_fixed_comment(c["body"].as_str().unwrap_or("")) {
        return Err("🆘・解決・引き継ぎのコメントは、アプリが決まった形で読み取るので編集できません".into());
    }
    Ok(c)
}

/// コマンドの引数から、編集するコメントの番号・新しい文・今の文を決める（プルリクの会話でも使う）
pub async fn comment_to_edit(p: &Project, args: &Args) -> Result<(i64, String, String), Fail> {
    let (number, id) = (args.number(0)?, args.number(1)?);
    let Some(body) = body_of(args)?.filter(|b| !b.trim().is_empty()) else {
        return usage("--body か --body-file（コメントの本文）を指定してください");
    };
    let (h, s, o, r) = p.parts();
    let comments = list(&crate::list_comments(h, s, o, r, number).await.map_err(explain)?)?;
    let now = editable(&comments, &p.login().await.map_err(explain)?, number, id)?["body"].as_str().unwrap_or("").to_string();
    Ok((id, body, now))
}

async fn edit_comment(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let p = Project::open(&args)?;
    let (id, body, now) = comment_to_edit(&p, &args).await?;
    let (h, s, o, r) = p.parts();
    let made = parse(&crate::update_comment(h, s, o, r, number, id, body, Some(now)).await.map_err(explain)?)?;
    let reply = written(&p, &json!(number), &made["html_url"], json!({ "comment_id": id })).await?;
    Ok(reply.note(format!("{} の #{} のコメントを編集しました", p.full(), number)))
}

/// 🆘 のコメントと、その解決（画面の src/lib/help.ts と同じ形。見えない印で、アプリが見分ける）
fn help_body(to: &[String], message: &str, asking: bool) -> String {
    let names: String = to.iter().map(|t| format!(" @{}", t.trim_start_matches('@'))).collect();
    if !asking {
        return format!("✅ **解決しました**（🆘 助けてください への返事）{}\n\n<!-- lm:help-done -->", names);
    }
    format!("🆘 **助けてください**{}\n<!-- lm:help -->\n\n{}", names, message.trim()).trim_end().to_string()
}

async fn help(args: Args, asking: bool) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let message = if asking { body_of(&args)?.unwrap_or_default() } else { String::new() };
    if asking && message.trim().is_empty() {
        return usage("--body か --body-file で、困っていることを書いてください");
    }
    let p = Project::open(&args)?;
    let (h, s, o, r) = p.parts();
    let made = parse(&crate::create_comment(h, s, o, r, number, help_body(&args.all("--to"), &message, asking), None).await.map_err(explain)?)?;
    let reply = written(&p, &json!(number), &made["html_url"], json!({ "comment_id": made["id"] })).await?;
    Ok(reply.note(format!("{} の #{} に{}を書きました", p.full(), number, if asking { "助けを求めるコメント" } else { "解決したこと" })))
}

async fn close(args: Args) -> Result<Reply, Fail> {
    let (reason, how) = match args.get("--reason").as_deref() {
        None | Some("completed") => ("completed", "完了"),
        Some("not-planned") | Some("not_planned") => ("not_planned", "予定なし"),
        Some("duplicate") => ("duplicate", "重複"),
        Some(other) => return usage(format!("--reason は completed・not-planned・duplicate のどれかです（{} は使えません）", other)),
    };
    let of = args.number_opt("--of")?;
    if (reason == "duplicate") != of.is_some() {
        return usage("重複として閉じるときは、--reason duplicate と --of 番号（元のタスク）の両方を指定してください");
    }
    let p = Project::open(&args)?;
    let original = match of {
        Some(n) => p.issue(n).await.map_err(explain)?["id"].as_u64(),
        None => None,
    };
    let p = &p;
    each(&args, |n| async move {
        if of == Some(n) {
            return usage("重複の元に、そのタスク自身は指定できません");
        }
        // 状態のラベルは、アプリで閉じるときと同じく、同じ書き込みで外す（7-26）
        let labels = payload::labels_on_close(&p.issue(n).await.map_err(explain)?);
        let (h, s, o, r) = p.parts();
        let done = parse(&crate::update_issue(h, s, o, r, n, None, None, Some("closed".into()), labels, None, None, Some(reason.into()), original, None).await.map_err(explain)?)?;
        let reply = written(p, &json!(n), &done["html_url"], json!({ "state": "closed", "state_reason": reason })).await?;
        Ok(reply.note(format!("{} の #{} を閉じました（{}）", p.full(), n, how)))
    })
    .await
}

async fn reopen(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let p = &p;
    each(&args, |n| async move {
        // 状態がないと、ボードのどの区画にも入らないので、アプリと同じく「未整理」を付ける
        let mut names = view::names(&p.issue(n).await.map_err(explain)?, "labels", "name");
        let labels = if names.iter().any(|l| l.starts_with("状態:")) {
            None
        } else {
            names.push("状態:未整理".into());
            Some(names)
        };
        let (h, s, o, r) = p.parts();
        let done = parse(&crate::update_issue(h, s, o, r, n, None, None, Some("open".into()), labels, None, None, None, None, None).await.map_err(explain)?)?;
        let reply = written(p, &json!(n), &done["html_url"], json!({ "state": "open", "issue": view::issue(&done) })).await?;
        Ok(reply.note(format!("{} の #{} を開き直しました", p.full(), n)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::spec::{parse as read, Parsed};

    fn args(line: &str) -> Args {
        let table: Vec<&Spec> = TABLE.iter().collect();
        let argv: Vec<String> = format!("issue list --repo o/r {}", line).split_whitespace().map(String::from).collect();
        match read(&table, &argv) {
            Ok(Parsed::Run(_, a, _)) => a,
            other => panic!("{:?}", other),
        }
    }

    fn sample(n: i64, title: &str, labels: &[&str], who: &[&str], due: Option<&str>) -> Value {
        json!({
            "number": n, "title": title, "state": "open", "created_at": format!("2026-12-{:02}", n), "updated_at": format!("2026-12-{:02}", 28 - n),
            "body": due.map(|d| format!("<!-- gantt:2026-01-01/{} -->", d)),
            "labels": labels.iter().map(|l| json!({ "name": l })).collect::<Vec<_>>(),
            "assignees": who.iter().map(|l| json!({ "login": l })).collect::<Vec<_>>(),
        })
    }

    // UT-133（1.1 単体テスト仕様書）: タスクの絞り込みと並び（変更 23）
    #[test]
    fn filters_and_sorts_like_the_task_list() {
        let raw = vec![
            sample(1, "ジャンプ", &["種別:バグ", "状態:進行中", "優先:低"], &["Me"], Some("2026-12-20")),
            sample(2, "走る", &["種別:イシュー", "状態:未整理", "優先:高"], &[], Some("2026-12-30")),
            sample(3, "歩く", &["種別:イシュー", "状態:進行中"], &["other"], None),
        ];
        let find = |line: &str, sort: &str, me: Option<&str>| -> Vec<i64> {
            let a = args(line);
            let f = Filter { args: &a, me: me.map(String::from), today: "2026-12-22".into() };
            let mut out: Vec<Value> = raw.iter().filter(|i| f.matches_text(i)).map(view::issue).filter(|i| f.matches(i)).collect();
            sort_issues(&mut out, sort);
            out.iter().filter_map(|i| i["number"].as_i64()).collect()
        };
        assert_eq!(find("", "new", None), [3, 2, 1]);
        assert_eq!(find("", "old", None), [1, 2, 3]);
        assert_eq!(find("", "updated", None), [1, 2, 3]);
        assert_eq!(find("", "priority", None), [2, 3, 1]);
        assert_eq!(find("", "due", None), [1, 2, 3]);
        assert_eq!(find("--status 進行中", "new", None), [3, 1]);
        assert_eq!(find("--type 種別:バグ", "new", None), [1]);
        assert_eq!(find("--label 種別:イシュー --label 優先:高", "new", None), [2]);
        assert_eq!(find("--assignee none", "new", None), [2]);
        assert_eq!(find("--assignee @me", "new", Some("me")), [1]);
        assert_eq!(find("--overdue", "new", None), [1]);
        assert_eq!(find("--due-by 2026-12-30", "new", None), [2, 1]);
        assert_eq!(find("--search 走", "new", None), [2]);
        assert_eq!(find("--search #3", "new", None), [3]);
    }

    #[test]
    fn applies_a_saved_view() {
        let mut a = sample(1, "a", &["種別:バグ", "優先:高"], &["me"], None);
        a["milestone"] = json!({ "number": 3, "title": "α" });
        let view = |filters: Value, assignee: &str, milestone: Value| json!({ "filters": filters, "assignee": assignee, "milestone": milestone });
        let bug = |mode: &str| json!({ "種別:": { "values": ["種別:バグ", "種別:メモ"], "mode": mode } });
        assert!(in_view(&a, &view(bug("any"), "@me", json!(3)), Some("me")));
        assert!(!in_view(&a, &view(bug("all"), "", Value::Null), None));
        assert!(!in_view(&a, &view(json!({}), "other", Value::Null), None));
        assert!(!in_view(&a, &view(json!({}), "", json!("none")), None));
        assert!(in_view(&a, &json!({ "name": "全部" }), None));
    }

    #[test]
    fn only_my_own_plain_comments_can_be_edited() {
        let c = |id: i64, who: &str, body: &str| json!({ "id": id, "user": { "login": who }, "body": body });
        let all = [c(5_000_000_001, "Me", "届きまs"), c(2, "other", "a"), c(3, "me", "🆘\n<!-- lm:help -->"), c(4, "me", "@other さんに引き継ぎます。")];
        assert_eq!(editable(&all, "me", 12, 5_000_000_001).unwrap()["body"], "届きまs");
        assert!(editable(&all, "me", 12, 2).unwrap_err().contains("@other"));
        assert!(editable(&all, "me", 12, 3).unwrap_err().contains("決まった形"));
        assert!(editable(&all, "me", 12, 4).unwrap_err().contains("決まった形"));
        // ほかのタスクのコメントの番号
        assert!(editable(&all, "me", 12, 9).unwrap_err().contains("ありません"));
        assert!(editable(&all, "", 12, 2).is_err());
    }

    #[test]
    fn writes_the_help_comment_the_app_reads() {
        assert_eq!(help_body(&["a".into(), "@b".into()], "起動しない\n", true), "🆘 **助けてください** @a @b\n<!-- lm:help -->\n\n起動しない");
        assert_eq!(help_body(&[], "", false), "✅ **解決しました**（🆘 助けてください への返事）\n\n<!-- lm:help-done -->");
    }
}
