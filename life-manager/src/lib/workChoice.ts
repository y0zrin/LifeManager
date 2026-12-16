import type { GitStatus } from "./types";

/**
 * 作業をするで選んでいる作業: Issue の番号、タスクなし（"free"。タスクに割り当てない git の作業）、まだ選んでいない（null）。
 * タスクなしのコミットには Issue 番号を付けない（変更 21・4-48 #352）
 */
export type IssueChoice = number | "free" | null;

/** この PC に覚えた値を読む（"free" か整数。ほかは選んでいない） */
export function parseIssueChoice(value: string | null): IssueChoice {
  if (value === "free") return "free";
  const n = Number(value);
  return value && Number.isInteger(n) ? n : null;
}

/**
 * タスクを選んでいないときに、作業をするを一覧（①）ではなくタスクなしで開くか（4-48 #352）。
 * GitHub や、途中の操作とそろえる必要があるとき: 変更がある・競合がある・マージなどの途中・
 * GitHub に新しいコミットがある・まだ送っていないコミットがある（GitHub のプロジェクトで、上流があるときだけ）
 */
export function opensFree(
  st: Pick<GitStatus, "files" | "conflicted" | "operation" | "upstream" | "ahead" | "behind">,
  localProject: boolean,
): boolean {
  if (st.files.length > 0 || st.conflicted || st.operation !== null) return true;
  if (localProject || !st.upstream) return false;
  return st.behind > 0 || st.ahead > 0;
}
