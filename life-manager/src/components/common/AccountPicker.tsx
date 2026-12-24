import { useCallback, useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { checkToken, expiryOf, listAccounts, type SavedAccount, type TokenReport } from "../../lib/auth";
import { isEnter, isEscape } from "../../lib/keys";
import { countOf } from "../../lib/count";
import { usePhone } from "../../hooks/usePhone";
import { usePortalHost } from "../../hooks/usePortalHost";
import { THIS_DEVICE, isMobile } from "../../lib/platform";
import { tr, trx } from "../../lib/i18n";

interface AccountPickerProps {
  /** 今のアカウント。ローカルのプロジェクトを開いているときは空（ログインの鍵を確かめて出す。鍵がなければ「今のアカウント」は出さない。7-21） */
  login: string;
  /** 今のアカウントで使うリポジトリの数（一覧にある数） */
  currentProjects: number;
  /** 起動したときに出した（「今のアカウント」を選ぶと、そのまま始まる） */
  startup?: boolean;
  onSwitch: (login: string, currentAvatar?: string | null) => Promise<void>;
  onAdd: (currentAvatar?: string | null) => Promise<void>;
  onForget: (login: string) => Promise<void>;
  onClose: () => void;
  /** 切り替えられない理由（送っていない変更があるなど） */
  switchBlocked?: string;
}

type Person =
  | { kind: "current"; login: string; avatar: string | null; projects: number; expiry: string | null }
  | { kind: "saved"; login: string; avatar: string | null; projects: number }
  | { kind: "add" };

/** 画像のない人の丸の色（名前で決まる。いつも同じ。色はテーマの --lane-0〜9） */
function faceColor(login: string): string {
  let h = 0;
  for (const ch of login) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return `var(--lane-${h % 10})`;
}

function useClock(): string {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 15000);
    return () => window.clearInterval(id);
  }, []);
  return `${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`;
}

/**
 * アカウントを選ぶ画面（PS5 のアカウントを選ぶ画面のように）。大きな丸を横に並べ、選んでいる人を大きく・輪で囲む。
 * ← → で選んで Enter（マウスでも）。いちばん右は「アカウントを追加」。選んでいる人の「この PC から外す…」。
 * この PC にアカウントが 2 つ以上あると、起動したときにも出す（学校の PC などを何人かで使うとき）。色はテーマのもの
 */
