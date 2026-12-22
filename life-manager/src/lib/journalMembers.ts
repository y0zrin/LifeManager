// メンバーの日誌（4-43 #340）: その人が、その日に終えたタスクと作ったメモ
import type { GitHubIssue } from "./types";

/** この PC の時刻での日付（YYYY-MM-DD）。読めない日時は "" */
function localDay(iso: string | null | undefined): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** 種別:メモのタスクか（ラベルの名前はデータなので日本語のまま） */
export function isMemo(issue: GitHubIssue): boolean {
  return issue.labels.some((l) => l.name === "種別:メモ");
}

/**
 * その人の、その日の動き。done は、担当に login がいて、その日（この PC の時刻）に閉じたタスク（メモは除く）。
 * memos は、その人がその日に作った 種別:メモ。どちらも番号の順。
 * login が null なら人で絞らない（ローカルのプロジェクトは使う人が 1 人で、担当を付けないことが多いので、その日のもの全部。4-45 #345）
 */
export function memberDay(open: GitHubIssue[], closed: GitHubIssue[], login: string | null, date: string): { done: GitHubIssue[]; memos: GitHubIssue[] } {
  const all = new Map<number, GitHubIssue>();
  for (const issue of [...open, ...closed]) all.set(issue.number, issue);
  const list = [...all.values()].sort((a, b) => a.number - b.number);
  const done = list.filter(
    (i) => i.state === "closed" && localDay(i.closed_at) === date && !isMemo(i) && (login === null || i.assignees.some((a) => a.login === login)),
  );
  const memos = list.filter((i) => isMemo(i) && localDay(i.created_at) === date && (login === null || i.user?.login === login));
  return { done, memos };
}

/** 終えたのではなく閉じたタスクの、閉じ方（重複・予定なし）。終えたものは ""。日誌の「完了」の札と、日報に出す（7-29） */
export function closedAs(issue: { state_reason?: string | null }): "重複" | "予定なし" | "" {
  return issue.state_reason === "duplicate" ? "重複" : issue.state_reason === "not_planned" ? "予定なし" : "";
}

/** 進行中のタスクの数（開いていて 状態:進行中 のもの。login があれば、その人の担当だけ。日報の「進行中」。4-45 #345） */
export function inProgressCount(open: GitHubIssue[], login: string | null): number {
  return open.filter(
    (i) => i.state === "open" && i.labels.some((l) => l.name === "状態:進行中") && (login === null || i.assignees.some((a) => a.login === login)),
  ).length;
}
