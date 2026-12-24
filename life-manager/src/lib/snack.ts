// スマホの画面の下に出す知らせ（PhoneStatus が出す）。「元に戻す」を付けられる。完了の知らせは celebrate.ts
import { issueRef } from "./issueRef";
import { tr } from "./i18n";
import type { GitHubIssue, WriteFailure } from "./types";

export interface SnackDetail {
  text: string;
  /** できなかった（閉じるまで残す） */
  error?: boolean;
  undo?: () => void;
  /** undo を付ける時: 書き込みのあとに来る結果の文のうち、この頭で始まるものは、同じことを言うだけなので出さない */
  same?: string;
}

export const SNACK_EVENT = "lm-snack";

export function snack(detail: SnackDetail) {
  window.dispatchEvent(new CustomEvent<SnackDetail>(SNACK_EVENT, { detail }));
}

/** 今の状態のラベル（付いていなければ空） */
export function statusLabelOf(issue: Pick<GitHubIssue, "labels">): string {
  return issue.labels.find((l) => l.name.startsWith("状態:"))?.name ?? "";
}

/**
 * 状態を変えて、「元に戻す」を出す。戻すのは、変える書き込みが済んでから（先に届くと、変えた方が残る）。
 * 変えられなかった時は、結果の文（エラー）が「元に戻す」に代わって出る
 */
export function changeStatusWithUndo(
  issue: GitHubIssue,
  next: { label: string; name: string },
  change: (n: number, label: string) => Promise<WriteFailure>,
) {
  const before = statusLabelOf(issue);
  if (before === next.label) return;
  const work = change(issue.number, next.label);
  snack({
    text: tr("「{title}」を「{state}」にしました", { title: issue.title, state: next.name }),
    same: `${issueRef(issue.number)} → `,
    undo: () => void work.then((why) => (why === null ? change(issue.number, before) : why)),
  });
}
