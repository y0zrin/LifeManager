// 通知（アプリの中の通知）: 知らせの形・りれき（この PC に、日ごとに 60 日まで）・通知の窓への送り方。
// 未読・既読は持たない（片付ける受信箱にしない）。新しい知らせが来たことだけ、🔔 に小さな点で出す
import { emitTo } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { plainParts, type Part, type Todo } from "./activity";
import { countOf } from "./count";
import { helpSummary } from "./help";
import { joinNames, tr, weekdayShort } from "./i18n";
import { nick, nickMentions } from "./nickname";

export type NoticeKind =
  | "help" | "helped" | "assigned" | "review" | "mention" | "comment" | "changes" | "approved" | "checks" | "due" | "run" | "milestone" | "summary";

export type NoticeTarget =
  | { kind: "issue" | "pull"; number: number }
  | { kind: "run"; runId: number }
  | { kind: "view"; view: string };

export interface Notice {
  id: string;
  /** もとの「あなたがすること」の鍵（同じものは二度知らせない） */
  key: string;
  kind: NoticeKind;
  icon: string;
  tone: "ng" | "warn" | "ok" | "";
  title: string;
  /** 1 行目の下に出す、短い文（助けてのメッセージ・コメントのはじめなど） */
  body?: string;
  /** 押して開いたときの詳しい中身（助けてに添えたようすなど） */
  detail?: string;
  /** 知らせた時（ISO） */
  at: string;
  /** どのリポジトリの知らせか（owner/repo） */
  repo: string;
  target?: NoticeTarget;
  /** 操作した人の GitHub のユーザー名と、その画像（#591。前のバージョンのりれきにはない） */
  who?: string;
  avatar?: string;
  /** どのタスク・プルリクか（「#12 敵の AI を作る」。題に入っている通知にはない） */
  ref?: string;
}

/** 通知から開いた時に、初めにすること（書く欄に移る・変更されたファイルを出す）。to は、返事の相手 */
export interface StartWith {
  number: number;
  what: "reply" | "review";
  to?: string;
}

/** 通知のボタンで移る先: 🆘 とコメントは書く欄、レビューは変更されたファイル。ほかは null（「開く」だけ） */
export function noticeAction(n: Notice): string | null {
  if (n.target?.kind !== "issue" && n.target?.kind !== "pull") return null;
  if (n.kind === "help") return tr("答える");
  if (n.kind === "comment" || n.kind === "mention") return tr("返事を書く");
  return n.kind === "review" ? tr("レビューする") : null;
}

/** 1 時間後にもう一度出せる通知か（まとめ・達成・ためしの通知は出さない） */
export const canComeLater = (n: Notice) => !!n.target && n.target.kind !== "view";

/** 人のいる通知の、短い題（どのタスクかは、次の行に出す） */
function headline(key: string, name: string): string | null {
  switch (key.split(":")[0]) {
    case "help": return tr("{name} が助けを求めています", { name });
    case "helped": return tr("{name} が 🆘 を解決にしました", { name });
    case "handover": return tr("{name} があなたに引き継ぎました", { name });
    case "assigned": return tr("{name} があなたを担当にしました", { name });
    case "mention": return tr("{name} があなたの名前を出しました", { name });
    case "comment": return tr("{name} がコメントしました", { name });
    case "review": return tr("{name} のプルリクのレビューを頼まれています", { name });
    case "changes": return tr("{name} が修正を頼んでいます", { name });
    case "approved": return tr("{name} が承認しました", { name });
    default: return null;
  }
}

/** 種類ごとの色（通知の窓・りれきの左の線） */
export const NOTICE_COLORS: Record<NoticeKind, string> = {
  help: "var(--accent-red)",
  helped: "var(--accent-green-hover)",
  assigned: "var(--accent-blue)",
  review: "var(--view-pulls)",
  mention: "var(--accent-blue)",
  comment: "var(--accent-blue)",
  changes: "var(--accent-yellow)",
  approved: "var(--accent-green-hover)",
  checks: "var(--accent-red)",
  due: "var(--accent-yellow)",
  run: "var(--accent-red)",
  milestone: "var(--celebrate-text)",
  summary: "var(--accent-blue)",
};

export const NOTICE_LABELS: Record<NoticeKind, string> = {
  help: tr("助けて"),
  helped: tr("解決"),
  assigned: tr("担当"),
  review: tr("レビュー"),
  mention: tr("名前を呼ばれた"),
  comment: tr("コメント"),
  changes: tr("修正の依頼"),
  approved: tr("承認"),
  checks: tr("チェックの失敗"),
  due: tr("期限"),
  run: tr("Actions の失敗"),
  milestone: tr("達成"),
  summary: tr("まとめ"),
};

