//! Actions（自動で動くビルドやテスト）と、GitHub のセキュリティのアラート
use super::issue::{explain, written};
use crate::cli::project::Project;
use crate::cli::spec::{flag, many, one, usage, Args, Danger, Fail, Reply, Spec, REPO};
use crate::cli::view;
use crate::github::actions;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub const TABLE: &[Spec] = &[
    Spec {
        name: "actions list",
        words: &[],
        about: "Actions の実行を、新しい順に表示する（最近の 100 件まで）",
        opts: &[
            REPO,
            one("--branch", "ブランチ", "このブランチのもの"),
            flag("--failing", "ワークフローとブランチごとの、いちばん新しい実行が失敗しているもの"),
            one("--limit", "数", "表示する数（省略すると 20）"),
        ],
        danger: Danger::Read,
        covers: &["actions_overview"],
        run: |a| Box::pin(runs(a)),
    },
    Spec {
        name: "actions show",
        words: &["実行の番号"],
        about: "実行のジョブとステップの結果を表示する",
        opts: &[REPO, one("--attempt", "数", "何回目の実行か（省略すると最後のもの）")],
        danger: Danger::Read,
        covers: &["run_jobs"],
        run: |a| Box::pin(show(a)),
    },
    Spec {
        name: "actions log",
        words: &["ジョブの番号"],
        about: "ジョブのログを表示する（ジョブの番号は actions show で表示する。最後の 5000 行まで）",
        opts: &[REPO, one("--tail", "数", "最後の何行か")],
        danger: Danger::Read,
        covers: &["job_log"],
        run: |a| Box::pin(log(a)),
    },
    Spec {
        name: "actions rerun",
        words: &["実行の番号"],
        about: "実行を、もう一度動かす",
        opts: &[REPO, flag("--failed", "失敗したジョブだけを動かす")],
        danger: Danger::Write,
        covers: &["rerun_run"],
        run: |a| Box::pin(rerun(a)),
    },
    Spec {
        name: "actions cancel",
        words: &["実行の番号"],
        about: "動いている実行を止める",
        opts: &[REPO],
        danger: Danger::Write,
        covers: &["cancel_run"],
        run: |a| Box::pin(cancel(a)),
    },
    Spec {
        name: "actions workflows",
        words: &[],
        about: "ワークフローの一覧と、手で実行できるものの入力を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["actions_workflows"],
        run: |a| Box::pin(workflows(a)),
    },
    Spec {
        name: "actions run",
        words: &["ワークフロー"],
        about: "ワークフローを手で実行する（名前・ファイルの名前・番号のどれかで指定する）。中身によっては、公開や配布まで行われる",
        opts: &[REPO, one("--ref", "ブランチ", "実行するブランチかタグ（省略すると既定のブランチ）"), many("--input", "名前=値", "ワークフローに渡す入力")],
        danger: Danger::Confirm,
        covers: &["dispatch_workflow"],
        run: |a| Box::pin(dispatch(a)),
    },
    Spec {
        name: "actions enable",
        words: &[],
        about: "リポジトリで Actions を使うようにする（管理者だけ）",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["set_actions_enabled"],
        run: |a| Box::pin(enable(a, true)),
    },
    Spec {
        name: "actions disable",
        words: &[],
        about: "リポジトリで Actions を使わないようにする（管理者だけ。プッシュしても、ワークフローが動かなくなる）",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &[],
        run: |a| Box::pin(enable(a, false)),
    },
    Spec {
        name: "actions security",
        words: &[],
        about: "GitHub のセキュリティのアラート（Dependabot・コードスキャン）を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &[],
        run: |a| Box::pin(security(a)),
    },
    Spec {
        name: "actions enable-dependabot",
        words: &[],
        about: "使っている部品の弱点を知らせる Dependabot を有効にする（管理者だけ）",
        opts: &[REPO],
        danger: Danger::Confirm,
        covers: &["enable_dependabot"],
        run: |a| Box::pin(enable_dependabot(a)),
    },
    Spec {
        name: "actions permissions",
        words: &[],
        about: "Life Manager App に許可してある GitHub の権限を表示する",
        opts: &[REPO],
        danger: Danger::Read,
        covers: &["installation_permissions"],
        run: |a| Box::pin(permissions(a)),
    },
];

/// 実行・ジョブ・チェックの結果の名前
pub fn result_name(status: Option<&str>, conclusion: Option<&str>) -> &'static str {
    match (conclusion, status) {
        (Some("success"), _) => "成功",
        (Some("failure" | "error"), _) => "失敗",
        (Some("cancelled"), _) => "取り消し",
        (Some("skipped"), _) => "実行なし",
        (Some("timed_out"), _) => "時間切れ",
        (Some("action_required"), _) | (None, Some("waiting" | "action_required")) => "承認待ち",
        (Some("startup_failure"), _) => "開始できず",
        (Some("pending"), _) | (None, Some("in_progress")) => "実行中",
        (None, Some("queued" | "requested" | "pending")) => "順番待ち",
        _ => "判定なし",
    }
}

