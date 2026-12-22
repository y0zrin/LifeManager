//! タスク（GitHub の Issue。ローカルのみのプロジェクトでは、そのタスク）
use crate::cli::project::{body_of, list, parse, Project};
use crate::cli::spec::{flag, many, one, required, usage, Args, Danger, Fail, Opt, Reply, Spec, BODY, BODY_FILE, REPO};
use crate::cli::{payload, view};
use crate::marks;
use serde_json::{json, Value};

const TYPE: Opt = one("--type", "種別", "種別（イシュー・バグ・メモ・ルーチン）");
const LABEL: Opt = many("--label", "ラベル", "ラベル（lifemanager label list にある名前）");
const ASSIGNEE: Opt = many("--assignee", "名前", "担当者（@me は自分）");
const MILESTONE: Opt = one("--milestone", "名前か番号", "マイルストーン");

pub const TABLE: &[Spec] = &[
    Spec {
        name: "issue list",
        words: &[],
        about: "タスクの一覧を表示する",
        opts: &[
            REPO,
            one("--state", "open|closed|all", "開いているもの（省略したとき）・閉じたもの・全部"),
            one("--search", "文字", "題か本文に入っている文字（番号でもよい）"),
            TYPE,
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
        ],
        danger: Danger::Read,
        covers: &["list_issues", "refresh_issues"],
        run: |a| Box::pin(issues(a)),
    },
    Spec {
        name: "issue show",
        words: &["番号"],
        about: "タスクの中身（本文・子のタスク）を表示する",
        opts: &[REPO, flag("--comments", "コメントも表示する")],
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
        opts: &[REPO, required("--title", "題", "タスクの題"), BODY, BODY_FILE, TYPE, LABEL, ASSIGNEE, MILESTONE],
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
        name: "issue close",
        words: &["番号"],
        about: "タスクを閉じる",
        opts: &[REPO, one("--reason", "completed|not-planned", "完了（省略したとき）か、予定なし")],
        danger: Danger::Write,
        covers: &["update_issue"],
        run: |a| Box::pin(close(a)),
    },
];

/// GitHub のエラーを、直し方の分かる文にする
fn explain(e: String) -> String {
    payload::describe_error(&e)
}