/** りれきの絞り込み */
export const NOTICE_GROUPS: { key: string; label: string; kinds: NoticeKind[] | null }[] = [
  { key: "all", label: tr("すべて"), kinds: null },
  { key: "help", label: tr("🆘 助けて"), kinds: ["help", "helped"] },
  { key: "mine", label: tr("自分の番"), kinds: ["assigned", "due", "changes", "mention", "comment"] },
  { key: "review", label: tr("レビュー"), kinds: ["review", "approved"] },
  { key: "fail", label: tr("失敗"), kinds: ["checks", "run"] },
  { key: "done", label: tr("達成"), kinds: ["milestone"] },
];

/** ローカルのプロジェクトでは起きない知らせの組（助けて・レビュー・失敗は GitHub のプロジェクトだけ） */
const GITHUB_ONLY_GROUPS = ["help", "review", "fail"];

/** りれきの絞り込みの並び。ローカルのプロジェクトでは、起きない組を外す（7-7 #419） */
export function noticeGroups(local: boolean): typeof NOTICE_GROUPS {
  if (!local) return NOTICE_GROUPS;
  return NOTICE_GROUPS.filter((g) => !GITHUB_ONLY_GROUPS.includes(g.key));
}

/** 自分への通知の種類（設定 → 通知 で、種類ごとに止められる。#588） */
export const NOTICE_SWITCHES: { key: string; label: string; kinds: NoticeKind[] }[] = [
  { key: "help", label: tr("🆘 助けて"), kinds: ["help", "helped"] },
  { key: "assigned", label: tr("担当"), kinds: ["assigned"] },
  { key: "mention", label: tr("名前を呼ばれた"), kinds: ["mention"] },
  { key: "comment", label: tr("コメント"), kinds: ["comment"] },
  { key: "review", label: tr("レビュー"), kinds: ["review"] },
  { key: "verdict", label: tr("修正と承認"), kinds: ["changes", "approved"] },
  { key: "due", label: tr("期限"), kinds: ["due"] },
  { key: "fail", label: tr("チェックの失敗"), kinds: ["checks", "run"] },
  { key: "milestone", label: tr("達成"), kinds: ["milestone"] },
];

/** 止めている種類の通知か */
export function isMuted(kind: NoticeKind, muted: string[]): boolean {
  return NOTICE_SWITCHES.some((s) => muted.includes(s.key) && s.kinds.includes(kind));
}

/** 窓を出さない時間（「22:00」〜「08:00」のように、日をまたげる） */
export interface QuietTime {
  on: boolean;
  from: string;
  to: string;
}

/** 今が、窓を出さない時間か。始まりと終わりが同じなら一日中 */
export function isQuiet(q: QuietTime, now = new Date()): boolean {
  if (!q.on) return false;
  const time = `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  return q.from < q.to ? time >= q.from && time < q.to : time >= q.from || time < q.to;
}

/** 知らせの窓を出す角（出さない = アプリの中だけ） */
export type NoticeCorner = "top-right" | "bottom-right" | "top-left" | "bottom-left" | "off";
export const NOTICE_CORNERS: NoticeCorner[] = ["top-right", "bottom-right", "top-left", "bottom-left", "off"];

const KEEP_DAYS = 60;
const KEEP_ITEMS = 300;
/** だれの覚えか（ログイン。1 台の PC でアカウントを切り替えても、ほかの人のりれき・知らせ済みを混ぜない） */
let noticeUser = "";
export function setNoticeUser(login: string) {
  noticeUser = login.toLowerCase();
}

/** この PC に覚える鍵（ログインがわかれば「ログイン@owner/repo」） */
export function noticeStoreKey(kind: "notices" | "notified", repo: string): string {
  return noticeUser ? `${kind}:${noticeUser}@${repo}` : `${kind}:${repo}`;
}

/** 覚えている並びを読む（1.0 より前の「owner/repo」の鍵は、はじめて読むときに引き継ぐ） */
export function readNoticeStore(kind: "notices" | "notified", repo: string): unknown[] {
  try {
    let raw = localStorage.getItem(noticeStoreKey(kind, repo));
    if (raw === null && noticeUser) raw = localStorage.getItem(`${kind}:${repo}`);
    const list = JSON.parse(raw ?? "[]");
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}

export function newNoticeId(): string {
  return `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
}

