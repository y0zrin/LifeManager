// スマホのタスクのカード（1.1.1）: 左の ○ で完了、番号と期限・マイルストーンの下に題、下の段の状態の札で状態を変える。題を押すと詳細
import { useRef, useState, type CSSProperties, type MouseEvent } from "react";
import type { BoardColumn, GitHubIssue, WriteFailure } from "../../lib/types";
import { useFinish } from "../../hooks/useFinish";
import { stateColors } from "../../lib/analytics";
import { sectionOf, isSectionLabel } from "../../lib/section";
import { cardLabels } from "../../lib/labels";
import { issueRef } from "../../lib/issueRef";
import { statusLabelOf } from "../../lib/snack";
import { labelValueText, tr } from "../../lib/i18n";
import { Avatar } from "../common/Avatar";
import { DueChip } from "../common/DueChip";
import { EstimateChip } from "../common/EstimateChip";
import { PendingChip } from "../common/PendingChip";
import { IssueSendState, isUnsent } from "../common/Sending";
import { SubIssueBadge, useParentOf } from "../common/SubIssueMarks";
import { StateSheet } from "./StateSheet";
import { nickFull } from "../../lib/nickname";

export interface PhoneCardActions {
  onClose: (n: number) => Promise<WriteFailure>;
  onReopen: (n: number, undo?: boolean) => Promise<WriteFailure>;
  onPromote: (n: number) => void;
  onStatusChange: (n: number, status: string) => Promise<WriteFailure>;
  onSelect: (n: number) => void;
}

interface PhoneCardProps extends PhoneCardActions {
  issue: GitHubIssue;
  /** ボードの区画（状態の並び・名前・色） */
  columns: BoardColumn[];
  /** 番号の行に出すもの: 一覧はマイルストーン、マイルストーンの画面は見積もり */
  meta?: "milestone" | "estimate";
  /** この人の担当だけを出している時は、顔を出さない */
  only?: string;
  depth?: number;
  index?: number;
  fresh?: boolean;
  picking?: boolean;
  picked?: boolean;
  onTogglePick?: (n: number) => void;
}

/** 状態の札の色と名前 */
export function statusLook(columns: BoardColumn[], status: string): { color: string; name: string } {
  const column = columns.find((c) => c.key === status);
  return {
    color: stateColors(columns.map((c) => c.key), [status])(status),
    name: column ? tr(column.title) : status ? labelValueText(status) : tr("状態なし"),
  };
}

/** 題の近くに出すラベル。優先は「高」だけを出す。ほかは、種別（イシューは除く）・セクション・チームが足したラベル */
export function cardTags(issue: GitHubIssue) {
  return cardLabels(issue.labels, true).filter((l) => !l.name.startsWith("優先:") || l.name === "優先:高");
}

export function tagText(name: string): string {
  return name === "優先:高" ? tr("優先 高") : isSectionLabel(name) ? sectionOf(name) : labelValueText(name);
}

export function PhoneCard({
  issue, columns, meta = "milestone", only, depth = 0, index = 0, fresh, picking, picked, onTogglePick,
  onClose, onReopen, onPromote, onStatusChange, onSelect,
}: PhoneCardProps) {
  const cardRef = useRef<HTMLDivElement>(null);
  const checkRef = useRef<HTMLButtonElement>(null);
  const { leaving, finish } = useFinish(issue.number, cardRef, onClose, onReopen);
  const [choosing, setChoosing] = useState(false);
  const parent = useParentOf(issue);
  const unsent = isUnsent(issue);
  const done = issue.state === "closed" || leaving !== "none";
  const ref = issueRef(issue.number);
  const look = statusLook(columns, statusLabelOf(issue));
  const todos = issue.body?.match(/- \[[ x]\]/g) ?? [];
  const faces = (issue.assignees ?? []).filter((a) => a.login !== only);

  function press(e: MouseEvent) {
    if (unsent || (e.target as HTMLElement).closest(".pt-state, .pt-send")) return;
    if (picking) onTogglePick?.(issue.number);
    else onSelect(issue.number);
  }

  return (
    <div ref={cardRef} data-issue={issue.number}
      className={`issue-card pt-card${picked ? " issue-card--picked" : ""}${fresh ? " issue-card--fresh" : ""}${done ? " pt-card--done" : ""}${leaving === "shrink" ? " issue-card--leaving" : ""}${issue._sending ? " issue-card--sending" : ""}${issue._failed ? " issue-card--failed" : ""}`}
      style={{ marginLeft: depth > 0 ? `${Math.min(depth, 3) * 16}px` : undefined, "--i": index, "--vt-name": `issue-${issue.number}` } as CSSProperties}>
      {picking ? (
        <button type="button" className="pt-check pt-check--pick" role="checkbox" aria-checked={!!picked} aria-label={tr("{issueRef} を選ぶ", { issueRef: ref })} disabled={unsent}
          onClick={() => onTogglePick?.(issue.number)}><i>✓</i></button>
      ) : (
        <button type="button" className="pt-check" ref={checkRef} aria-label={`${ref} ${issue.state === "closed" ? tr("再開") : tr("完了")}`} disabled={unsent || leaving !== "none"}
          onClick={(e) => (issue.state === "closed" ? void onReopen(issue.number) : finish(e.currentTarget))}><i>✓</i></button>
      )}
      <div className="pt-body" onClick={press}>
        <button type="button" className="pt-main" disabled={unsent}>
          <span className="pt-meta">
            {!unsent && <span>{ref}</span>}
            {issue._pending && <PendingChip />}
            <DueChip issue={issue} compact />
            {meta === "estimate" ? <EstimateChip issue={issue} bare /> : issue.milestone && <span className="pt-cut">{issue.milestone.title}</span>}
            {todos.length > 0 && <span>☑ {todos.filter((t) => t === "- [x]").length}/{todos.length}</span>}
          </span>
          <span className="pt-title">{issue.title}</span>
          {depth === 0 && parent && <span className="pt-parent">↑ {parent.label} {parent.title}</span>}
        </button>
        {unsent ? (
          <div className="pt-send"><IssueSendState issue={issue} /></div>
        ) : (
          <div className="pt-low">
            {issue.state === "open" && !picking && (
              <button type="button" className="pt-state" aria-label={tr("状態: {name}", { name: look.name })} onClick={() => setChoosing(true)}>
                <span className="pt-pill" style={{ "--c": look.color } as CSSProperties}>{look.name}</span>
              </button>
            )}
            <span className="pt-tags">
              <SubIssueBadge issue={issue} />
              {cardTags(issue).map((l) => <span key={l.name} className="pt-tag">{tagText(l.name)}</span>)}
            </span>
            {faces.slice(0, 3).map((a) => <Avatar key={a.login} login={a.login} url={a.avatar_url} title={nickFull(a.login)} className="avatar-md" />)}
          </div>
        )}
      </div>
      {choosing && (
        <StateSheet issue={issue} columns={columns} onClose={() => setChoosing(false)} onStatus={onStatusChange} onPromote={onPromote} onFinish={() => finish(checkRef.current)} />
      )}
    </div>
  );
}
