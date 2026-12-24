import type { GitHubIssue } from "../../lib/types";
import { formatEstimate, formatNumber } from "../../lib/estimate";
import { burndown, dayOfDate, dayOfTime, dateOfDay, type PaceMode } from "../../lib/sprint";
import { issueRef } from "../../lib/issueRef";
import { useEstimateUnit } from "./EstimateChip";
import { usePhone } from "../../hooks/usePhone";
import { tr, trx } from "../../lib/i18n";

/** YYYY-MM-DD → 「9/28」 */
function md(date: string): string {
  const [, m, d] = date.split("-").map(Number);
  return `${m}/${d}`;
}

interface BurndownProps {
  start: string;
  end: string | null;
  /** マイルストーンの Issue（開いている・閉じた） */
  issues: GitHubIssue[];
  mode: PaceMode;
}

// 図の大きさ（viewBox の中の座標）
const WIDE = { W: 760, H: 220, LEFT: 40, RIGHT: 750, TOP: 20, BOTTOM: 190, LINE: 14 };
/** スマホの画面: 幅に合わせて小さくなる分、図の幅をせまくして、字を大きいままにする */
const NARROW = { W: 340, H: 230, LEFT: 30, RIGHT: 334, TOP: 14, BOTTOM: 196, LINE: 18 };

/**
 * マイルストーン（スプリント）のバーンダウン。残り・経過・このペースで終わる日の 3 つの数字と、
 * 日ごとの残りの図（点線が理想、途中で足した分は線が上がる、期限を超えた所は赤）
 */