/** 「あなたがすること」の文（Issue・プルリクは「#11 題名」） */
export function partsText(parts: Part[]): string {
  return plainParts(parts, "🔃 ");
}

function kindOfTodo(key: string): NoticeKind {
  const head = key.split(":")[0];
  if (head === "handover") return "assigned";
  const known: NoticeKind[] = ["help", "helped", "assigned", "review", "mention", "comment", "changes", "approved", "checks", "due", "run"];
  return (known as string[]).includes(head) ? (head as NoticeKind) : "mention";
}

/**
 * 知らせたかを覚える鍵。「あなたがすること」の鍵には、プルリクが動くたびに変わる時刻が入るもの（レビュー・修正の依頼・承認）があるので、
 * それはプルリクごとに 1 回だけ知らせる（「あなたがすること」から消えたら覚えを外すので、また頼まれたら、また知らせる）。
 * チェックの失敗（コミットごと）・Actions（実行ごと）・名前を呼ばれた・コメントが付いた（コメントごと）・期限（段階ごと）は、そのまま
 */
export function noticeKeyOf(todoKey: string): string {
  const [head, number] = todoKey.split(":");
  return head === "review" || head === "changes" || head === "approved" ? `${head}:${number}` : todoKey;
}

/** プルリクごとに 1 回の知らせの鍵か（レビュー・修正の依頼・承認） */
export function isPerPullNoticeKey(key: string): boolean {
  return /^(review|changes|approved):\d+$/.test(key);
}

/**
 * 何を知らせるかを決める: 今の「あなたがすること」と、知らせた鍵の覚え（stored）から、新しく知らせるもの（fresh）と、次に覚える鍵（変わらなければ null）。
 * レビュー・修正の依頼・承認は、「あなたがすること」から消えたら覚えを外す（また頼まれたら、また知らせる）。
 * 承認・修正の依頼は読むのが遅れて届くので、外すのは読めたとき（pullsSettled）だけ。読めていないのに外すと、届いたときにまた知らせてしまう
 */