fn failed(conclusion: Option<&str>) -> bool {
    matches!(conclusion, Some("failure" | "timed_out" | "startup_failure"))
}

/// 実行の結果。もう一度動かして取り消した実行は、直ったわけではないので、前の回の結果
fn result_of(run: &Value) -> Option<&str> {
    run["previous_conclusion"].as_str().or(run["conclusion"].as_str())
}

/// ワークフローとブランチごとの、いちばん新しく終わった実行が失敗しているもの（GitHub は新しい順に返す）
pub fn failing(runs: &[Value]) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    runs.iter()
        .filter(|r| result_of(r).is_some() && seen.insert(format!("{}|{}", r["workflow_id"], r["branch"])))
        .filter(|r| failed(result_of(r)))
        .cloned()
        .collect()
}

fn run_line(r: &Value) -> String {
    let word = |key: &str| r[key].as_str().unwrap_or("");
    format!(
        "{} [{}] {}  {}  {}  @{}  {}",
        r["id"],
        result_name(r["status"].as_str(), result_of(r)),
        word("name"),
        word("branch"),
        word("title"),
        word("actor"),
        view::time(&r["created_at"])
    )
}

async fn runs(args: Args) -> Result<Reply, Fail> {
    let limit = args.number_opt("--limit")?.unwrap_or(20) as usize;
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let got = view::lean(actions::actions_overview(s, o, r).await.map_err(explain)?);
    let mut all = got["runs"].as_array().cloned().unwrap_or_default();
    if let Some(b) = args.get("--branch") {
        all.retain(|r| r["branch"] == b);
    }
    if args.has("--failing") {
        all = failing(&all);
    }
    let total = all.len();
    all.truncate(limit);
    let text = all.iter().map(run_line).collect::<Vec<_>>().join("\n");
    let shown = all.len();
    let mut reply = Reply::json(Value::Array(all)).text(text).note(if shown < total { format!("{} 件（{} 件のうち）", shown, total) } else { format!("{} 件", shown) });
    if got["actions_enabled"] == false {
        reply = reply.note("このリポジトリでは、Actions を使わない設定になっています");
    } else if got["workflow_count"] == 0 {
        reply = reply.note("ワークフローがまだありません（.github/workflows に YAML のファイルを置くと動きます）");
    }
    Ok(reply)
}

async fn show(args: Args) -> Result<Reply, Fail> {
    let (id, attempt) = (args.number(0)?, args.number_opt("--attempt")?);
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let jobs: Vec<Value> = actions::run_jobs(s, o, r, id as u64, attempt.map(|n| n as u64)).await.map_err(explain)?.into_iter().map(view::lean).collect();
    let mut lines = Vec::new();
    for j in &jobs {
        lines.push(format!("ジョブ {} [{}] {}", j["id"], result_name(j["status"].as_str(), j["conclusion"].as_str()), j["name"].as_str().unwrap_or("")));
        for step in j["steps"].as_array().into_iter().flatten() {
            lines.push(format!("  {}. [{}] {}", step["number"], result_name(step["status"].as_str(), step["conclusion"].as_str()), step["name"].as_str().unwrap_or("")));
        }
    }
    if lines.is_empty() {
        lines.push("ジョブはありません（承認を待っているか、まだ始まっていません）".into());
    }
    Ok(Reply::json(Value::Array(jobs)).text(lines.join("\n")))
}

async fn log(args: Args) -> Result<Reply, Fail> {
    let (id, tail) = (args.number(0)?, args.number_opt("--tail")?);
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let got = actions::job_log(s, o, r, id as u64).await.map_err(explain)?;
    let mut lines = view::words(&got["lines"]);
    let start = lines.len().saturating_sub(tail.map(|n| n as usize).unwrap_or(usize::MAX));
    lines.drain(..start);
    let cut = start > 0 || got["truncated"] == true;
    let reply = Reply::json(json!({ "lines": lines, "truncated": cut })).text(lines.join("\n"));
    Ok(if cut { reply.note(format!("最後の {} 行です", lines.len())) } else { reply })
}

/// 書き込んだ実行の結果
async fn wrote(p: &Project, id: i64, more: Value, note: String) -> Result<Reply, Fail> {
    let url = format!("https://github.com/{}/actions/runs/{}", p.full(), id);
    let reply = written(p, &json!(id), &json!(url), more).await?;
    Ok(reply.text(url).note(note))
}