export function Burndown({ start, end, issues, mode }: BurndownProps) {
  const unit = useEstimateUnit();
  const phone = usePhone();
  const { W, H, LEFT, RIGHT, TOP, BOTTOM, LINE } = phone ? NARROW : WIDE;
  /** 右の端から room の内側にあるか（文字が切れないよう、線の左に書くとき） */
  const nearRight = (px: number, room: number) => px > RIGHT - room;
  const b = burndown({ start, end }, issues, mode, unit);
  const fmt = (v: number) => (mode === "count" ? tr("{formatNumber} 件", { formatNumber: formatNumber(v) }) : formatEstimate(v, unit));

  // --- 数字 ---
  const proj = b.projection;
  const paceValue =
    proj.kind === "date" ? tr("{md} ごろ", { md: md(proj.date) }) :
    proj.kind === "done" ? tr("終わりました") :
    proj.kind === "notStarted" ? tr("まだ") :
    proj.kind === "early" ? "—" : "—";
  const paceNote =
    proj.kind === "date"
      ? proj.lateDays === null ? tr("期限は決まっていません")
        : proj.lateDays > 0 ? tr("期限より {lateDays} 日遅れの見込み", { lateDays: proj.lateDays })
        : tr("期限に間に合う見込み")
      : proj.kind === "done" ? tr("残りはありません")
      : proj.kind === "notStarted" ? tr("始まるのは {md}", { md: md(start) })
      : proj.kind === "early" ? tr("始まったばかりで、まだ出せません")
      : tr("残りが減っていません（足した分と同じくらい）");
  const late = proj.kind === "date" && proj.lateDays !== null && proj.lateDays > 0;

  // --- 図 ---
  const startDay = dayOfDate(start);
  const endDay = end ? dayOfDate(end) : null;
  const lastPoint = b.points.length ? dayOfDate(b.points[b.points.length - 1].date) : startDay;
  const projDay = proj.kind === "date" ? dayOfDate(proj.date) : null;
  // 見込みの日が遠すぎるときは、期限の 3 週間あとまでで切る
  const maxDay = Math.max(endDay ?? lastPoint, lastPoint, projDay !== null ? Math.min(projDay, (endDay ?? lastPoint) + 21) : 0, startDay + 1);
  const top = Math.max(b.initial + b.addedTotal, ...b.points.map((p) => p.remaining), 1);
  const yMax = niceMax(top);
  const x = (day: number) => LEFT + ((day - startDay) / (maxDay - startDay)) * (RIGHT - LEFT);
  const y = (v: number) => BOTTOM - (v / yMax) * (BOTTOM - TOP);
  const actual = b.points.map((p) => `${x(dayOfDate(p.date)).toFixed(1)},${y(p.remaining).toFixed(1)}`).join(" ");
  const ticks = [0, 0.25, 0.5, 0.75, 1].map((t) => t * yMax);
  const labelDays = [...new Set([startDay, endDay, lastPoint, maxDay].filter((d): d is number => d !== null))];
  const biggestAdd = b.added.reduce<(typeof b.added)[number] | null>((m, a) => (!m || a.amount > m.amount ? a : m), null);

  return (
    <div className="burndown">
      <div className="bd-kpis">
        <div className="bd-kpi">
          <div className="bd-kpi-k">{tr("残り")}</div>
          <div className="bd-kpi-v bd-est">{fmt(b.remaining)}</div>
          <div className="bd-kpi-s">
            {trx("全体 {fmt}", { fmt: fmt(b.total) })}
            {b.addedTotal > 0 && <>{trx("（途中で +{fmt}）", { fmt: fmt(b.addedTotal) })}</>}
            {b.missing > 0 && <>{trx("・見積もりなし {missing} 件", { missing: b.missing })}</>}
          </div>
        </div>
        <div className="bd-kpi">
          <div className="bd-kpi-k">{tr("経過")}</div>
          <div className="bd-kpi-v">{b.totalDays ? tr("{min} / {totalDays} 日", { min: Math.min(b.elapsed, b.totalDays), totalDays: b.totalDays }) : tr("{elapsed} 日", { elapsed: b.elapsed })}</div>
          <div className="bd-kpi-s">{b.idealNow !== null ? tr("理想なら残り {fmt}", { fmt: fmt(Math.round(b.idealNow * 10) / 10) }) : tr("期限を決めると理想の線が出ます")}</div>
        </div>
        <div className={`bd-kpi${late ? " bd-kpi--late" : ""}`}>
          <div className="bd-kpi-k">{tr("このペースだと")}</div>
          <div className="bd-kpi-v">{paceValue}</div>
          <div className="bd-kpi-s">{paceNote}</div>
        </div>
      </div>

      {b.points.length > 0 && (
        <div className="bd-box">
          <div className="bd-title">{tr("バーンダウン（残りの量）")}</div>
          <svg viewBox={`0 0 ${W} ${H}`} className="bd-svg" role="img"
            aria-label={tr("残り {fmt}。開始 {md}{v}", { fmt: fmt(b.remaining), md: md(start), v: end ? tr("、期限 {md}", { md: md(end) }) : "" })}>
            {ticks.map((v) => (
              <g key={v}>
                <line x1={LEFT} y1={y(v)} x2={RIGHT} y2={y(v)} className={v === 0 ? "bd-axis" : "bd-grid"} />
                <text x={LEFT - 6} y={y(v) + 4} className="bd-label" textAnchor="end">{formatNumber(Math.round(v * 10) / 10)}</text>
              </g>
            ))}
            {endDay !== null && (
              <>
                {maxDay > endDay && <rect x={x(endDay)} y={TOP} width={x(maxDay) - x(endDay)} height={BOTTOM - TOP} className="bd-over" />}
                <line x1={x(endDay)} y1={TOP} x2={x(endDay)} y2={BOTTOM} className="bd-deadline" />
                {/* 右の端に近いときは、線の左に書く（切れないように） */}
                <text x={nearRight(x(endDay), 70) ? x(endDay) - 4 : x(endDay) + 4} y={TOP + 12} className="bd-deadline-text"
                  textAnchor={nearRight(x(endDay), 70) ? "end" : "start"}>{trx("期限 {md}", { md: md(end!) })}</text>
                <line x1={x(startDay)} y1={y(b.initial)} x2={x(endDay)} y2={y(0)} className="bd-ideal" />
              </>
            )}
            <polyline points={actual} className="bd-actual" />
            {proj.kind === "date" && projDay !== null && projDay <= maxDay && (
              <>
                <line x1={x(lastPoint)} y1={y(b.remaining)} x2={x(projDay)} y2={y(0)} className="bd-proj" />
                <circle cx={x(projDay)} cy={y(0)} r={4} className={late ? "bd-proj-dot bd-proj-dot--late" : "bd-proj-dot"} />
                {!phone && <text x={x(projDay) - 4} y={y(0) - 10} className={late ? "bd-proj-text bd-proj-text--late" : "bd-proj-text"} textAnchor="end">
                  {trx("このペースだと {md}", { md: md(proj.date) })}
                </text>}
              </>
            )}
            {dayOfTime(new Date()) === lastPoint && (
              <>
                <line x1={x(lastPoint)} y1={TOP} x2={x(lastPoint)} y2={BOTTOM} className="bd-today" />
                <text x={nearRight(x(lastPoint), 40) ? x(lastPoint) - 4 : x(lastPoint) + 4} y={TOP + 12 + LINE} className="bd-today-text"
                  textAnchor={nearRight(x(lastPoint), 40) ? "end" : "start"}>{tr("今日")}</text>
              </>
            )}
            {biggestAdd && !phone && (
              <text x={nearRight(x(dayOfDate(biggestAdd.date)), 220) ? x(dayOfDate(biggestAdd.date)) - 4 : x(dayOfDate(biggestAdd.date)) + 4}
                y={Math.max(TOP + 12, y(top) - 2)} className="bd-add-text"
                textAnchor={nearRight(x(dayOfDate(biggestAdd.date)), 220) ? "end" : "start"}>
                {biggestAdd.issues.length > 2
                  ? tr("+{amount}（{refs} ほか を足した）", { amount: fmt(biggestAdd.amount), refs: biggestAdd.issues.slice(0, 2).map(issueRef).join(tr("・")) })
                  : tr("+{amount}（{refs} を足した）", { amount: fmt(biggestAdd.amount), refs: biggestAdd.issues.slice(0, 2).map(issueRef).join(tr("・")) })}
              </text>
            )}
            {labelDays.map((d) => (
              <text key={d} x={x(d)} y={H - 12} className="bd-label"
                textAnchor={d === startDay ? "start" : d === maxDay ? "end" : "middle"}>{md(dateOfDay(d))}</text>
            ))}
          </svg>
          <div className="bd-legend">
            <span><i className="bd-leg-ideal" />{tr("理想（期限にちょうど 0）")}</span>
            <span><i className="bd-leg-actual" />{tr("実際の残り")}</span>
            <span><i className="bd-leg-proj" />{tr("このペースの見込み")}</span>
            <span className="bd-legend-note">{tr("Issue は作った日から数えます（途中で足した分は線が上がります）")}</span>
          </div>
        </div>
      )}
    </div>
  );
}

/** 目盛りの上の端（4 つに分けてきりのよい数になるよう丸める。例: 51 → 60） */
function niceMax(v: number): number {
  const p = Math.pow(10, Math.floor(Math.log10(v)));
  for (const m of [1, 1.2, 1.6, 2, 2.4, 3, 4, 5, 6, 8, 10]) if (v <= m * p) return m * p;
  return 10 * p;
}
