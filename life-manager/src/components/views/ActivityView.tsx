import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { KIND_LABELS, dayLabel, describe, helpRoles, isRef, kindOf, milestoneEvents, personText, timeOf, type ActivityKind, type Described, type Part, type RefPart } from "../../lib/activity";
import { ago } from "../../lib/pulls";
import { commentPreview } from "../../lib/help";
import type { ActivityState } from "../../hooks/useActivity";
import { CommitDetail } from "../git/CommitDetail";
import { TeamWork } from "./TeamWork";
import type { GitHubIssue, GitHubMilestone, GitHubUser } from "../../lib/types";
import { tr, trx } from "../../lib/i18n";
import { isMobile } from "../../lib/platform";
import { usePopReveal } from "../../hooks/usePopReveal";
import { shortWhen } from "../../lib/history";
import { usePhone } from "../../hooks/usePhone";
import { Avatar } from "../common/Avatar";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { TodayCard, type TodayProps } from "../common/TodayCard";
import { PhoneBar, PhoneBtn, PhoneRow, PhoneSeg } from "../phone/PhoneBar";
import { PhoneMine } from "../phone/PhoneMine";
import { PartsText } from "../phone/PhoneTodos";
import { nick } from "../../lib/nickname";

interface ActivityViewProps {
  owner: string;
  repo: string;
  activity: ActivityState;
  onOpenIssue: (n: number) => void;
  onOpenPull: (n: number) => void;
  onOpenRun: (runId: number) => void;
  /** チームの人（「チームの仕事」に顔を出す） */
  team: GitHubUser[];
  /** 画面の動きが「ふつう」か */
  motion: boolean;
  /** マイルストーンの達成をヒストリーに出すため（#229）。開いたタスクで、まだ残っているかを見る */
  milestones: GitHubMilestone[];
  issues: GitHubIssue[];
  closedIssues: GitHubIssue[];
  /** 今日のあなた（チームの仕事の下。#238） */
  today: TodayProps;
}

type Commit = { hash: string; subject: string; author: string; date: string };

/** スマホで、前に見ていた方（「あなた」か「チーム」）。ほかの画面から戻った時に、同じ方を出す */
let lastTab: "me" | "team" = "me";

/** この起動のあいだに、滑り込みを見せたマイルストーンの達成（もう一度ヒストリーを開いても、くり返さない） */
const shownBanners = new Set<string>();

/** 滑り込み・光・光のすじが終わるまで（ミリ秒）。終わったら、動きのない帯にする */
const BANNER_PLAY_MS = 2600;

/**
 * マイルストーンの達成の帯（#230）: オーバーウォッチの UI のような斜めの帯。画面に入ったら、外から滑り込んで強く光る。
 * 見るのは動かない外側（slot）で、動くのは中（外にいるあいだは見つからないため）。
 * 動き終わったら rest（アニメーションを持たない）にする。スマホの WebView では、終わったアニメーションを持ったままの帯で、
 * スクロールして戻したときに文字が描かれないことがあった
 */