export function planNotices(todos: Todo[], stored: string[], pullsSettled: boolean): { fresh: Todo[]; store: string[] | null } {
  const now = new Set(todos.map((todo) => noticeKeyOf(todo.key)));
  const kept = pullsSettled ? stored.filter((key) => !isPerPullNoticeKey(key) || now.has(key)) : stored;
  const known = new Set(kept);
  const seen = new Set<string>();
  const fresh = todos.filter((todo) => {
    const key = noticeKeyOf(todo.key);
    if (known.has(key) || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  const changed = fresh.length > 0 || kept.length !== stored.length;
  return { fresh, store: changed ? [...known, ...seen] : null };
}

/** 「あなたがすること」の 1 つを、知らせに。avatarOf は、その人の画像の URL */
export function noticeFromTodo(todo: Todo, repo: string, avatarOf?: (login: string) => string | undefined): Notice {
  const kind = kindOfTodo(todo.key);
  const raw = todo.detail ?? "";
  const detail = raw.replace(/<!--[\s\S]*?-->/g, "").trim();
  // 🆘 は困っていることと、ブランチ・失敗した git。ほかは、コメントのはじめの 1 行（頭の「@名前」は外す。「@alice 見て」→「見て」）
  const body = kind === "help"
    ? helpSummary(raw)
    : detail.split("\n").map((l) => l.replace(/^(\s*@[\w-]+[\s,、]*)+/, "").trim()).find(Boolean)?.slice(0, 120);
  const shown = body && nickMentions(body);
  const title = todo.who?.length ? headline(todo.key, joinNames(todo.who.map(nick))) : null;
  const ref = todo.parts.find((part) => typeof part !== "string" && (part.kind === "issue" || part.kind === "pull"));
  return {
    id: newNoticeId(),
    key: noticeKeyOf(todo.key),
    kind,
    icon: todo.icon,
    tone: todo.tone,
    title: title ?? partsText(todo.parts),
    body: shown || undefined,
    // 🆘 は、りれきで整えて出すので、印も含めてそのまま
    detail: kind === "help" ? raw : detail || undefined,
    at: new Date().toISOString(),
    repo,
    target: todo.target,
    ...(title && todo.who ? { who: todo.who[0], avatar: avatarOf?.(todo.who[0]) } : {}),
    ...(ref ? { ref: partsText([ref]) } : {}),
  };
}

/** りれきの 1 行（同じ日の、同じタスク・プルリクの通知。新しい順） */
export interface NoticeGroup {
  key: string;
  items: Notice[];
}

/** 同じタスク・プルリクの通知をまとめる（いちばん新しい通知の場所に置く） */
export function groupNotices(items: Notice[]): NoticeGroup[] {
  const groups = new Map<string, Notice[]>();
  for (const n of items) {
    const t = n.target;
    const key = t && (t.kind === "issue" || t.kind === "pull") ? `${t.kind}:${t.number}` : n.id;
    groups.set(key, [...(groups.get(key) ?? []), n]);
  }
  return [...groups].map(([key, list]) => ({ key, items: list }));
}

/** 通知を 1 行で（「けん: 索敵の範囲は 5m でどうですか？」。書いた文がなければ題） */
export function noticeLine(n: Notice): string {
  const first = n.body?.split("\n")[0];
  return n.who && first ? tr("{name}: {text}", { name: nick(n.who), text: first }) : n.title;
}

/**
 * 起動したときに、たまっていた「あなたがすること」を 1 つにまとめた知らせ（🆘 は、まとめずに 1 つずつ）。
 * total はヒストリーの「あなたがすること」に出ている数（サイドバーの数と同じ）、fresh はそのうち新しく出てきた数
 */
export function summaryNotice(total: number, fresh: number, repo: string): Notice {
  const all = Math.max(total, fresh);
  return {
    id: newNoticeId(),
    key: `summary:${Date.now()}`,
    kind: "summary",
    icon: "📰",
    tone: "",
    title: tr("あなたがすることが {n}あります", { n: countOf(all, tr("件")) }),
    body: fresh < all ? tr("新しく {n} ・ ヒストリーの「あなたがすること」で見られます", { n: countOf(fresh, tr("件")) }) : tr("ヒストリーの「あなたがすること」で見られます"),
    at: new Date().toISOString(),
    repo,
    target: { kind: "view", view: "activity" },
  };
}

/** マイルストーンを達成した知らせ */
export function milestoneNotice(o: { number: number; title: string; doneCount: number; amount: string | null; leftDays: number | null }, repo: string): Notice {
  const when = o.leftDays === null ? "" : o.leftDays > 0 ? tr(" ・ 期限の {leftDays} 日前", { leftDays: o.leftDays }) : o.leftDays === 0 ? tr(" ・ 期限の日") : tr(" ・ 期限の {v} 日後", { v: -o.leftDays });
  return {
    id: newNoticeId(),
    key: `milestone:${o.number}`,
    kind: "milestone",
    icon: "🏆",
    tone: "ok",
    title: tr("{title} を達成しました", { title: o.title }),
    body: tr("{doneCount} 件のタスク{v}{when}", { doneCount: o.doneCount, v: o.amount ? `（${o.amount}）` : "", when }),
    at: new Date().toISOString(),
    repo,
    target: { kind: "view", view: "milestones" },
  };
}

export function loadNotices(repo: string): Notice[] {
  return readNoticeStore("notices", repo) as Notice[];
}

/** りれきに足す（新しい順。60 日・300 件まで） */
export function saveNotice(repo: string, notice: Notice): Notice[] {
  const cut = Date.now() - KEEP_DAYS * 86400000;
  const next = [notice, ...loadNotices(repo)].filter((n) => Date.parse(n.at) >= cut).slice(0, KEEP_ITEMS);
  try {
    localStorage.setItem(noticeStoreKey("notices", repo), JSON.stringify(next));
  } catch {
    // 覚えられなくても、今の知らせは出る
  }
  return next;
}

/** 通知の窓に送る（デスクトップ）。窓がなければ false（起動のときに作れなかったときは、アプリの中に出す） */
export async function sendToNoticeWindow(notice: Notice): Promise<boolean> {
  try {
    const win = await WebviewWindow.getByLabel("notice").catch(() => undefined);
    if (win === null) return false;
    await emitTo("notice", "lm-notice", notice);
    return true;
  } catch {
    return false;
  }
}

/** 「9/30（火）」と「今日・昨日・おととい」 */
export function dayHead(iso: string, now = new Date()): { date: string; dow: string; rel: string } {
  const d = new Date(iso);
  const days = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() - new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()) / 86400000);
  return {
    date: `${d.getMonth() + 1}/${d.getDate()}`,
    dow: weekdayShort(d),
    rel: days === 0 ? tr("今日") : days === 1 ? tr("昨日") : days === 2 ? tr("おととい") : "",
  };
}

export function hhmm(iso: string): string {
  const d = new Date(iso);
  return `${d.getHours()}:${String(d.getMinutes()).padStart(2, "0")}`;
}
