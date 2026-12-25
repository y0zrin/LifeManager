import type { GitHubIssue } from "../../lib/types";
import { issueRef } from "../../lib/issueRef";
import { PendingChip } from "./PendingChip";
import { ParentMark, SubIssueBadge } from "./SubIssueMarks";
import { DueChip } from "./DueChip";
import { EstimateChip } from "./EstimateChip";
import { ESTIMATE_PREFIX } from "../../lib/estimate";
import { Avatar } from "./Avatar";
import { labelValueText, tr } from "../../lib/i18n";
import { nickFull } from "../../lib/nickname";

interface TicketCardProps {
  issue: GitHubIssue;
  onSelect: (n: number) => void;
  /** 見れば分かるものを出さない（PC のマイルストーンの画面。マイルストーン名〔どのカードも同じ〕と「種別:イシュー」を出さず、
   *  期限・見積・チェックはタスク一覧のカード〔#311〕と同じ短い形にする。#314） */
  lean?: boolean;
}

/** カードに出すラベルの値（分類を外す。「種別:メモ」なら「メモ」を訳したもの） */
function labelShown(name: string): string {
  const v = labelValueText(name);
  if (v !== name) return v;
  return name.includes(":") ? name.split(":")[1] : name;
}

export function TicketCard({ issue, onSelect, lean = false }: TicketCardProps) {
  // Priority detection
  const priorityLabel = issue.labels.find((l) => l.name.startsWith("優先:"));
  const priorityColor = priorityLabel?.name === "優先:高" ? "var(--accent-red)"
    : priorityLabel?.name === "優先:中" ? "var(--accent-yellow)"
    : priorityLabel?.name === "優先:低" ? "var(--accent-green-hover)"
    : "transparent";

  // Category labels (セクション, 種別 - exclude 状態 and 優先 since shown elsewhere。見積もりは下の「📏 3」で出す)
  const displayLabels = issue.labels.filter(
    (l) => !l.name.startsWith("状態:") && !l.name.startsWith("優先:") && !l.name.startsWith(ESTIMATE_PREFIX) && !(lean && l.name === "種別:イシュー")
  );

  // Todo progress
  const todoMatch = issue.body?.match(/- \[[ x]\]/g);
  const todoTotal = todoMatch?.length || 0;
  const todoDone = issue.body?.match(/- \[x\]/g)?.length || 0;


  return (
    <div
      className={`ticket-card${lean ? " ticket-card--lean" : ""}`}
      onClick={() => onSelect(issue.number)}
      style={{ borderLeft: `3px solid ${priorityColor}` }}
    >
      <ParentMark issue={issue} />
      {/* Header: number + title */}
      <div className="ticket-header">
        <span className="ticket-number">{issueRef(issue.number)}</span>
        <span className="ticket-title">{issue.title}</span>
        {issue._pending && <PendingChip />}
      </div>

      {/* Labels row */}
      {displayLabels.length > 0 && (
        <div className="ticket-labels">
          {displayLabels.map((l) => (
            <span key={l.name} className="ticket-label" style={{
              background: `#${l.color}33`,
              color: `#${l.color}`,
              border: `1px solid #${l.color}44`
            }}>
              {labelShown(l.name)}
            </span>
          ))}
        </div>
      )}

      {/* Meta row: milestone, due date, todo progress, comments */}
      <div className="ticket-meta">
        {issue.milestone && !lean && (
          <span className="ticket-meta-item" title={issue.milestone.title}>
            🎯 {issue.milestone.title}
          </span>
        )}
        <DueChip issue={issue} compact={lean} />
        <EstimateChip issue={issue} bare={lean} />
        {todoTotal > 0 && (
          <span className="ticket-meta-item" title={lean ? `${tr("タスク:")} ${todoDone}/${todoTotal}` : undefined}>
            {lean ? "" : "✅ "}
            {todoDone}/{todoTotal}
          </span>
        )}
        <SubIssueBadge issue={issue} />
        {issue.comments > 0 && (
          <span className="ticket-meta-item">
            💬 {issue.comments}
          </span>
        )}
      </div>

      {/* Footer: assignees + todo progress bar */}
      <div className="ticket-footer">
        {todoTotal > 0 && (
          <div className="ticket-progress">
            <div className="ticket-progress-fill" style={{ width: `${(todoDone / todoTotal) * 100}%` }} />
          </div>
        )}
        {issue.assignees && issue.assignees.length > 0 && (
          <div className="ticket-assignees">
            {issue.assignees.map((a) => (
              <Avatar key={a.login} login={a.login} url={a.avatar_url} title={nickFull(a.login)} className="ticket-avatar" />
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