function MilestoneBanner({ id, children }: { id: string; children: ReactNode }) {
  const slot = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<"wait" | "play" | "rest">(() => (shownBanners.has(id) ? "rest" : "wait"));
  useEffect(() => {
    if (state !== "play") return;
    const timer = window.setTimeout(() => setState("rest"), BANNER_PLAY_MS);
    return () => window.clearTimeout(timer);
  }, [state]);
  useEffect(() => {
    const el = slot.current;
    if (!el || state !== "wait") return;
    const io = new IntersectionObserver(
      (entries) => {
        if (!entries.some((x) => x.isIntersecting)) return;
        shownBanners.add(id);
        setState("play");
        io.disconnect();
      },
      { threshold: 0.6 },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [id, state]);
  return (
    <div ref={slot} className="av-ms-slot">
      <div className={`av-ms ${state}`}>
        <span className="av-ms-bloom" aria-hidden="true" />
        <span className="av-ms-slab" aria-hidden="true" />
        <span className="av-ms-flash" aria-hidden="true" />
        {children}
      </div>
    </div>
  );
}

/** スマホの達成の帯: 帯ごと押すと、最後に終えたタスクを開く */
function PhoneBanner({ id, d, time, onOpen }: { id: string; d: Described; time: string; onOpen: (p: RefPart) => void }) {
  const last = d.sub?.find(isRef);
  return (
    <MilestoneBanner id={id}>
      <span className="av-ms-trophy" aria-hidden="true">{d.icon}</span>
      <button type="button" className="av-ms-body" disabled={!last} onClick={() => last && onOpen(last)}>
        {trx("<0>マイルストーン達成</0><1>{renderParts}</1>", { renderParts: <PartsText parts={d.parts} /> }, [<span className="av-ms-kicker" />, <b className="av-ms-title" />])}
        {d.sub && <span className="av-ms-sub"><PartsText parts={d.sub} /></span>}
      </button>
      <span className="av-when">{time}</span>
    </MilestoneBanner>
  );
}

/** ヒストリー: 上に「あなたがすること」（GitHub の通知の代わり）、下にチームの動き（日ごと） */
export function ActivityView({ owner, repo, activity, onOpenIssue, onOpenPull, onOpenRun, team, motion, milestones, issues, closedIssues, today }: ActivityViewProps) {
  const { feed, error, loading, reload, todos, dismiss } = activity;
  // チームの動きを初めて出したとき、見えている札を下から上へぽこぽこ出す（#293）
  const mainRef = useRef<HTMLDivElement>(null);
  // スマホは「あなた」と「チーム」に分ける（1.1.1）
  const phone = usePhone();
  const [tab, setTab] = useState(lastTab);
  const [filtering, setFiltering] = useState(false);
  /** まとめてプッシュしたコミットの一覧（パネル） */
  const [pushed, setPushed] = useState<Commit[]>([]);
  usePopReveal(mainRef, phone ? ".ph-ev" : ".av-ev", feed !== null && (!phone || tab === "team"));
  const [who, setWho] = useState("");
  const [kind, setKind] = useState<"" | ActivityKind>("");
  const [commit, setCommit] = useState<Commit | null>(null);

  const open = (p: RefPart) => (p.kind === "pull" ? onOpenPull(p.number) : onOpenIssue(p.number));
  const renderParts = (parts: Part[]) =>
    parts.map((p, i) =>
      typeof p === "string" ? (
        <span key={i}>{p}</span>
      ) : isRef(p) ? (
        <button key={i} type="button" className="pr-ref" title={p.title ?? undefined} onClick={() => open(p)}>
          #{p.number}
          {p.title ? ` ${p.title}` : ""}
        </button>
      ) : p.kind === "actor" ? (
        <b key={i}>{personText(p)}</b>
      ) : (
        <span key={i}>{personText(p)}</span>
      ),
    );

  // GitHub の出来事に、マイルストーンの達成（アプリが作る）を足して新しい順に。🆘 は流れの中での役（求めた・答えた・解決した）で書く
  const events = useMemo(() => {
    const list = feed?.events ?? [];
    const roles = helpRoles(list);
    const since = list.length > 0 ? Math.min(...list.map((e) => Date.parse(e.at))) : Date.now() - 90 * 86400000;
    return [...list, ...milestoneEvents(milestones, issues, closedIssues, since)]
      .sort((a, b) => b.at.localeCompare(a.at))
      .map((e) => ({ e, d: describe(e, roles.get(e.id)) }))
      .filter((x) => x.d !== null);
  }, [feed, milestones, issues, closedIssues]);
  const actors = useMemo(() => [...new Set(events.map((x) => x.e.actor).filter(Boolean))].sort(), [events]);
  const matchWho = (x: (typeof events)[number]) => !who || x.e.actor === who;
  const matchKind = (x: (typeof events)[number]) => !kind || kindOf(x.e) === kind;
  const shown = events.filter((x) => matchWho(x) && matchKind(x));
  // 絞り込みの選択肢ごとの件数（もう一方の絞り込みは当てたまま。選ぶと何件になるか）
  const whoCount = (a: string) => events.filter((x) => (!a || x.e.actor === a) && matchKind(x)).length;
  const kindCount = (k: "" | ActivityKind) => events.filter((x) => (!k || kindOf(x.e) === k) && matchWho(x)).length;
  const days: { label: string; items: typeof shown }[] = [];
  for (const x of shown) {
    const label = dayLabel(x.e.at);
    const last = days[days.length - 1];
    if (last && last.label === label) last.items.push(x);
    else days.push({ label, items: [x] });
  }

  const commitDetail = commit &&
    createPortal(
      <CommitDetail
        source={{ owner, repo }}
        commit={{ hash: commit.hash, parents: [], author: commit.author, date: commit.date, subject: commit.subject }}
        onClose={() => setCommit(null)}
      />,
      document.querySelector("main.app") ?? document.body,
    );
  const kinds = Object.keys(KIND_LABELS) as ActivityKind[];

  if (phone) {
    const changeTab = (next: "me" | "team") => {
      lastTab = next;
      setTab(next);
      window.scrollTo(0, 0);
    };
    const reloadBtn = <PhoneBtn size="icon" disabled={loading} aria-label={tr("読み直す")} onClick={reload}>↻</PhoneBtn>;
    const tabs = (
      <PhoneRow memo>
        <PhoneSeg
          label={tr("ヒストリー")}
          value={tab}
          onChange={changeTab}
          items={[
            { key: "me", label: <>{tr("あなた")}{todos.length > 0 && <span className="phone-n red">{todos.length}</span>}</> },
            { key: "team", label: tr("チーム") },
          ]}
        />
      </PhoneRow>
    );
    const urlOf = (login: string) => team.find((u) => u.login === login)?.avatar_url;
    const chip = (on: boolean, text: string, n: number, onClick: () => void) => (
      <button key={text} type="button" className={`m-chip${on ? " on" : ""}`} aria-pressed={on} onClick={onClick}>{text} {n}</button>
    );
    return (
      <div className="activity content phone-page">
        {feed && feed.cached_at != null && (
          <p className="av-cached">{feed.cached_at ? tr("ヒストリーは {when} に読んだものです", { when: shortWhen(feed.cached_at) }) : tr("ヒストリーは前に読んだものです")}</p>
        )}
        {tab === "me" ? (
          <PhoneMine
            today={today}
            todos={todos}
            ready={!!feed}
            onOpen={(t) => (t.kind === "run" ? onOpenRun(t.runId) : t.kind === "pull" ? onOpenPull(t.number) : onOpenIssue(t.number))}
            onDismiss={dismiss}
            reload={reloadBtn}
            tabs={tabs}
          />
        ) : (
          <>
            <TeamWork key={`${owner}/${repo}`} owner={owner} repo={repo} team={team} motion={motion} compact parts />
            <div ref={mainRef}>
              {error ? (
                <p className="git-dialog-error">{error}</p>
              ) : !feed ? (
                <div className="ph-panel"><p className="ph-empty">{tr("読み込んでいます…")}</p></div>
              ) : days.length === 0 ? (
                <div className="ph-panel"><p className="ph-empty">{events.length > 0 ? tr("当てはまる動きはありません") : tr("まだ何も起きていません。")}</p></div>
              ) : (
                days.map((day) => (
                  <section key={day.label} className="ph-day">
                    <h3>{trx("{label}<0>{length} 件</0>", { label: day.label, length: day.items.length }, [<small />])}</h3>
                    {/* 達成の帯は枠の外に出すので、その前と後ろで枠を分ける */}
                    {day.items.reduce<(typeof shown)[]>((groups, x) => {
                      const last = groups[groups.length - 1];
                      if (last && x.d!.tone !== "milestone" && last[0].d!.tone !== "milestone") last.push(x);
                      else groups.push([x]);
                      return groups;
                    }, []).map((group) =>
                      group[0].d!.tone === "milestone" ? (
                        <PhoneBanner key={group[0].e.id} id={group[0].e.id} d={group[0].d!} time={timeOf(group[0].e.at)} onOpen={open} />
                      ) : (
                        <div key={group[0].e.id} className="ph-panel">
                          {group.map(({ e, d }) => {
                            const target = d!.parts.find(isRef);
                            const commits = (d!.commits ?? []).map((c) => ({ hash: c.sha, subject: c.message, author: e.actor, date: e.at }));
                            const sub = d!.detail ? `「${commentPreview(d!.detail).slice(0, 100)}」` : commits.map((c) => c.subject).join(tr("・"));
                            const act = target ? () => open(target) : commits.length === 1 ? () => setCommit(commits[0]) : commits.length > 1 ? () => setPushed(commits) : undefined;
                            const inside = (
                              <>
                                <span className="ph-clamp"><span aria-hidden="true">{d!.icon} </span><PartsText parts={d!.parts} /></span>
                                {sub && <span className="ph-sub">{sub}</span>}
                              </>
                            );
                            return (
                              <div key={e.id} className={`ph-li ph-ev${d!.tone ? ` t-${d!.tone}` : ""}`}>
                                <Avatar login={e.actor} url={urlOf(e.actor)} className="avatar-sm" />
                                {act ? <button type="button" className="ph-li-main" onClick={act}>{inside}</button> : <div className="ph-li-main">{inside}</div>}
                                <span className="ph-li-time">{timeOf(e.at)}</span>
                              </div>
                            );
                          })}
                        </div>
                      ),
                    )}
                  </section>
                ))
              )}
            </div>
            <PhoneBar>
              <PhoneRow>
                <PhoneBtn size="wide" on={!!who || !!kind} onClick={() => setFiltering(true)}>
                  <span className="phone-btn-text">{tr("だれ: {who}・種類: {kind}", { who: who ? nick(who) : tr("すべて"), kind: kind ? KIND_LABELS[kind] : tr("すべて") })}</span> <span aria-hidden="true">▴</span>
                </PhoneBtn>
                {reloadBtn}
              </PhoneRow>
              {tabs}
            </PhoneBar>
          </>
        )}
        <MobileSheet
          open={filtering}
          title={tr("絞り込み")}
          onClose={() => setFiltering(false)}
          footer={
            <>
              <button type="button" className="m-sub" disabled={!who && !kind} onClick={() => { setWho(""); setKind(""); }}>{tr("すべて外す")}</button>
              <button type="button" className="m-go" onClick={() => { setFiltering(false); window.scrollTo(0, 0); }}>{tr("{length} 件の動きを見る", { length: shown.length })}</button>
            </>
          }
        >
          <div className="m-form">
            <span>{tr("だれ")}</span>
            <div className="m-chips">{["", ...actors].map((a) => chip(who === a, a ? nick(a) : tr("すべて"), whoCount(a), () => setWho(a)))}</div>
            <span>{tr("種類")}</span>
            <div className="m-chips">{(["", ...kinds] as const).map((k) => chip(kind === k, k ? KIND_LABELS[k] : tr("すべて"), kindCount(k), () => setKind(k)))}</div>
          </div>
        </MobileSheet>
        <MobileSheet open={pushed.length > 0} title={tr("コミット")} onClose={() => setPushed([])}>
          {pushed.map((c) => <SheetOption key={c.hash} icon="⬆" note={c.hash.slice(0, 7)} onClick={() => { setPushed([]); setCommit(c); }}>{c.subject}</SheetOption>)}
        </MobileSheet>
        {commitDetail}
      </div>
    );
  }

  return (
    <div className="activity pr-ui">
      {/* つながらないときは前に読んだもの。いつ読んだかは今の状態なので、PC でも出す（#275） */}
      {feed && feed.cached_at != null && (
        <p className="av-cached">{feed.cached_at ? tr("ヒストリーは {when} に読んだものです", { when: shortWhen(feed.cached_at) }) : tr("ヒストリーは前に読んだものです")}</p>
      )}
      {/* 広いときは 2 列: 左にチームの仕事とあなたがすること、右にチームの動き（#227） */}
      <div className="av-cols">
        <div className="av-side">
          {/* チームの仕事（これまでの合計。減らない数） */}
          <TeamWork key={`${owner}/${repo}`} owner={owner} repo={repo} team={team} motion={motion} />

          <TodayCard {...today} />

          <div className="av-me">
            <div className="av-me-head">
              <b>{trx("あなたがすること {length}", { length: todos.length })}</b>
              <span className="grow" />
              <button type="button" className="btn-sm" onClick={reload} disabled={loading} title={tr("読み直す")}>
                {loading ? "…" : "↻"}
              </button>
            </div>
            {todos.length === 0 ? (
              <p className="muted">{feed ? tr("今はありません") : tr("読み込んでいます…")}</p>
            ) : (
              todos.map((t) => (
                <div key={t.key} className={`av-todo t-${t.tone || "none"}`}>
                  <span className="av-icon" aria-hidden="true">
                    {t.icon}
                  </span>
                  <button
                    type="button"
                    className="av-todo-main"
                    onClick={() => (t.target.kind === "run" ? onOpenRun(t.target.runId) : t.target.kind === "pull" ? onOpenPull(t.target.number) : onOpenIssue(t.target.number))}
                  >
                    <span className="av-todo-text">
                      {t.parts.map((p, i) =>
                        typeof p === "string" ? (
                          <span key={i}>{p}</span>
                        ) : isRef(p) ? (
                          <b key={i} className="av-ref">
                            #{p.number}
                            {p.title ? ` ${p.title}` : ""}
                          </b>
                        ) : p.kind === "actor" ? (
                          <b key={i}>{personText(p)}</b>
                        ) : (
                          <span key={i}>{personText(p)}</span>
                        ),
                      )}
                    </span>
                    {t.detail && <span className="av-detail">「{commentPreview(t.detail).slice(0, 80)}」</span>}
                  </button>
                  <span className="muted av-when">{t.at ? ago(t.at) : ""}</span>
                  <button type="button" className="pr-reviewer-x" title={tr("見た（中身が変わるとまた出ます）")} aria-label={tr("見た")} onClick={() => dismiss(t.key)}>
                    ×
                  </button>
                </div>
              ))
            )}
          </div>
        </div>

        <div className="av-main" ref={mainRef}>
          <div className="av-filters">
            <select className="select-sm" value={who} onChange={(e) => setWho(e.target.value)} aria-label={tr("だれ")}>
              <option value="">{trx("だれ: すべて（{whoCount}）", { whoCount: whoCount("") })}</option>
              {actors.map((a) => (
                <option key={a} value={a}>
                  {nick(a)}（{whoCount(a)}）
                </option>
              ))}
            </select>
            <select className="select-sm" value={kind} onChange={(e) => setKind(e.target.value as "" | ActivityKind)} aria-label={tr("種類")}>
              <option value="">{trx("種類: すべて（{kindCount}）", { kindCount: kindCount("") })}</option>
              {(Object.keys(KIND_LABELS) as ActivityKind[]).map((k) => (
                <option key={k} value={k}>
                  {KIND_LABELS[k]}（{kindCount(k)}）
                </option>
              ))}
            </select>
            {/* PC は、かっこの中（GitHub が残している範囲）をツールチップへ（#313） */}
            <span className="muted" title={isMobile ? undefined : tr("（GitHub が残している最近の 90 日ほど）").replace(/^[（(]\s*(.*?)\s*[）)]$/, "$1")}>
              {tr("チームの動き")}{" "} {feed && <b className="av-count">{trx("{length} 件", { length: shown.length })}</b>}{isMobile && tr("（GitHub が残している最近の 90 日ほど）")}
            </span>
          </div>

          {error ? (
            <p className="git-dialog-error">{error}</p>
          ) : !feed ? (
            <p className="muted">{tr("読み込んでいます…")}</p>
          ) : days.length === 0 ? (
            <p className="muted">{tr("まだ何も起きていません。")}</p>
          ) : (
            days.map((day) => (
              <div key={day.label} className="av-day">
                <div className="av-day-label">
                  {trx("{label}<0>{length} 件</0>", { label: day.label, length: day.items.length }, [<span className="av-day-count" />])}
                </div>
                {day.items.map(({ e, d }) =>
                  d!.tone === "milestone" ? (
                    // マイルストーンの達成は、大きく派手に（#229・#230）
                    <MilestoneBanner key={e.id} id={e.id}>
                      <span className="av-ms-trophy" aria-hidden="true">
                        {d!.icon}
                      </span>
                      <span className="av-ms-body">
                        {trx("<0>マイルストーン達成</0><1>{renderParts}</1>", { renderParts: renderParts(d!.parts) }, [<span className="av-ms-kicker" />, <b className="av-ms-title" />])}
                        {d!.sub && <span className="av-ms-sub">{renderParts(d!.sub)}</span>}
                      </span>
                      <span className="av-when">{timeOf(e.at)}</span>
                    </MilestoneBanner>
                  ) : (
                    <div key={e.id} className={`av-ev k-${kindOf(e)}${d!.tone ? ` t-${d!.tone}` : ""}`}>
                      <span className="av-icon" aria-hidden="true">
                        {d!.icon}
                      </span>
                      <span className="av-ev-body">
                        <span>
                          {renderParts(d!.parts)}
                        </span>
                        {d!.detail && <span className="av-detail">「{commentPreview(d!.detail).slice(0, 100)}」</span>}
                        {d!.commits && d!.commits.length > 0 && (
                          <span className="av-commits">
                            {d!.commits.map((c) => (
                              <button key={c.sha} type="button" className="av-commit" onClick={() => setCommit({ hash: c.sha, subject: c.message, author: e.actor, date: e.at })}>
                                <code>{c.sha.slice(0, 7)}</code> {c.message}
                              </button>
                            ))}
                          </span>
                        )}
                      </span>
                      <span className="muted av-when">{timeOf(e.at)}</span>
                    </div>
                  ),
                )}
              </div>
            ))
          )}
        </div>
      </div>

      {commitDetail}
    </div>
  );
}