async fn rerun(args: Args) -> Result<Reply, Fail> {
    let id = args.number(0)?;
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    actions::rerun_run(s, o, r, id as u64, args.has("--failed")).await.map_err(explain)?;
    let what = if args.has("--failed") { "失敗したジョブ" } else { "全部のジョブ" };
    wrote(&p, id, json!({}), format!("{} の実行 {} の、{}をもう一度動かしました", p.full(), id, what)).await
}

async fn cancel(args: Args) -> Result<Reply, Fail> {
    let id = args.number(0)?;
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    actions::cancel_run(s, o, r, id as u64).await.map_err(explain)?;
    wrote(&p, id, json!({}), format!("{} の実行 {} を止めるよう、GitHub に頼みました", p.full(), id)).await
}

async fn workflows(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let all = actions::actions_workflows(s, o, r).await.map_err(explain)?;
    let mut lines = Vec::new();
    let mut out = Vec::new();
    for w in all {
        let word = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_string();
        let by_hand = w["dispatch"].is_array();
        let stopped = if w["state"] == "active" { "" } else { "（止めてある）" };
        lines.push(format!("{} {}{}  {}{}", w["id"], word(&w, "name"), stopped, word(&w, "path"), if by_hand { "  手で実行できる" } else { "" }));
        for i in w["dispatch"].as_array().into_iter().flatten() {
            let options = view::words(&i["options"]);
            let kind = if options.is_empty() { word(i, "type") } else { options.join("|") };
            let need = if i["required"] == true { "必ず指定する" } else { "省略できる" };
            lines.push(format!("  --input {}={}  {}（{}、初めの値: {}）", word(i, "name"), kind, word(i, "description"), need, word(i, "default")));
        }
        let mut lean = view::lean(w);
        lean["by_hand"] = json!(by_hand);
        out.push(lean);
    }
    Ok(Reply::json(Value::Array(out)).text(lines.join("\n")))
}

/// 渡す入力を確認する。必ず指定する入力がない・知らない名前・選択肢にない値は、送る前に断る
fn inputs_of(given: &[String], spec: &[Value]) -> Result<Value, Fail> {
    let mut out = Map::new();
    for text in given {
        let Some((name, value)) = text.split_once('=') else {
            return usage(format!("--input は 名前=値 の形で指定してください（{} は使えません）", text));
        };
        let Some(s) = spec.iter().find(|s| s["name"] == name) else {
            let names: Vec<&str> = spec.iter().filter_map(|s| s["name"].as_str()).collect();
            return usage(format!("このワークフローに、入力 {} はありません（あるもの: {}）", name, if names.is_empty() { "なし".into() } else { names.join("・") }));
        };
        let options = view::words(&s["options"]);
        if !options.is_empty() && !options.iter().any(|o| o == value) {
            return usage(format!("入力 {} は {} のどれかです（{} は使えません）", name, options.join("・"), value));
        }
        out.insert(name.into(), json!(value));
    }
    for s in spec.iter().filter(|s| s["required"] == true && s["default"].is_null()) {
        let name = s["name"].as_str().unwrap_or("");
        if !out.contains_key(name) {
            return usage(format!("--input {}=値 を指定してください（{}）", name, s["description"].as_str().unwrap_or("必ず指定する入力です")));
        }
    }
    Ok(Value::Object(out))
}

async fn dispatch(args: Args) -> Result<Reply, Fail> {
    let wanted = args.words[0].clone();
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let all = actions::actions_workflows(s.clone(), o.clone(), r.clone()).await.map_err(explain)?;
    let file = |w: &Value| w["path"].as_str().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
    let Some(w) = all.iter().find(|w| w["name"] == wanted || w["path"] == wanted || file(w) == wanted || w["id"].to_string() == wanted) else {
        let names: Vec<String> = all.iter().map(file).collect();
        return Err(format!("ワークフロー「{}」がありません（あるもの: {}）", wanted, if names.is_empty() { "なし".into() } else { names.join("・") }).into());
    };
    let Some(spec) = w["dispatch"].as_array() else {
        return Err(format!("ワークフロー「{}」は、手で実行できません（ファイルの on: に workflow_dispatch がありません）", wanted).into());
    };
    let inputs = inputs_of(&args.all("--input"), spec)?;
    let branch = match args.get("--ref") {
        Some(b) => b,
        None => view::text(&crate::github::pulls::pull_repo_info(s.clone(), o.clone(), r.clone()).await.map_err(explain)?, "default_branch").unwrap_or_else(|| "main".into()),
    };
    actions::dispatch_workflow(s, o, r, w["id"].as_u64().unwrap_or(0), branch.clone(), inputs.clone()).await.map_err(explain)?;
    let url = format!("https://github.com/{}/actions/workflows/{}", p.full(), file(w));
    let json = json!({ "login": p.login().await.unwrap_or_default(), "repo": p.full(), "workflow": w["name"], "ref": branch, "inputs": inputs, "url": url });
    Ok(Reply::json(json).text(url).note(format!("{} のワークフロー「{}」を {} で実行しました（結果は、少したってから actions list に出ます）", p.full(), w["name"].as_str().unwrap_or(""), branch)))
}

