import type { GitHubIssue } from "../../lib/types";
import { daysUntil, dueOf } from "../../lib/due";
import { tr } from "../../lib/i18n";

/** 期限まで、この日数以内なら黄色で知らせる */
const SOON_DAYS = 3;

/**
 * カードの「📅 10/10（あと 12 日）」。過ぎていたら赤で「⚠ 9/25（3 日超過）」。閉じた Issue には出さない。
 * compact（タスク一覧のカード。#311）なら「あと 12 日」「⚠ 3 日超過」だけにし、日付は title へ
 */
export function DueChip({ issue, compact = false }: { issue: GitHubIssue; compact?: boolean }) {
  if (issue.state === "closed") return null;
  const due = dueOf(issue);
  if (!due) return null;
  const days = daysUntil(due.date);
  const [, m, d] = due.date.split("-").map(Number);
  const date = `${m}/${d}`;
  const from = due.source === "gantt" ? tr("ガントの終了日") : tr("マイルストーン「{v}」の期限", { v: issue.milestone?.title ?? "" });
  if (days < 0) {
    return (
      <span className="due-chip due-chip--over" title={compact ? tr("期限 {date}（{from}）を過ぎています", { date, from }) : tr("期限（{from}）を過ぎています", { from })}>
        ⚠ {compact ? tr("{days} 日超過", { days: -days }) : tr("{date}（{days} 日超過）", { date, days: -days })}
      </span>
    );
  }
  if (compact) {
    return (
      <span className={`due-chip${days <= SOON_DAYS ? " due-chip--soon" : ""}`} title={tr("期限 {date}（{from}）", { date, from })}>
        {days === 0 ? tr("今日") : tr("あと {days} 日", { days })}
      </span>
    );
  }
  return (
    <span className={`due-chip${days <= SOON_DAYS ? " due-chip--soon" : ""}`} title={tr("期限（{from}）", { from })}>
      📅 {days === 0 ? tr("{date}（今日）", { date }) : tr("{date}（あと {days} 日）", { date, days })}
    </span>
  );
}