async fn issues(args: Args) -> Result<Reply, Fail> {
    let state = args.get("--state").unwrap_or_else(|| "open".into());
    if !["open", "closed", "all"].contains(&state.as_str()) {
        return usage(format!("--state は open・closed・all のどれかです（{} は使えません）", state));
    }
    let sort = args.get("--sort").unwrap_or_else(|| "new".into());
    if !["new", "old", "updated", "priority", "due"].contains(&sort.as_str()) {
        return usage(format!("--sort は new・old・updated・priority・due のどれかです（{} は使えません）", sort));
    }
    let limit = args.number_opt("--limit")?.map(|n| n as usize);
    let p = Project::open(&args)?;
    let me = if args.get("--assignee").as_deref() == Some("@me") { Some(p.login().await.map_err(explain)?) } else { None };
    let (h, s, o, r) = p.parts();
    let raw = list(&crate::list_issues(h, s, o, r, Some(state.clone()), Some(false)).await.map_err(explain)?)?;
    let truncated = raw.len() >= 1000 && !p.is_local();
    let filter = Filter { args: &args, me, today: chrono::Local::now().format("%Y-%m-%d").to_string() };
    let mut found: Vec<Value> = raw.iter().filter(|i| filter.matches_text(i)).map(view::issue).filter(|i| filter.matches(i)).collect();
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
    let mut text = format!("{}\n{}\n", view::issue_line(&out), serde_yaml::to_string(&out).unwrap_or_default().trim_end());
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
    if args.has("--comments") {
        let (h, s, o, r) = p.parts();
        let comments: Vec<Value> = list(&crate::list_comments(h, s, o, r, number).await.map_err(explain)?)?.iter().map(view::comment).collect();
        for c in &comments {
            text.push_str(&format!("\n--- {} {}\n{}\n", c["author"].as_str().unwrap_or(""), c["created_at"].as_str().unwrap_or(""), c["body"].as_str().unwrap_or("")));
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

/// 担当者の @me を、ログインしているアカウントにする
async fn assignees_of(p: &Project, args: &Args) -> Result<Vec<String>, Fail> {
    let mut out = Vec::new();
    for a in args.all("--assignee") {
        out.push(if a == "@me" { p.login().await.map_err(explain)? } else { a });
    }
    Ok(out)
}

/// マイルストーンの名前か番号から、番号を決める
async fn milestone_of(p: &Project, wanted: &str) -> Result<i64, Fail> {
    let (h, s, o, r) = p.parts();
    let mut all = list(&crate::list_milestones(h.clone(), s.clone(), o.clone(), r.clone()).await.map_err(explain)?)?;
    all.extend(list(&crate::list_closed_milestones(h, s, o, r).await.map_err(explain)?)?);
    Ok(payload::find_milestone(&all, wanted)? as i64)
}

/// 書き込みの結果（だれが・どこに・何番）
async fn written(p: &Project, number: &Value, url: &Value, extra: Value) -> Result<Reply, Fail> {
    let mut json = json!({ "login": p.login().await.unwrap_or_default(), "repo": p.full(), "number": number, "url": url });
    if let (Some(to), Value::Object(more)) = (json.as_object_mut(), extra) {
        to.extend(more);
    }
    let url = url.as_str().map(|u| format!(" {}", u)).unwrap_or_default();
    Ok(Reply::json(json).text(format!("#{}{}", number, url)))
}

async fn create(args: Args) -> Result<Reply, Fail> {
    let body = body_of(&args)?.unwrap_or_default();
    let kind = args.get("--type").map(|t| t.strip_prefix("種別:").unwrap_or(&t).to_string());
    let p = Project::open(&args)?;
    let labels = payload::task_labels(kind.as_deref(), &args.all("--label"));
    let assignees = assignees_of(&p, &args).await?;
    let milestone = match args.get("--milestone") {
        Some(m) => Some(milestone_of(&p, &m).await?),
        None => None,
    };
    let (h, s, o, r) = p.parts();
    let people = if assignees.is_empty() { None } else { Some(assignees.clone()) };
    let made = parse(&crate::create_issue(h, s, o, r, args.need("--title"), body, labels.clone(), milestone, people, None).await.map_err(explain)?)?;
    let dropped = payload::dropped_fields(&labels, &assignees, milestone.map(|m| m as u32), &made);
    let mut reply = written(&p, &made["number"], &made["html_url"], json!({ "dropped": dropped })).await?;
    reply = reply.note(format!("{} にタスク #{} を作成しました", p.full(), made["number"]));
    if !dropped.is_empty() {
        reply = reply.note(format!(
            "注意: GitHub は {} を付けませんでした。リポジトリに書き込む権限と、担当者がリポジトリのメンバーかを確認してください",
            dropped.join("・")
        ));
    }
    Ok(reply)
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

async fn close(args: Args) -> Result<Reply, Fail> {
    let number = args.number(0)?;
    let (reason, how) = match args.get("--reason").as_deref() {
        None | Some("completed") => ("completed", "完了"),
        Some("not-planned") | Some("not_planned") => ("not_planned", "予定なし"),
        Some(other) => return usage(format!("--reason は completed か not-planned です（{} は使えません）", other)),
    };
    let p = Project::open(&args)?;
    // 状態のラベルは、アプリで閉じるときと同じく、同じ書き込みで外す（7-26）
    let labels = payload::labels_on_close(&p.issue(number).await.map_err(explain)?);
    let (h, s, o, r) = p.parts();
    let done = parse(&crate::update_issue(h, s, o, r, number, None, None, Some("closed".into()), labels, None, None, Some(reason.into()), None, None).await.map_err(explain)?)?;
    let reply = written(&p, &json!(number), &done["html_url"], json!({ "state": "closed", "state_reason": reason })).await?;
    Ok(reply.note(format!("{} の #{} を閉じました（{}）", p.full(), number, how)))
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
}
