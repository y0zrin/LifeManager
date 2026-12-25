// スマホのオーバービュー: 上に数（見るだけ）、中に状態・担当・8 週の流れ・メンバー・ペース、下に「表示するタスク」と数え方
import { useState, type ReactNode } from "react";
import type { GitHubIssue, GitHubMilestone, GitHubUser } from "../../lib/types";
import { analyze, WEEKS } from "../../lib/analytics";
import { formatEstimate } from "../../lib/estimate";
import { sectionOf } from "../../lib/section";
import type { PaceMode } from "../../lib/sprint";
import { tr, trx } from "../../lib/i18n";
import { MobileSheet } from "../common/MobileSheet";
import { useEstimateUnit } from "../common/EstimateChip";
import { PhoneBar, PhoneBtn, PhoneRow, PhoneSeg } from "./PhoneBar";
import { PhoneNums, PhoneStates } from "./PhoneStats";
import { nick } from "../../lib/nickname";

export type InsightsFilters = { milestone: string; assignee: string; domain: string };

interface PhoneInsightsProps {
  /** 今の絞り込みに当てはまるタスク（開いている・閉じたの両方） */
  scope: GitHubIssue[];
  stateOrder: string[];
  milestones: GitHubMilestone[];
  collaborators: GitHubUser[];
  domains: string[];
  filters: InsightsFilters;
  /** かけている条件（なければ「すべて」） */
  summary: string;
  onChange: (patch: Partial<InsightsFilters>) => void;
  mode: PaceMode;
  onMode: (mode: PaceMode) => void;
  /** メンバーの今とチームのペース（ローカルのプロジェクトでは、今日のあなた） */
  children: ReactNode;
  /** ローカルのプロジェクトの「今日はここまで」 */
  extraRow?: ReactNode;
}

const md = (date: string) => date.split("-").slice(1).map(Number).join("/");

/** 名前・横の帯・数の 1 行 */
export function PhoneMeter({ name, value, max, text, none }: { name: string; value: number; max: number; text: string; none?: boolean }) {
  return (
    <div className="ph-meter">
      <span className="ph-meter-name">{name}</span>
      <span className="ph-meter-bar"><i className={none ? "none" : undefined} style={{ width: `${max ? (value / max) * 100 : 0}%` }} /></span>
      <b>{text}</b>
    </div>
  );
}

