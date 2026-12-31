import { useCallback, useEffect, useMemo, useState } from "react";
import type { GitHubIssue, GitHubUser } from "../../lib/types";
import {
  STATUS_LABELS,
  ago,
  closingIssues,
  listPulls,
  pullRepoInfo,
  pullStatus,
  pullVerdicts,
  type PullDetail as Detail,
  type PullRepoInfo,
  type PullStatus,
  type PullSummary,
  type Verdicts,
} from "../../lib/pulls";
import { withTransition } from "../../lib/motion";
import { PULL_PERMISSIONS, commitsChecks, isPermissionError, type CheckSummary } from "../../lib/actions";
import { PermissionPrompt } from "../actions/PermissionPrompt";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { PhoneBar, PhoneBtn, PhoneRow, PhoneSeg } from "../phone/PhoneBar";
import { PullDetail } from "../pulls/PullDetail";
import type { StartWith } from "../../lib/notices";
import { CreatePullDialog } from "../pulls/CreatePullDialog";
import { tr, trx, listSep } from "../../lib/i18n";
import { openUrl } from "@tauri-apps/plugin-opener";
import { usePhone } from "../../hooks/usePhone";
import { isEnter } from "../../lib/keys";
import { isMobile } from "../../lib/platform";
import { searchKey } from "../../lib/searchKey";
import { nick, nicknameOf, nicknameTable } from "../../lib/nickname";

type Filter = "open" | "merged" | "closed";
const FILTERS: Filter[] = ["open", "merged", "closed"];
const FILTER_LABELS: Record<Filter, string> = { open: tr("開いている"), merged: tr("マージ済み"), closed: tr("閉じた") };

/** プルリクの流れ（スマホは右の欄に出し、PC は右の欄の title にする。#317） */
const PULL_STEPS = () => [
  tr("ブランチで作業してコミットとプッシュをする（作業をする）"),
  tr("「＋ プルリクを作る」でお願いを出す（Issue とつなげるとマージで閉じます）"),
  tr("チームの人が「変更されたファイル」を見て、承認・修正の依頼・コメント"),
  tr("よければマージ。ブランチを片づけて完了"),
];
const inFilter = (s: PullStatus, f: Filter) => (f === "open" ? s === "open" || s === "draft" : s === f);

interface PullsViewProps {
  owner: string;
  repo: string;
  currentUser: string;
  collaborators: GitHubUser[];
  /** 開いている Issue・閉じた Issue（#45 の題名を出す・つなげる Issue を選ぶ） */
  issues: GitHubIssue[];
  closedIssues: GitHubIssue[];
  onOpenIssue: (n: number) => void;
  /** 見ているプルリク（作業タブから開けるよう、App が持つ） */
  selected: number | null;
  onSelect: (n: number | null) => void;
  /** 作業タブから「プルリクを作る」で来たとき */
  createRequest: { head: string | null; issue: number | null } | null;
  onCreateRequestHandled: () => void;
  /** マージした（Closes で閉じた Issue を読み直す） */
  onMerged: (closes: number[]) => void;
  /** プルリクを作った（つないだ Issue を「チェック待ち」にする） */
  onPullCreatedForIssue?: (issue: number) => void;
  /** 競合を、この PC の作業フォルダで直す（作業フォルダがあるときだけ） */
  onFixLocally?: (pull: Detail) => void;
  /** この PC で今いるブランチ（プルリクを作るときの、はじめの候補） */
  localBranch: string | null;
  /** Actions のその実行を開く（チェックの「ログを見る」） */
  onOpenRun: (runId: number, jobId?: number | null) => void;
  /** 通知のボタンから開いた時に、初めにすること（PullDetail が使う） */
  start?: StartWith | null;
  onStarted?: () => void;
}

