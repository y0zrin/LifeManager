// スマホ: 開いているタスクの数 4 つと、状態ごとの帯（見るだけ。メニュー・オーバービュー）
import type { GitHubIssue } from "../../lib/types";
import { analyze, SOON_DAYS, stateColors } from "../../lib/analytics";
import { formatEstimate, sumEstimates, type EstimateSum } from "../../lib/estimate";
import { useEstimateUnit } from "../common/EstimateChip";
import { statusLabelOf } from "../../lib/snack";
import { listSep, tr, trx } from "../../lib/i18n";

/** 状態の名前（状態:進行中 → 進行中） */
export const stateName = (key: string) => (key ? tr(key.replace("状態:", "")) : tr("状態なし"));

export function PhoneNums({ issues, estimates }: { issues: GitHubIssue[]; estimates?: boolean }) {
  const a = analyze(issues, useEstimateUnit(), []);
  const est = (sum: EstimateSum) => estimates && sum.counted > 0 && <small>{formatEstimate(sum.total, sum.unit)}</small>;
  return (
    <div className="ph-nums">
      <div><b>{a.open.length}</b>{tr("開いている")}{est(a.openEstimate)}</div>
      <div><b>{a.overdue.length}</b>{tr("期限切れ")}</div>
      <div><b className={a.soon.length ? "soon" : undefined}>{a.soon.length}</b>{trx("{SOON_DAYS} 日以内", { SOON_DAYS })}</div>
      <div><b>{a.unassigned.length}</b>{tr("担当なし")}{est(a.unassignedEstimate)}</div>
    </div>
  );
}

/** 状態ごとの帯と、その名前と数。by が estimate なら見積もりで数える */
export function PhoneStates({ issues, stateOrder, by = "count" }: { issues: GitHubIssue[]; stateOrder: string[]; by?: "count" | "estimate" }) {
  const unit = useEstimateUnit();
  const a = analyze(issues, unit, stateOrder);
  const colorOf = stateColors(stateOrder, a.states.map((s) => s.key));
  const rows = a.states
    .map((s) => ({ key: s.key, n: by === "count" ? s.count : sumEstimates(a.open.filter((i) => statusLabelOf(i) === s.key), unit).total }))
    .filter((s) => s.n > 0);
  if (rows.length === 0) return null;
  const text = (r: (typeof rows)[number]) => (by === "count" ? String(r.n) : formatEstimate(r.n, unit));
  return (
    <>
      <div className="ph-states" role="img" aria-label={rows.map((r) => `${stateName(r.key)} ${text(r)}`).join(listSep())}>
        {rows.map((r) => <i key={r.key} style={{ flexGrow: r.n, background: colorOf(r.key) }} />)}
      </div>
      <div className="ph-legend">
        {rows.map((r) => <span key={r.key}><i style={{ background: colorOf(r.key) }} />{stateName(r.key)} {text(r)}</span>)}
      </div>
    </>
  );
}

/** タスク一覧の上（見るだけ）: 今の条件に当てはまるタスクの数と、だれの担当か・かけている絞り込み */
export function PhoneListTop({ issues, state, person, conditions }: { issues: GitHubIssue[]; state: "open" | "closed" | "all"; person: string; conditions: string[] }) {
  const a = analyze(issues, useEstimateUnit(), []);
  return (
    <div className="ph-panel ph-top">
      {state !== "closed" && (
        <>
          <span><b>{a.open.length}</b> {tr("開いている")}</span>
          <span><b>{a.overdue.length}</b> {tr("期限切れ")}</span>
          <span><b className={a.soon.length ? "soon" : undefined}>{a.soon.length}</b> {trx("{SOON_DAYS} 日以内", { SOON_DAYS })}</span>
        </>
      )}
      {state !== "open" && <span><b>{issues.length - a.open.length}</b> {tr("完了")}</span>}
      <span className="ph-top-right">{tr("担当: {name}", { name: person })}</span>
      {conditions.length > 0 && <span className="ph-top-line">{conditions.join(tr("・"))}</span>}
    </div>
  );
}
