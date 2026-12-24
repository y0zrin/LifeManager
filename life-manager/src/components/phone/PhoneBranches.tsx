// スマホのブランチ: 上に見ているブランチ（見るだけ）、中にコミットを日ごとに、下に前後のブランチ・一覧・ほかの操作。
// スマホには作業フォルダがないので、git の操作は出さない
import { useEffect, useMemo, useRef, useState, type TouchEvent } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { commitChips, commitDays, type CommitDay } from "../../lib/branchDays";
import { ancestors, aheadBehind, appCommitBreakdown, firstParentChain, isMerge, shortWhen, timeOf, type BranchEntry } from "../../lib/history";
import type { GitCommit, GitHistory } from "../../lib/types";
import { decideSwipe } from "../../lib/swipe";
import { listSep, tr, trx } from "../../lib/i18n";
import { searchKey } from "../../lib/searchKey";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { roleOf } from "../views/BranchesView";
import { PhoneBar, PhoneBtn, PhoneRow } from "./PhoneBar";

const MAX_CHAIN = 300;
/** ブランチがこの数を超えたら、一覧に検索を出す */
const SEARCH_FROM = 8;

interface PhoneBranchesProps {
  history: GitHistory;
  entries: BranchEntry[];
  byHash: Map<string, GitCommit>;
  selected: string | null;
  onSelect: (name: string) => void;
  /** 全体図から来た時に見せるコミット */
  focusCommit: string | null;
  onFocusHandled: () => void;
  /** GitHub のリポジトリの URL（ローカルのプロジェクトは null） */
  repoUrl: string | null;
  loading: boolean;
  onReload: () => void;
  onOpenCommit: (commit: GitCommit) => void;
  onOpenOverview: () => void;
}