/** プルリク: 左に一覧（開いている・マージ済み・閉じた）、右に詳細 */
export function PullsView(props: PullsViewProps) {
  const { owner, repo, currentUser, collaborators, issues, closedIssues, onOpenIssue, selected, onSelect, createRequest, onCreateRequestHandled, onMerged, onPullCreatedForIssue, onFixLocally, localBranch, onOpenRun, start, onStarted } = props;
  const [pulls, setPulls] = useState<PullSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [info, setInfo] = useState<PullRepoInfo | null>(null);
  const [verdicts, setVerdicts] = useState<Record<string, Verdicts>>({});
  const [checks, setChecks] = useState<Record<string, CheckSummary>>({});
  const [filter, setFilter] = useState<Filter>("open");
  const [query, setQuery] = useState("");
  const [create, setCreate] = useState<{ head: string | null; issue: number | null } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const phone = usePhone();
  const [sheet, setSheet] = useState<"search" | "more" | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const list = await listPulls(owner, repo);
      setPulls(list);
      setError(null);
      const open = list.filter((p) => p.state === "open");
      if (open.length > 0) {
        pullVerdicts(owner, repo, open.map((p) => p.number)).then(setVerdicts).catch(() => {});
        // Checks の権限がなければ、チェックの印は出さない
        commitsChecks(owner, repo, open.map((p) => p.head_sha)).then(setChecks).catch(() => {});
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [owner, repo]);

  useEffect(() => {
    setPulls(null);
    setInfo(null);
    setVerdicts({});
    setChecks({});
    load();
    pullRepoInfo(owner, repo).then(setInfo).catch(() => {});
  }, [owner, repo, load]);

  useEffect(() => {
    if (!createRequest) return;
    setCreate(createRequest);
    onCreateRequestHandled();
  }, [createRequest, onCreateRequestHandled]);

  const allIssues = useMemo(() => new Map([...closedIssues, ...issues].map((i) => [i.number, i.title])), [issues, closedIssues]);
  const issueTitle = useCallback((n: number) => allIssues.get(n) ?? null, [allIssues]);

  const counts = useMemo(() => {
    const c: Record<Filter, number> = { open: 0, merged: 0, closed: 0 };
    for (const p of pulls ?? []) {
      const s = pullStatus(p);
      for (const f of FILTERS) if (inFilter(s, f)) c[f] += 1;
    }
    return c;
  }, [pulls]);

  const names = nicknameTable();
  const shown = useMemo(() => {
    const q = searchKey(query).trim().replace(/^#/, "");
    return (pulls ?? []).filter((p) => {
      if (!inFilter(pullStatus(p), filter)) return false;
      if (!q) return true;
      return [String(p.number), p.title, p.head, p.base, p.user?.login ?? "", nicknameOf(p.user?.login ?? "")].some((s) => searchKey(s).includes(q));
    });
  }, [pulls, filter, query, names]);

  // 選んだプルリクが別の区分なら、その区分を見せる（作業タブから開いたとき）
  useEffect(() => {
    if (selected === null || !pulls) return;
    const p = pulls.find((x) => x.number === selected);
    if (p && !inFilter(pullStatus(p), filter)) setFilter(FILTERS.find((f) => inFilter(pullStatus(p), f)) ?? "open");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected, pulls]);

  function changeFilter(next: Filter) {
    if (next === filter) return;
    const dir = FILTERS.indexOf(next) > FILTERS.indexOf(filter) ? "vt-right" : "vt-left";
    withTransition(() => setFilter(next), ["vt-filter", dir]);
  }

  // 一覧で下のプルリクを選ぶと詳細は下から、上なら上から入れ替わる
  function pick(n: number | null) {
    const from = shown.findIndex((p) => p.number === selected);
    const to = shown.findIndex((p) => p.number === n);
    if (phone) return onSelect(n);
    withTransition(() => onSelect(n), ["vt-pick", ...(from >= 0 && to >= 0 && to < from ? ["vt-up"] : [])]);
  }

  const emptyText = query ? tr("見つかりません。") : filter === "open" ? tr("開いているプルリクはありません。") : tr("{FILTER_LABELS}プルリクはありません。", { FILTER_LABELS: FILTER_LABELS[filter] });
  const row = (p: PullSummary) => {
    const s = pullStatus(p);
    const v = verdicts[String(p.number)];
    const ck = s === "open" || s === "draft" ? checks[p.head_sha] : undefined;
    const links = closingIssues(p.body);
    return (
      <button
        key={p.number}
        type="button"
        role="listitem"
        className={`pr-item${selected === p.number ? " on" : ""}`}
        onClick={() => pick(p.number)}
      >
        <div className="pr-item-title">
          <span className="muted">#{p.number}</span> {p.title}
        </div>
        <div className="pr-item-meta">
          {/* PC は、タブと同じ状態（開いているタブの「開いている」など）を出さない。下書きは出す（#317） */}
          {(isMobile || s !== filter) && <span className={`pr-state s-${s}`}>{STATUS_LABELS[s]}</span>}
          <span className="pr-branch" title={`${p.head} → ${p.base}`}>
            {p.head} → {p.base}
          </span>
          {links.map((n) => (
            <span key={n} className="pr-item-link" title={issueTitle(n) ?? undefined}>
              🔗 #{n}
            </span>
          ))}
        </div>
        <div className="pr-item-meta">
          {v && v.approved.length > 0 && <span className="ok">{trx("✔ 承認 {length}", { length: v.approved.length })}</span>}
          {v && v.changes_requested.length > 0 && <span className="ng">{trx("✖ 修正の依頼 {length}", { length: v.changes_requested.length })}</span>}
          {ck && ck.failure > 0 && <span className="ng">{trx("✖ チェック {failure}", { failure: ck.failure })}</span>}
          {ck && ck.failure === 0 && ck.pending > 0 && <span className="t-wait">{tr("● チェック中")}</span>}
          {ck && ck.failure === 0 && ck.pending === 0 && ck.success > 0 && <span className="ok">{tr("✔ チェック")}</span>}
          {s === "open" && v && v.approved.length === 0 && v.changes_requested.length === 0 && (
            <span className="muted">{p.requested_reviewers.length > 0 ? tr("レビュー待ち（{join}）", { join: p.requested_reviewers.map((r) => nick(r.login)).join(listSep()) }) : tr("レビューまだ")}</span>
          )}
          <span className="grow" />
          <span className="muted">
            {nick(p.user?.login ?? "")}{trx("・{ago}", { ago: ago(s === "merged" ? p.merged_at : p.updated_at) })}
          </span>
        </div>
      </button>
    );
  };
  const detailPane = selected !== null && (
    <PullDetail
      key={selected}
      owner={owner}
      repo={repo}
      number={selected}
      currentUser={currentUser}
      collaborators={collaborators}
      info={info}
      issueTitle={issueTitle}
      onOpenIssue={onOpenIssue}
      onBack={() => pick(null)}
      onChanged={load}
      onMerged={onMerged}
      onFixLocally={onFixLocally}
      onOpenRun={onOpenRun}
      start={start}
      onStarted={onStarted}
    />
  );
  const dialog = create && (
    <CreatePullDialog
      owner={owner}
      repo={repo}
      currentUser={currentUser}
      info={info}
      collaborators={collaborators}
      issues={issues}
      existing={pulls}
      initialHead={create.head}
      initialIssue={create.issue}
      onOpenExisting={(n) => {
        setCreate(null);
        onSelect(n);
      }}
      onCreated={(p, warning, issue) => {
        setCreate(null);
        if (issue !== null) onPullCreatedForIssue?.(issue);
        setNotice(warning ? tr("#{number} を作りました。{warning}", { number: p.number, warning }) : null);
        setFilter("open");
        load();
        onSelect(p.number);
      }}
      onClose={() => setCreate(null)}
    />
  );

  if (phone) {
    if (selected !== null) return <>{detailPane}{dialog}</>;
    const mine = (pulls ?? []).filter((p) => p.state === "open" && p.requested_reviewers.some((r) => r.login === currentUser)).length;
    const blocked = error !== null && isPermissionError(error);
    return (
      <div className="content phone-page pr-ui">
        <div className="ph-panel ph-top">
          <span>{trx("<0>{n}</0> 開いている", { n: pulls ? counts.open : "…" }, [<b />])}</span>
          {mine > 0 && <span>{trx("<0>{n}</0> あなたのレビュー待ち", { n: mine }, [<b className="soon" />])}</span>}
        </div>
        {notice && <p className="m-note" role="status">{notice}</p>}
        {blocked ? (
          <div className="ph-panel"><div className="ph-empty"><PermissionPrompt owner={owner} currentUser={currentUser} need={PULL_PERMISSIONS} message={error} onRetry={load} /></div></div>
        ) : error || !pulls || shown.length === 0 ? (
          <div className="ph-panel"><p className="ph-empty" role={error ? "alert" : undefined}>{error ?? (!pulls ? tr("読み込んでいます…") : emptyText)}</p></div>
        ) : (
          <div className="pulls-items" role="list">{shown.map(row)}</div>
        )}
        <PhoneBar>
          <PhoneRow>
            <PhoneSeg label={tr("プルリクの状態")} value={filter} onChange={changeFilter} items={FILTERS.map((f) => ({ key: f, label: <>{FILTER_LABELS[f]}<small>{pulls ? counts[f] : ""}</small></> }))} />
          </PhoneRow>
          <PhoneRow memo>
            <PhoneBtn size="icon" on={query !== ""} aria-label={tr("検索")} onClick={() => setSheet("search")}>🔍</PhoneBtn>
            <PhoneBtn size="wide" onClick={() => setCreate({ head: localBranch, issue: null })}><span className="phone-btn-text">{tr("＋ プルリクを作る")}</span></PhoneBtn>
            <PhoneBtn size="icon" aria-label={tr("ほかの操作")} onClick={() => setSheet("more")}>⋯</PhoneBtn>
          </PhoneRow>
        </PhoneBar>
        <MobileSheet open={sheet === "search"} title={tr("検索")} onClose={() => setSheet(null)}>
          <div className="m-form">
            <input className="m-field" autoFocus value={query} placeholder={tr("題名・#番号・ブランチ・作った人で探す")} aria-label={tr("プルリクを探す")} enterKeyHint="search"
              onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => isEnter(e) && setSheet(null)} />
            <div className="m-form-row">
              <button type="button" className="m-sub" onClick={() => { setQuery(""); setSheet(null); }}>{tr("検索をやめる")}</button>
              <button type="button" className="m-go" onClick={() => setSheet(null)}>{trx("{length} 件を見る", { length: shown.length })}</button>
            </div>
          </div>
        </MobileSheet>
        <MobileSheet open={sheet === "more"} title={tr("プルリク")} onClose={() => setSheet(null)}>
          <SheetOption icon="🔄" disabled={loading} onClick={() => { setSheet(null); void load(); }}>{tr("読み直す")}</SheetOption>
          <SheetOption icon="🌐" onClick={() => { setSheet(null); openUrl(`https://github.com/${owner}/${repo}/pulls`).catch(() => {}); }}>{tr("GitHub で開く")}</SheetOption>
        </MobileSheet>
        {dialog}
      </div>
    );
  }

  return (
    <div className={`pulls pr-ui${selected !== null ? " has-selection" : ""}`}>
      <div className="pulls-list">
        <div className="pulls-top">
          <span className="grow" />
          <button type="button" className="btn-primary" onClick={() => setCreate({ head: localBranch, issue: null })}>
            {tr("＋ プルリクを作る")}
          </button>
        </div>
        <div className="pulls-filters" role="tablist">
          {FILTERS.map((f) => (
            <button key={f} type="button" role="tab" aria-selected={filter === f} className={`pulls-filter${filter === f ? " on" : ""}`} onClick={() => changeFilter(f)}>
              {FILTER_LABELS[f]} <b>{pulls ? counts[f] : "…"}</b>
              {filter === f && <span className="tab-active-bar pulls-filter-bar" />}
            </button>
          ))}
        </div>
        <div className="pulls-search">
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder={isMobile ? tr("題名・#番号・ブランチ・作った人で探す") : tr("検索")} title={isMobile ? undefined : tr("題名・#番号・ブランチ・作った人で探す")} aria-label={tr("プルリクを探す")} />
          <button type="button" className="btn-sm" onClick={load} disabled={loading} title={tr("読み直す")}>
            {loading ? "…" : "↻"}
          </button>
        </div>
        {notice && (
          <p className="pulls-notice">
            {notice}
            <button type="button" className="git-notice-close" aria-label={tr("閉じる")} onClick={() => setNotice(null)}>
              ×
            </button>
          </p>
        )}
        <div className="pulls-items tab-body" role="list">
          {error ? (
            isPermissionError(error) ? (
              <div className="pulls-empty">
                <PermissionPrompt owner={owner} currentUser={currentUser} need={PULL_PERMISSIONS} message={error} onRetry={load} />
              </div>
            ) : (
              <div className="pulls-empty">
                <p className="git-dialog-error">{error}</p>
                <button type="button" className="btn-sm" onClick={load}>
                  {tr("もう一度読み込む")}
                </button>
              </div>
            )
          ) : !pulls ? (
            <p className="pulls-empty muted">{tr("読み込んでいます…")}</p>
          ) : shown.length === 0 ? (
            <div className="pulls-empty">
              <p className={query || filter !== "open" ? "muted" : undefined}>{emptyText}</p>
            </div>
          ) : (
            shown.map(row)
          )}
        </div>
      </div>

      {/* PC で何も選んでいないときは、流れの説明を出さず、右の欄の title にする（#317） */}
      <div className="pulls-detail" title={!isMobile && selected === null ? PULL_STEPS().map((s, i) => `${i + 1}. ${s}`).join("\n") : undefined}>
        {selected !== null ? (
          detailPane
        ) : !isMobile ? null : (
          <div className="pulls-intro">
            <ol className="pulls-steps">
              {PULL_STEPS().map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ol>
          </div>
        )}
      </div>

      {dialog}
    </div>
  );
}
