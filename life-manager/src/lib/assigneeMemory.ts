// タスク一覧の担当者の絞り込みを、プロジェクトごとに、アプリを閉じるまで覚える（7-24）。
// 画面を移ると一覧の画面は作り直されるので、外した「担当者: 自分」が戻ってしまっていた。起動したときは「自分」から始める
import { followMeFilter } from "./project";
import { ME } from "./savedViews";

const chosen = new Map<string, string>();

/** 自分で選んだ担当者（"" はだれでも）を覚える。自分を選んだときは「自分」として覚える（名前が変わっても自分のまま） */
export function rememberAssignee(project: string, assignee: string, me: string): void {
  chosen.set(project, assignee && assignee === me ? ME : assignee);
}

/** 一覧を開いたときの担当者。選んでいなければ自分 */
export function startAssignee(project: string, me: string): string {
  const kept = chosen.get(project);
  return kept === undefined || kept === ME ? me : kept;
}

/** 自分の名前が変わった（読み終えた）とき。「だれでも」を選んでいたら、名前がまだないときの初めの値と取り違えない */
export function followAssignee(project: string, filter: string, before: string, now: string): string {
  return filter === "" && chosen.get(project) === "" ? "" : followMeFilter(filter, before, now);
}

/** 覚えたものを消す（テスト用） */
export function forgetAssignees(): void {
  chosen.clear();
}