async fn enable(args: Args, on: bool) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    actions::set_actions_enabled(s, o, r, on).await.map_err(explain)?;
    let what = if on { "使うようにしました" } else { "使わないようにしました" };
    Ok(Reply::json(json!({ "repo": p.full(), "actions_enabled": on })).text(p.full()).note(format!("{} で、Actions を{}", p.full(), what)))
}

async fn security(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    let got = actions::actions_overview(s, o, r).await.map_err(explain)?;
    let mut lines = Vec::new();
    for (key, name) in [("dependabot", "Dependabot"), ("code_scanning", "コードスキャン")] {
        let part = &got[key];
        if part["state"] != "ok" {
            lines.push(format!("{}: {}", name, part["message"].as_str().unwrap_or("読めませんでした")));
            continue;
        }
        let alerts = part["alerts"].as_array().cloned().unwrap_or_default();
        lines.push(format!("{}: {} 件", name, alerts.len()));
        for a in &alerts {
            let word = |k: &str| a[k].as_str().unwrap_or("");
            let what = if key == "dependabot" { format!("{}: {}", word("package"), word("summary")) } else { format!("{}: {}:{}", word("rule"), word("path"), a["line"]) };
            lines.push(format!("  #{} [{}] {}  {}", a["number"], word("severity"), what, word("html_url")));
        }
    }
    Ok(Reply::json(view::lean(json!({ "dependabot": got["dependabot"], "code_scanning": got["code_scanning"] }))).text(lines.join("\n")))
}

async fn enable_dependabot(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (_, s, o, r) = p.parts();
    actions::enable_dependabot(s, o, r).await.map_err(explain)?;
    Ok(Reply::json(json!({ "repo": p.full(), "dependabot": true })).text(p.full()).note(format!("{} で、Dependabot を有効にしました", p.full())))
}

async fn permissions(args: Args) -> Result<Reply, Fail> {
    let p = Project::open(&args)?;
    let (_, s, o, _) = p.parts();
    let got = actions::installation_permissions(s, o).await.map_err(explain)?;
    let reply = Reply::json(view::lean(got.clone()));
    Ok(if got["kind"] == "token" { reply.note("自分で作ったトークンで入っているので、App の権限はありません（トークンの権限は status --repo で表示します）") } else { reply })
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-146（1.1 単体テスト仕様書）: 失敗したままの実行と、手で実行するときの入力（変更 23）
    #[test]
    fn finds_the_runs_that_are_still_failing() {
        let run = |id: i64, workflow: i64, branch: &str, conclusion: Value| json!({ "id": id, "workflow_id": workflow, "branch": branch, "conclusion": conclusion });
        let mut retried = run(7, 3, "main", json!("cancelled"));
        retried["previous_conclusion"] = json!("failure");
        let runs = vec![
            run(9, 1, "main", Value::Null), // まだ動いている実行は、結果に数えない
            run(8, 1, "main", json!("failure")),
            retried,
            run(6, 2, "main", json!("success")),
            run(5, 2, "main", json!("failure")), // あとで直っている
            run(4, 2, "dev", json!("timed_out")),
            run(3, 4, "dev", json!("action_required")), // 承認を待っているだけで、失敗ではない
        ];
        let ids: Vec<i64> = failing(&runs).iter().filter_map(|r| r["id"].as_i64()).collect();
        assert_eq!(ids, [8, 7, 4]);
    }

    #[test]
    fn checks_the_inputs_before_sending() {
        let spec = vec![
            json!({ "name": "level", "required": true, "default": null, "options": ["info", "debug"], "description": "どこまで" }),
            json!({ "name": "note", "required": true, "default": "なし", "options": [] }),
        ];
        let given = |list: &[&str]| inputs_of(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &spec);
        assert_eq!(given(&["level=info", "note=a=b"]), Ok(json!({ "level": "info", "note": "a=b" })));
        for wrong in [vec![], vec!["level"], vec!["level=x"], vec!["level=info", "other=1"]] {
            assert!(matches!(given(&wrong), Err(Fail::Usage(_))), "{:?}", wrong);
        }
    }

    #[test]
    fn names_the_results() {
        assert_eq!(result_name(Some("completed"), Some("success")), "成功");
        assert_eq!(result_name(Some("in_progress"), None), "実行中");
        assert_eq!(result_name(None, Some("error")), "失敗");
        assert_eq!(result_name(Some("queued"), None), "順番待ち");
    }
}
