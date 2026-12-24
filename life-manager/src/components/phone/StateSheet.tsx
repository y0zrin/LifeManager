// スマホ: 状態を選ぶパネル。並びはこのリポジトリのボードの区画（設定 → タスク）と同じ。
// 選ぶとすぐに変わり、「元に戻す」が出る
import type { ReactNode } from "react";
import type { BoardColumn, GitHubIssue, WriteFailure } from "../../lib/types";
import { MobileSheet, SheetOption } from "../common/MobileSheet";
import { changeStatusWithUndo, statusLabelOf } from "../../lib/snack";
import { labelValueText, tr } from "../../lib/i18n";

interface StateSheetProps {
  /** 状態を変えるタスク（null なら閉じている） */
  issue: GitHubIssue | null;
  columns: BoardColumn[];
  onClose: () => void;
  onStatus: (n: number, label: string) => Promise<WriteFailure>;
  /** 完了にする（お祝いと「元に戻す」は、呼んだ側が出す） */
  onFinish: (issue: GitHubIssue) => void;
  onPromote?: (n: number) => void;
  /** 状態の下に足す行（ボードの「自分の担当にする」など。押したら onClose も呼ぶ） */
  extra?: ReactNode;
}

export function StateSheet({ issue, columns, onClose, onStatus, onFinish, onPromote, extra }: StateSheetProps) {
  if (!issue) return null;
  const current = statusLabelOf(issue);
  // 「未分類」（none）の区画は、状態のラベルを外す
  const rows = columns.filter((c) => c.key === "none" || c.key.startsWith("状態:")).map((c) => ({ label: c.key === "none" ? "" : c.key, icon: c.emoji, name: tr(c.title) }));
  // ボードから外した状態が付いている時も、今の状態が見えるように、先頭に足す
  if (current && !rows.some((r) => r.label === current)) rows.unshift({ label: current, icon: "", name: labelValueText(current) });
  const memo = issue.labels.some((l) => l.name === "種別:メモ");
  const pick = (run: () => void) => () => {
    onClose();
    run();
  };
  return (
    <MobileSheet open title={issue.title} onClose={onClose}>
      {rows.map((r) => (
        <SheetOption key={r.label} icon={r.icon} on={r.label === current} onClick={pick(() => changeStatusWithUndo(issue, r, onStatus))}>
          {r.name}
        </SheetOption>
      ))}
      <div className="m-sheet-line" />
      {extra}
      {memo && onPromote && (
        <SheetOption icon="⤴️" onClick={pick(() => onPromote(issue.number))}>
          {tr("昇華（タスクにする）")}
        </SheetOption>
      )}
      <SheetOption icon="✓" onClick={pick(() => onFinish(issue))}>
        {tr("完了にする")}
      </SheetOption>
    </MobileSheet>
  );
}
