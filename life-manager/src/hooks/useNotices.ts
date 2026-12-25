// 通知（アプリの中の通知）: 「あなたがすること」に新しく出てきたものと、マイルストーンの達成を知らせ、りれきに残す。
// PC では、アプリの窓の外の「通知の窓」（選んだ角）に出す。出さない設定のときは、アプリの中の右上に出す
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import type { Todo } from "../lib/activity";
import { MILESTONE_CLEAR_EVENT, type MilestoneClearDetail } from "../lib/celebrate";
import { isMobile } from "../lib/platform";
import {
  isMuted,
  isQuiet,
  loadNotices,
  milestoneNotice,
  newNoticeId,
  noticeFromTodo,
  noticeKeyOf,
  noticeStoreKey,
  planNotices,
  readNoticeStore,
  saveNotice,
  setNoticeUser,
  sendToNoticeWindow,
  summaryNotice,
  type Notice,
  type NoticeCorner,
  type QuietTime,
} from "../lib/notices";
import { addLater, loadLater, saveLater, takeDue } from "../lib/noticeLater";
import { tr } from "../lib/i18n";

/** 知らせたものの鍵（この PC に。ログインとリポジトリごと） */
const NOTIFIED_KEEP = 500;
/** 読み込みが落ち着くのを待つ（プルリクの承認・チェックは、ヒストリーのあとから届く） */
const SETTLE_MS = 3000;
/** 「1 時間後に出す」の時刻が来たかを見る間隔 */
const LATER_CHECK_MS = 20_000;

function loadNotified(repo: string): string[] {
  return readNoticeStore("notified", repo).filter((k): k is string => typeof k === "string");
}

function saveNotified(repo: string, keys: string[]) {
  try {
    localStorage.setItem(noticeStoreKey("notified", repo), JSON.stringify(keys.slice(-NOTIFIED_KEEP)));
  } catch {
    // 覚えられなければ、次に開いたときにまとめて知らせる
  }
}