export function PhoneBranches({ history, entries, byHash, selected, onSelect, focusCommit, onFocusHandled, repoUrl, loading, onReload, onOpenCommit, onOpenOverview }: PhoneBranchesProps) {
  const [picking, setPicking] = useState(false);
  const [more, setMore] = useState(false);
  // 開いている「アプリの自動コミット」のまとめ（はじめのコミットで覚える）
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const listRef = useRef<HTMLDivElement>(null);
  const index = Math.max(0, entries.findIndex((e) => e.name === selected));
  const entry = entries[index] as BranchEntry | undefined;
  const base = entries.find((e) => e.isDefault) ?? null;

  const page = useMemo(() => {
    if (!entry) return null;
    const chain = firstParentChain(byHash, entry.tip, MAX_CHAIN);
    const chips = commitChips(history, entry, repoUrl !== null);
    // 既定のブランチから分かれた所。そこから下は、既定のブランチのコミット
    const other = base && !entry.isDefault ? base : null;
    const inBase = other && ancestors(byHash, other.tip);
    const at = inBase ? chain.findIndex((c) => inBase.has(c.hash)) : -1;
    const fork = at < 0 ? chain.length : at;
    return {
      count: chain.length,
      chips,
      own: commitDays(chain.slice(0, fork), chips),
      shared: commitDays(chain.slice(fork), chips),
      diff: other && aheadBehind(byHash, entry.tip, other.tip),
    };
  }, [history, entry, base, byHash, repoUrl]);

  // 全体図から来たら、そのコミットまで動かして目立たせる（まとめの中なら開く）
  useEffect(() => {
    if (!focusCommit || !page) return;
    const group = [...page.own, ...page.shared].flatMap((d) => d.items).find((it) => it.kind === "app" && it.commits.some((c) => c.hash === focusCommit));
    const key = group?.kind === "app" ? group.commits[0].hash : null;
    if (key && !opened.has(key)) {
      setOpened((s) => new Set(s).add(key));
      return;
    }
    const row = listRef.current?.querySelector<HTMLElement>(`[data-hash="${focusCommit}"]`);
    row?.scrollIntoView({ block: "center" });
    row?.classList.add("flash");
    onFocusHandled();
  }, [focusCommit, page, opened, onFocusHandled]);

  function pick(name: string) {
    setPicking(false);
    if (name === entry?.name) return;
    onSelect(name);
    window.scrollTo(0, 0);
  }
  const step = (by: number) => {
    const next = entries[index + by];
    if (next) pick(next.name);
  };

  // 左右に払っても、前後のブランチへ移る（PC と 1.1.0 の、横に動かす操作の代わり）
  const from = useRef<{ x: number; y: number } | null>(null);
  const swipe = {
    onTouchStart: (e: TouchEvent) => {
      from.current = e.touches.length === 1 ? { x: e.touches[0].clientX, y: e.touches[0].clientY } : null;
    },
    onTouchEnd: (e: TouchEvent) => {
      const f = from.current;
      from.current = null;
      if (!f) return;
      const dx = e.changedTouches[0].clientX - f.x;
      if (Math.abs(dx) > Math.abs(e.changedTouches[0].clientY - f.y) * 2) step(decideSwipe(dx, window.innerWidth));
    },
  };

  if (!entry || !page) {
    return (
      <div className="content phone-page">
        <div className="ph-panel"><p className="ph-empty">{tr("ブランチがまだありません")}</p></div>
        <PhoneBar><PhoneRow memo><ReloadButton loading={loading} onReload={onReload} /></PhoneRow></PhoneBar>
      </div>
    );
  }

  const tip = byHash.get(entry.tip);
  const role = roleOf(entry, false, true);
  const { diff } = page;

  const row = (c: GitCommit) => {
    const chips = page.chips.get(c.hash) ?? [];
    return (
      <div key={c.hash} className="ph-li ph-commit" data-hash={c.hash}>
        <span className={`c-dot${isMerge(c) ? " merge" : ""}`} aria-hidden="true" />
        <button type="button" className="ph-li-main" onClick={() => onOpenCommit(c)}>
          <span className="ph-clamp">{c.subject}</span>
          <span className="ph-sub">{timeOf(c.date)}　{c.author}</span>
          {chips.length > 0 && (
            <span className="ph-chips">
              {chips.map((ch) => <span key={`${ch.kind}:${ch.name}`} className={`chip ${ch.kind}`}>{ch.kind === "tag" ? "🏷️" : ch.kind === "remote" ? "☁" : "🌿"} {ch.name}</span>)}
            </span>
          )}
        </button>
      </div>
    );
  };
  const section = (day: CommitDay) => (
    <section key={day.key} className="ph-day">
      <h3>{day.label}</h3>
      <div className="ph-panel">
        {day.items.map((it) => {
          if (it.kind === "one") return row(it.commit);
          const key = it.commits[0].hash;
          const open = opened.has(key);
          return (
            <div key={`app:${key}`} className="ph-auto">
              <div className="ph-li ph-commit">
                <span className="c-dot auto" aria-hidden="true" />
                <button
                  type="button"
                  className="ph-li-main"
                  aria-expanded={open}
                  onClick={() => setOpened((s) => { const n = new Set(s); if (!n.delete(key)) n.add(key); return n; })}
                >
                  <span className="ph-clamp">{trx("🤖 アプリの自動コミット {length} 件", { length: it.commits.length })}</span>
                  <span className="ph-sub">{appCommitBreakdown(it.commits)}</span>
                </button>
                <span className="ph-li-time" aria-hidden="true">{open ? "▴" : "▾"}</span>
              </div>
              {open && it.commits.map(row)}
            </div>
          );
        })}
      </div>
    </section>
  );

  return (
    <div className="content phone-page">
      <div className={`ph-page-in${entry.isDefault ? " ph-shared-dots" : ""}`} ref={listRef} {...swipe}>
        <div className="ph-panel ph-top">
          <span className="ph-top-line ph-top-h">🌿 {entry.name}</span>
          {role && <span>{role}</span>}
          {tip && <span>{trx("最終更新 {shortWhen}", { shortWhen: shortWhen(tip.date) })}</span>}
          {!diff && <span>{page.count}{page.count >= MAX_CHAIN ? "+" : ""} {tr("コミット")}</span>}
          {diff && base && (diff.ahead > 0 || diff.behind > 0 ? (
            <span>
              {trx("{name} より", { name: base.name })}
              {diff.ahead > 0 && tr(" {ahead} 先行", { ahead: diff.ahead })}
              {diff.ahead > 0 && diff.behind > 0 && listSep()}
              {diff.behind > 0 && tr(" {behind} 遅れ", { behind: diff.behind })}
            </span>
          ) : (
            <span>{trx("{name} と同じ", { name: base.name })}</span>
          ))}
        </div>
        {page.own.map(section)}
        {page.shared.length > 0 && base && (
          <div className="ph-shared ph-shared-dots">
            <p className="ph-fork">{tr("ここから下は {name}", { name: base.name })}</p>
            {page.shared.map(section)}
          </div>
        )}
        {(page.count >= MAX_CHAIN || history.truncated) && <p className="ph-fork">{tr("これより前のコミットは読み込んでいません")}</p>}
      </div>
      <PhoneBar>
        <PhoneRow memo>
          <PhoneBtn size="icon" aria-label={tr("前のブランチ")} disabled={index === 0} onClick={() => step(-1)}>‹</PhoneBtn>
          <PhoneBtn size="wide" onClick={() => setPicking(true)}>
            <span className="phone-btn-text">{entry.name}</span> <span className="ph-at">{index + 1}/{entries.length} ▴</span>
          </PhoneBtn>
          <PhoneBtn size="icon" aria-label={tr("次のブランチ")} disabled={index === entries.length - 1} onClick={() => step(1)}>›</PhoneBtn>
          <PhoneBtn size="icon" aria-label={tr("ほかの操作")} onClick={() => setMore(true)}>⋯</PhoneBtn>
        </PhoneRow>
      </PhoneBar>
      <PhoneBranchSheet open={picking} onClose={() => setPicking(false)} entries={entries} selected={entry.name} byHash={byHash} onPick={pick} />
      <MobileSheet open={more} title={entry.name} onClose={() => setMore(false)}>
        <SheetOption icon="🗺️" onClick={() => { setMore(false); onOpenOverview(); }}>{tr("全体図で見る")}</SheetOption>
        <SheetOption icon="↻" disabled={loading} onClick={() => { setMore(false); onReload(); }}>{tr("読み直す")}</SheetOption>
        {repoUrl && entry.onGitHub && (
          <SheetOption icon="🌐" onClick={() => { setMore(false); openUrl(`${repoUrl}/tree/${encodeURI(entry.name)}`).catch(() => {}); }}>{tr("GitHub で開く")}</SheetOption>
        )}
      </MobileSheet>
    </div>
  );
}

