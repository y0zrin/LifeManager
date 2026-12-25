// 「1 時間後に出す」を押した通知（#591）。この PC に、人ごとに覚える（アプリを終えても、次に開いた時に出す）
import type { Notice } from "./notices";

export const LATER_MS = 60 * 60 * 1000;
const KEEP = 50;

export interface Later {
  /** 出す時刻（ミリ秒） */
  due: number;
  notice: Notice;
}

const same = (a: Notice, b: Notice) => a.key === b.key && a.repo === b.repo;

/** 後で出す物に加える（同じ通知は、後の時刻だけを残す） */
export function addLater(list: Later[], notice: Notice, now: number): Later[] {
  return [...list.filter((l) => !same(l.notice, notice)), { due: now + LATER_MS, notice }].slice(-KEEP);
}

/**
 * 今出す物と、残しておく物に分ける。
 * state は、そのリポジトリの今の様子: gone = もう用が済んだ（解決した 🆘・返事をしたコメントなど。出さずに捨てる）、
 * wait = まだ分からない（読み込み中）、show = 出してよい
 */
export function takeDue(list: Later[], now: number, state: (n: Notice) => "show" | "gone" | "wait"): { show: Notice[]; rest: Later[] } {
  const show: Notice[] = [];
  const rest: Later[] = [];
  for (const l of list) {
    const s = l.due <= now ? state(l.notice) : "wait";
    if (s === "wait") rest.push(l);
    else if (s === "show") show.push(l.notice);
  }
  return { show, rest };
}

const storeKey = (me: string) => `notice-later:${me.toLowerCase()}`;

export function loadLater(me: string): Later[] {
  try {
    const list = JSON.parse(localStorage.getItem(storeKey(me)) ?? "[]");
    return Array.isArray(list) ? list.filter((l) => typeof l?.due === "number" && l.notice?.id) : [];
  } catch {
    return [];
  }
}

export function saveLater(me: string, list: Later[]) {
  try {
    if (list.length) localStorage.setItem(storeKey(me), JSON.stringify(list));
    else localStorage.removeItem(storeKey(me));
  } catch {
    // 覚えられなければ、りれきから開いてもらう
  }
}