export function useNotices(o: {
  /** owner/repo */
  repo: string;
  /** ログインしている人（りれき・知らせ済みを、人ごとに覚える） */
  me: string;
  /** 「あなたがすること」（ぜんぶ。まだ読めていなければ null） */
  todos: Todo[] | null;
  /** ヒストリーの「あなたがすること」に出ている数（見たものを除く。サイドバーの数と同じ。起動のときのまとめに出す） */
  shown: number;
  /** プルリクと、自分のプルリクの承認・修正の依頼まで読めたか（読めたときだけ、消えたレビュー・修正の依頼・承認の覚えを外す） */
  pullsSettled: boolean;
  enabled: boolean;
  corner: NoticeCorner;
  /** 止めている種類（設定 → 通知） */
  muted: string[];
  /** 窓を出さない時間（設定 → 通知） */
  quiet: QuietTime;
  /** 知らせの「開く」（その Issue・プルリク・Actions・画面へ）。act なら、「返事を書く」などのボタンで開いた */
  onOpen: (n: Notice, act: boolean) => void;
  /** その人の画像の URL */
  avatarOf: (login: string) => string | undefined;
  /** 通知の窓の「ほか N 件」（りれきを開く） */
  onOpenHistory: () => void;
}) {
  const { repo, todos, enabled, me, pullsSettled } = o;
  const shown = useRef(o.shown);
  shown.current = o.shown;
  // 覚える鍵に使う人（読み書きの前に決めておく）
  setNoticeUser(me);
  const [history, setHistory] = useState<Notice[]>(() => loadNotices(repo));
  // 新しい知らせが来たときだけ、🔔 に小さな点（未読の数は出さない）
  const [dot, setDot] = useState(false);
  // アプリの中に出している知らせ（通知の窓を出さない設定のとき）
  const [toasts, setToasts] = useState<Notice[]>([]);
  const corner = useRef(o.corner);
  corner.current = o.corner;
  const rules = useRef({ muted: o.muted, quiet: o.quiet });
  rules.current = { muted: o.muted, quiet: o.quiet };
  const onOpen = useRef(o.onOpen);
  onOpen.current = o.onOpen;
  const onOpenHistory = useRef(o.onOpenHistory);
  onOpenHistory.current = o.onOpenHistory;
  const avatarOf = useRef(o.avatarOf);
  avatarOf.current = o.avatarOf;
  // この起動で、そのリポジトリのはじめの知らせをしたか（はじめは、たまっていたものを 1 つにまとめる）
  const started = useRef(new Set<string>());

  useEffect(() => {
    setHistory(loadNotices(repo));
    setToasts([]);
    setDot(false);
  }, [repo, me]);

  /** 窓かアプリの中に出す */
  const pop = useCallback(async (n: Notice) => {
    if (!isMobile && corner.current !== "off" && (await sendToNoticeWindow(n))) return;
    setToasts((list) => [n, ...list.filter((t) => t.key !== n.key)]);
  }, []);

  /** 知らせる（りれきに残し、窓かアプリの中に出す）。popup = false の時と、窓を出さない時間は、りれきと 🔔 の点だけ */
  const deliver = useCallback(async (n: Notice, popup = true) => {
    if (isMuted(n.kind, rules.current.muted)) return;
    setHistory(saveNotice(n.repo, n));
    setDot(true);
    if (popup && !isQuiet(rules.current.quiet)) await pop(n);
  }, [pop]);

  // 「あなたがすること」に新しく出てきたもの（落ち着くのを待ってから）
  useEffect(() => {
    if (!enabled || !todos || !repo || !me) return;
    const t = window.setTimeout(() => {
      const plan = planNotices(todos, loadNotified(repo), pullsSettled);
      const { store } = plan;
      // 止めている種類も、知らせた物として覚える（オンに戻した時に、たまった分がまとめて出ないように）
      const fresh = plan.fresh.filter((todo) => !isMuted(noticeFromTodo(todo, repo).kind, rules.current.muted));
      const first = !started.current.has(`${me}@${repo}`);
      started.current.add(`${me}@${repo}`);
      if (store) saveNotified(repo, store);
      if (fresh.length === 0) return;
      // 大事なもの（並びの上）が、いちばん上に来るよう、下から知らせる
      const helps = fresh.filter((todo) => todo.key.startsWith("help:"));
      const rest = fresh.filter((todo) => !todo.key.startsWith("help:"));
      if (first && rest.length > 1) {
        void deliver(summaryNotice(shown.current, fresh.length, repo));
      } else {
        for (const todo of [...rest].reverse()) void deliver(noticeFromTodo(todo, repo, avatarOf.current));
      }
      // 🆘 は、まとめずに 1 つずつ（いちばん上に）
      for (const todo of [...helps].reverse()) void deliver(noticeFromTodo(todo, repo, avatarOf.current));
    }, SETTLE_MS);
    return () => window.clearTimeout(t);
  }, [todos, enabled, repo, me, pullsSettled, deliver]);

  // 「1 時間後に出す」: 時刻が来たら、もう一度出す（りれきには残っているので、窓だけ）。窓を出さない時間のあいだは待つ
  const later = useCallback((n: Notice) => {
    setToasts((list) => list.filter((t) => t.id !== n.id));
    saveLater(me, addLater(loadLater(me), n, Date.now()));
  }, [me]);
  const now = useRef({ repo, todos, pullsSettled });
  now.current = { repo, todos, pullsSettled };
  useEffect(() => {
    if (!enabled || !me) return;
    const t = window.setInterval(() => {
      const list = loadLater(me);
      if (list.length === 0 || isQuiet(rules.current.quiet)) return;
      const { show, rest } = takeDue(list, Date.now(), (n) => {
        if (isMuted(n.kind, rules.current.muted)) return "gone";
        const c = now.current;
        // ほかのリポジトリの様子は分からないので、そのまま出す
        if (n.repo !== c.repo) return "show";
        if (c.todos?.some((todo) => noticeKeyOf(todo.key) === n.key)) return "show";
        return c.todos && c.pullsSettled ? "gone" : "wait";
      });
      if (rest.length === list.length) return;
      saveLater(me, rest);
      for (const n of show) void pop(n);
    }, LATER_CHECK_MS);
    return () => window.clearInterval(t);
  }, [enabled, me, pop]);

  // マイルストーンの達成（アプリの中では大きく祝うので、窓を隠している・ほかの窓を使っているときだけ出す）
  useEffect(() => {
    const on = (e: Event) => {
      const d = (e as CustomEvent<MilestoneClearDetail>).detail;
      if (!d || d.repoKey !== repo) return;
      void deliver(milestoneNotice(d, repo), document.hidden || !document.hasFocus());
    };
    window.addEventListener(MILESTONE_CLEAR_EVENT, on);
    return () => window.removeEventListener(MILESTONE_CLEAR_EVENT, on);
  }, [repo, deliver]);

  // 通知の窓の「開く」「1 時間後に出す」「ほか N 件」
  const laterNow = useRef(later);
  laterNow.current = later;
  useEffect(() => {
    if (isMobile) return;
    const offs = [
      listen<Notice & { act?: boolean }>("lm-notice-open", (e) => onOpen.current(e.payload, !!e.payload.act)),
      listen<Notice>("lm-notice-later", (e) => laterNow.current(e.payload)),
      listen("lm-notice-history", () => onOpenHistory.current()),
    ];
    return () => {
      offs.forEach((p) => p.then((off) => off()).catch(() => {}));
    };
  }, []);

  const closeToast = useCallback((id: string) => setToasts((list) => list.filter((n) => n.id !== id)), []);
  // りれきを開いたら、アプリの中に出している知らせは片付ける（りれきに残っている）
  const clearToasts = useCallback(() => setToasts([]), []);

  /** 設定 → 通知 の「ためしに出す」（りれきには残さない） */
  const test = useCallback(async () => {
    const n: Notice = {
      id: newNoticeId(),
      key: `test:${Date.now()}`,
      kind: "summary",
      icon: "🔔",
      tone: "",
      title: tr("通知はここに出ます"),
      body: tr("× か「開く」で消えます。出す角は 設定 → 通知 で変えられます"),
      at: new Date().toISOString(),
      repo,
    };
    if (!isMobile && corner.current !== "off" && (await sendToNoticeWindow(n))) return;
    setToasts((list) => [n, ...list]);
  }, [repo]);

  return { history, dot, clearDot: useCallback(() => setDot(false), []), toasts, closeToast, clearToasts, later, test };
}