function ReloadButton({ loading, onReload }: { loading: boolean; onReload: () => void }) {
  return <PhoneBtn size="wide" disabled={loading} onClick={onReload}>↻ {tr("読み直す")}</PhoneBtn>;
}

/** 履歴を読んでいる間と、読めなかった時（ブランチ・全体図） */
export function PhoneHistoryWait({ error, loading, onReload }: { error: string | null; loading: boolean; onReload: () => void }) {
  return (
    <div className="content phone-page">
      <div className="ph-panel">
        {error ? (
          <>
            <h3 className="ph-title">{tr("履歴を読めませんでした")}</h3>
            <p className="ph-empty">{error}</p>
          </>
        ) : (
          <p className="ph-empty">{tr("履歴を読み込んでいます…")}</p>
        )}
      </div>
      <PhoneBar><PhoneRow memo>{error && <ReloadButton loading={loading} onReload={onReload} />}</PhoneRow></PhoneBar>
    </div>
  );
}

interface PhoneBranchSheetProps {
  open: boolean;
  onClose: () => void;
  entries: BranchEntry[];
  selected: string | null;
  byHash: Map<string, GitCommit>;
  onPick: (name: string) => void;
}

/** ブランチを選ぶパネル（ブランチと全体図） */
export function PhoneBranchSheet({ open, onClose, entries, selected, byHash, onPick }: PhoneBranchSheetProps) {
  const [query, setQuery] = useState("");
  const listRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (open) listRef.current?.querySelector(".m-opt.on")?.scrollIntoView({ block: "nearest" });
    else setQuery("");
  }, [open]);
  const q = searchKey(query).trim();
  const list = entries.filter((e) => searchKey(e.name).includes(q));
  return (
    <MobileSheet
      open={open}
      title={tr("ブランチ")}
      onClose={onClose}
      footer={entries.length > SEARCH_FROM && (
        <input type="search" className="input-full" placeholder={tr("ブランチを探す")} aria-label={tr("ブランチを探す")} autoComplete="off" value={query} onChange={(e) => setQuery(e.target.value)} />
      )}
    >
      <div ref={listRef}>
        {list.map((e) => {
          const tip = byHash.get(e.tip);
          return (
            <SheetOption key={e.name} icon="🌿" on={e.name === selected} onClick={() => onPick(e.name)} note={[tip && shortWhen(tip.date), e.isDefault ? tr("既定のブランチ") : tip?.subject].filter(Boolean).join("　")}>
              {e.name}
            </SheetOption>
          );
        })}
        {list.length === 0 && <p className="m-note">{tr("一致するブランチはありません")}</p>}
      </div>
    </MobileSheet>
  );
}
