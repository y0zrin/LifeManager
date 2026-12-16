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
 * memos は、その人がその日に作った 種別:メモ。どちらも番号の順
 */
export function memberDay(open: GitHubIssue[], closed: GitHubIssue[], login: string, date: string): { done: GitHubIssue[]; memos: GitHubIssue[] } {
  const all = new Map<number, GitHubIssue>();
  for (const issue of [...open, ...closed]) all.set(issue.number, issue);
  const list = [...all.values()].sort((a, b) => a.number - b.number);
  const done = list.filter(
    (i) => i.state === "closed" && localDay(i.closed_at) === date && !isMemo(i) && i.assignees.some((a) => a.login === login),
  );
  const memos = list.filter((i) => isMemo(i) && localDay(i.created_at) === date && i.user?.login === login);
  return { done, memos };
}
