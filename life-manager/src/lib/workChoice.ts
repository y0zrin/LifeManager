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
 * 既定のブランチ。GitHub の既定のブランチ（origin/HEAD）が分かればそれ。分からなければ main、なければ master。
 * まだコミットがない（git init したばかり）ときは、ブランチの一覧に何も出ないので、今のブランチ（git init が作った main など）にする（6-5 #359）
 */
export function defaultBranchOf(st: Pick<GitStatus, "default_branch" | "branch" | "head">, branches: string[]): string {
  if (st.default_branch) return st.default_branch;
  if (branches.includes("main")) return "main";
  if (branches.includes("master")) return "master";
  if (st.head === "" && st.branch !== "") return st.branch;
  return "master";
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

/**
 * 作業をするの札で切り替えるときに、もとのブランチの変更を退避する印（4-46 #350）。
 * 言語を変えたあとでも同じ退避を見つけられるよう、日本語のまま（訳さない）
 */
export function workStashMessage(branch: string): string {
  return `${branch} の作業中`;
}

/** そのブランチを離れるときに退避した変更（git の %gs は「On ブランチ: 印」）。いちばん新しいもの（番号の小さいもの）。なければ null */
export function findWorkStash<T extends { index: number; message: string }>(stashes: T[], branch: string): T | null {
  if (!branch) return null;
  const want = `On ${branch}: ${workStashMessage(branch)}`;
  const found = stashes.filter((s) => s.message === want);
  return found.length > 0 ? found.reduce((a, b) => (b.index < a.index ? b : a)) : null;
}

/**
 * タスクなしの欄の段（4-46 #350）: 1 この PC の変更 → 2 プル → 3 直す → 4 コミット → 5 プッシュ。
 * 今の段を返す（6 はそろった）。ローカルのプロジェクトは、プルとプッシュを見ない
 */
export function syncStep(
  st: Pick<GitStatus, "files" | "conflicted" | "upstream" | "ahead" | "behind">,
  localProject: boolean,
  needsPush: boolean,
): number {
  if (st.conflicted) return 3;
  if (!localProject && st.upstream && st.behind > 0) return 2;
  if (st.files.length > 0) return 4;
  if (!localProject && needsPush) return 5;
  return 6;
}

interface WorkIssue {
  number: number;
  labels: { name: string }[];
  assignees?: { login: string }[] | null;
}

/**
 * 自分の作業の札に出すタスク（4-46 #350）: 今のタスクと、自分が担当で進行中のタスクのうち、作業のブランチがこの PC にあるもの。番号の順。
 * branchOf は、そのタスクの作業のブランチがこの PC にあれば名前を、なければ null を返す
 */
export function myWork<T extends WorkIssue>(issues: T[], login: string, current: number | null, inProgressLabel: string, branchOf: (issue: T) => string | null): T[] {
  return issues
    .filter(
      (i) =>
        i.number === current ||
        (!!login && !!i.assignees?.some((a) => a.login === login) && i.labels.some((l) => l.name === inProgressLabel) && branchOf(i) !== null),
    )
    .sort((a, b) => a.number - b.number);
}