export function AccountPicker({ login, currentProjects, startup, onSwitch, onAdd, onForget, onClose, switchBlocked }: AccountPickerProps) {
  const [report, setReport] = useState<TokenReport | null>(null);
  const [accounts, setAccounts] = useState<SavedAccount[] | null>(null);
  const [index, setIndex] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [forgetting, setForgetting] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // ログインの鍵を確かめ終わった
  const [checked, setChecked] = useState(false);
  const clock = useClock();
  const phone = usePhone();
  const host = usePortalHost();
  const quest = document.documentElement.dataset.theme === "quest";

  const load = useCallback(async () => {
    setAccounts(await listAccounts().catch(() => []));
  }, []);
  useEffect(() => {
    checkToken({ repos: [] }).then(setReport).catch(() => {}).finally(() => setChecked(true));
    load();
  }, [load]);

  const currentLogin = report?.login ?? login;
  // 今のアカウントがあるか、まだ分からない（分かるまでは押せない。並びが変わって、ほかの人を選んでしまわないように）
  const waiting = !currentLogin && !checked;
  // 閉じられる: メニューから出したとき・起動したときでもアカウントがないとき（ローカルのプロジェクトをそのまま使う）
  const closable = !startup || (!currentLogin && checked);

  const people = useMemo<Person[]>(() => {
    const expiry = report ? expiryOf(report) : null;
    const date = expiry ? expiry.date.split("/").slice(1).join("/") : "";
    const current: Person = {
      kind: "current",
      login: currentLogin,
      avatar: report?.avatar_url ?? null,
      projects: currentProjects,
      expiry: expiry ? (expiry.days < 0 ? tr("期限 {date}（切れています）", { date }) : tr("期限 {date}", { date })) : null,
    };
    const saved: Person[] = (accounts ?? []).map((a) => ({ kind: "saved", login: a.login, avatar: a.avatar_url, projects: a.projects.length }));
    return [...(currentLogin ? [current] : []), ...saved, { kind: "add" }];
  }, [report, accounts, currentLogin, currentProjects]);

  const focused = people[Math.min(index, people.length - 1)];

  const activate = useCallback(
    async (p: Person) => {
      if (busy || waiting) return;
      setError(null);
      if (p.kind === "current") {
        onClose();
        return;
      }
      if (switchBlocked) {
        setError(switchBlocked);
        return;
      }
      setBusy(p.kind === "add" ? tr("ログインの画面を開いています…") : tr("{login} に切り替えています…", { login: p.login }));
      try {
        if (p.kind === "add") await onAdd(report?.avatar_url);
        else await onSwitch(p.login, report?.avatar_url);
        onClose();
      } catch (e) {
        setError(String(e));
      } finally {
        setBusy(null);
      }
    },
    [busy, waiting, onAdd, onClose, onSwitch, report, switchBlocked],
  );

  // ← → で選ぶ・Enter で決める・Esc で閉じる（起動したときは、今のアカウントで始める）
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      e.stopPropagation();
      if (forgetting) {
        if (isEscape(e)) setForgetting(null);
        return;
      }
      if (e.key === "ArrowRight") {
        e.preventDefault();
        setIndex((i) => Math.min(people.length - 1, i + 1));
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setIndex((i) => Math.max(0, i - 1));
      } else if (isEnter(e) && !(e.target instanceof HTMLButtonElement)) {
        // ボタン（「この PC から外す…」・× など）に移っているときは、そのボタンを押す（選んでいる人に切り替えない）
        e.preventDefault();
        activate(focused);
      } else if (isEscape(e) && !busy) {
        onClose();
      }
    }
    // 先に受けて、下の画面には渡さない（ボードの ← → や Ctrl+K などが動かないように）
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [people.length, focused, activate, busy, onClose, forgetting]);

  async function forget(target: string) {
    setBusy(tr("{target} を外しています…", { target }));
    try {
      await onForget(target);
      setForgetting(null);
      setIndex(0);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  if (!host) return null;
  return createPortal(
    <div className="picker" role="dialog" aria-label={tr("アカウントを選ぶ")}>
      <div className="picker-top">
        <span className="picker-logo" aria-hidden="true">L</span>
        <span>Life Manager</span>
        <span className="picker-grow" />
        <span className="picker-clock">{clock}</span>
        {closable && !phone && (
          <button type="button" className="picker-close" onClick={onClose} aria-label={tr("閉じる")} title={tr("閉じる（Esc）")}>×</button>
        )}
      </div>
      <h2 className="picker-title">{quest ? tr("だれが冒険しますか？") : tr("だれが使いますか？")}</h2>
      <div className="picker-people" role="listbox" aria-label={tr("アカウント")}>
        {people.map((p, i) => {
          const on = i === index;
          const key = p.kind === "add" ? "+add" : p.login;
          return (
            <button key={key} type="button" role="option" aria-selected={on}
              className={`picker-person${on ? " on" : ""}${p.kind === "add" ? " picker-person-add" : ""}`}
              onMouseEnter={() => setIndex(i)} onFocus={() => setIndex(i)} onClick={() => activate(p)} disabled={!!busy || waiting}>
              {p.kind === "add" ? (
                <span className="picker-face" aria-hidden="true">＋</span>
              ) : p.avatar ? (
                <img className="picker-face" src={p.avatar} alt="" />
              ) : (
                <span className="picker-face" style={{ background: faceColor(p.login) }} aria-hidden="true">{p.login.slice(0, 1).toUpperCase()}</span>
              )}
              <span className="picker-name">{p.kind === "add" ? tr("アカウントを追加") : p.login}</span>
              {on && p.kind !== "add" && (
                <span className="picker-sub">
                  {p.kind === "current" && <>{trx("今のアカウント{br}", { br: <br /> })}</>}
                  {p.projects > 0 ? tr("使うリポジトリ {n}", { n: countOf(p.projects, tr("件")) }) : tr("リポジトリなし")}
                  {p.kind === "current" && p.expiry && <><br />{p.expiry}</>}
                </span>
              )}
              {on && p.kind === "add" && <span className="picker-sub">{trx("GitHub でログイン{br}（アカウントを作ることも）", { br: <br /> })}</span>}
            </button>
          );
        })}
      </div>
      {(busy || error) && (
        <p className={`picker-status${error ? " err" : ""}`}>
          {busy && <i className="spinner" aria-hidden="true" />} {busy ?? error}
        </p>
      )}
      {!isMobile && (<div className="picker-hint" aria-hidden="true">
        <span>{trx("<0>← →</0>選ぶ", undefined, [<b />])}</span>
        <span><b>Enter</b>{focused.kind === "current" ? tr("はじめる") : focused.kind === "add" ? tr("追加する") : tr("切り替える")}</span>
        {closable && <span>{trx("<0>Esc</0>閉じる", undefined, [<b />])}</span>}
      </div>)}
      {focused.kind === "saved" && (
        forgetting === focused.login ? (
          <div className="picker-forget-confirm">
            {trx("{login} を、{THIS_DEVICE}から外します（ログアウト）。もう一度ログインすれば、続きから使えます。", { login: focused.login, THIS_DEVICE })}
            <button type="button" className="btn-danger" onClick={() => forget(focused.login)} disabled={!!busy}>{tr("外す")}</button>
            <button type="button" className="btn-sm" onClick={() => setForgetting(null)}>{tr("やめる")}</button>
          </div>
        ) : (
          <button type="button" className="picker-forget" onClick={() => setForgetting(focused.login)} disabled={!!busy}>
            {trx("{login} を{THIS_DEVICE}から外す…", { login: focused.login, THIS_DEVICE })}
          </button>
        )
      )}
      {/* スマホ: 閉じるボタンは画面の下に */}
      {closable && phone && (
        <div className="picker-low">
          <button type="button" className="m-sub" onClick={onClose}>{tr("閉じる")}</button>
        </div>
      )}
    </div>,
    host,
  );
}