export function PhoneInsights({ scope, stateOrder, milestones, collaborators, domains, filters, summary, onChange, mode, onMode, children, extraRow }: PhoneInsightsProps) {
  const unit = useEstimateUnit();
  const [open, setOpen] = useState(false);
  const [week, setWeek] = useState(WEEKS - 1);
  const a = analyze(scope, unit, stateOrder);
  const by = mode === "count" ? tr("件数") : tr("見積もり");
  const filtered = Object.values(filters).some((v) => v !== "all");

  const amount = (p: (typeof a.people)[number]) => (mode === "count" ? p.count : p.estimate.total);
  const people = a.people.filter((p) => amount(p) > 0).sort((x, y) => (x.login === null ? 1 : 0) - (y.login === null ? 1 : 0) || amount(y) - amount(x));
  const most = Math.max(0, ...people.map(amount));

  const top = Math.max(0, ...a.weeks.flatMap((w) => [w.created, w.closed]));
  const picked = a.weeks[week];
  const height = (n: number) => ({ height: `${top ? (n / top) * 100 : 0}%` });

  const chips = (label: string, value: string, items: [string, string][], pick: (key: string) => void) => (
    <div className="task-filter-group">
      <div className="task-filter-name">{label}</div>
      {items.map(([key, name]) => (
        <button key={key} type="button" className={`task-filter-opt${value === key ? " on" : ""}`} aria-pressed={value === key} onClick={() => pick(key)}>{name}</button>
      ))}
    </div>
  );

  return (
    <div className="phone-page">
      <div className="ph-panel"><PhoneNums issues={scope} estimates /></div>

      {a.open.length > 0 && (
        <>
          <div className="ph-panel">
            <h3 className="ph-title">{tr("状態ごと")}<span className="ph-title-n">{by}</span></h3>
            {people.length > 0 ? <PhoneStates issues={scope} stateOrder={stateOrder} by={mode} /> : <p className="ph-empty">{tr("見積もりの付いたタスクはありません")}</p>}
          </div>
          {people.length > 0 && (
            <div className="ph-panel">
              <h3 className="ph-title">{tr("担当ごと")}<span className="ph-title-n">{by}</span></h3>
              {people.map((p) => (
                <PhoneMeter key={p.login ?? ""} name={p.login === null ? tr("担当なし") : nick(p.login)} none={p.login === null} value={amount(p)} max={most}
                  text={mode === "count" ? tr("{count} 件", { count: p.count }) : formatEstimate(p.estimate.total, p.estimate.unit)} />
              ))}
            </div>
          )}
        </>
      )}

      <div className="ph-panel">
        <h3 className="ph-title">{tr("{WEEKS} 週の流れ", { WEEKS })}<span className="ph-title-n">{tr("件数")}</span></h3>
        <div className="ph-legend">
          <span><i className="created" />{trx("作った数 {createdSum}", { createdSum: a.weeks.reduce((n, w) => n + w.created, 0) })}</span>
          <span><i className="closed" />{trx("閉じた数 {closedSum}", { closedSum: a.weeks.reduce((n, w) => n + w.closed, 0) })}</span>
        </div>
        <div className="ph-weeks">
          {a.weeks.map((w, i) => {
            const text = tr("{md} からの週: 作った {created} 件・閉じた {closed} 件", { md: md(w.start), created: w.created, closed: w.closed });
            return (
              <button key={w.start} type="button" className={i === week ? "on" : undefined} aria-pressed={i === week} aria-label={text} onClick={() => setWeek(i)}>
                <span><i className="created" style={height(w.created)} /><i className="closed" style={height(w.closed)} /></span>
                <small>{md(w.start)}</small>
              </button>
            );
          })}
        </div>
        {picked && <p className="ph-weeks-note">{tr("{md} からの週: 作った {created} 件・閉じた {closed} 件", { md: md(picked.start), created: picked.created, closed: picked.closed })}</p>}
      </div>

      {children}

      <PhoneBar>
        {extraRow}
        <PhoneRow memo>
          <PhoneBtn size="wide" on={filtered} onClick={() => setOpen(true)}>
            <span className="phone-btn-text">{filtered ? summary : tr("すべてのタスク")}</span> <span aria-hidden="true">▴</span>
          </PhoneBtn>
          <PhoneSeg fit label={tr("数え方")} value={mode} onChange={onMode} items={[{ key: "count", label: tr("件数") }, { key: "estimate", label: tr("見積もり") }]} />
        </PhoneRow>
      </PhoneBar>

      <MobileSheet open={open} title={tr("表示するタスク")} onClose={() => setOpen(false)}
        footer={
          <>
            <button type="button" className="m-sub" disabled={!filtered} onClick={() => onChange({ milestone: "all", assignee: "all", domain: "all" })}>{tr("すべて外す")}</button>
            <button type="button" className="m-go" onClick={() => setOpen(false)}>{tr("閉じる")}</button>
          </>
        }>
        <div className="task-filter-grid">
          {chips(tr("マイルストーン"), filters.milestone, [["all", tr("すべて")], ...milestones.map((m): [string, string] => [String(m.number), m.title]), ["none", tr("マイルストーンなし")]], (milestone) => onChange({ milestone }))}
          {chips(tr("担当"), filters.assignee, [["all", tr("全員")], ...collaborators.map((c): [string, string] => [c.login, nick(c.login)]), ["none", tr("担当なし")]], (assignee) => onChange({ assignee }))}
          {domains.length > 0 && chips(tr("セクション"), filters.domain, [["all", tr("すべて")], ...domains.map((d): [string, string] => [d, sectionOf(d)])], (domain) => onChange({ domain }))}
        </div>
      </MobileSheet>
    </div>
  );
}
