// PC の作る欄（タスク・ルーチン。#606）: 左に書くこと、右に選ぶこと。項目ごとに見出しを付ける
import { useMemo, useState, type ReactNode } from "react";
import type { GitHubLabel } from "../../lib/types";
import { estimateLabel, formatEstimate, parseEstimateLabel, UNITS, withEstimate } from "../../lib/estimate";
import { labelText, labelValueText, tr } from "../../lib/i18n";
import { KIND_PREFIX, labelOptions, pickedIn, pickOne, PRIORITY_PREFIX, STATUS_PREFIX, toggleLabel, type LabelOption } from "../../lib/labelPick";
import { sectionOf } from "../../lib/section";
import { useEstimateUnit } from "./EstimateChip";
import { Seg } from "./Seg";

/** ほかのラベルがこれより多いときは、選んだものだけを出しておく */
const MANY = 6;

export function CreateForm({ write, pick, foot }: { write: ReactNode; pick: ReactNode; foot: ReactNode }) {
  return (
    <div className="cf">
      <div className="cf-in">
        <div className="cf-write">{write}</div>
        <div className="cf-pick">{pick}</div>
        <div className="cf-foot">{foot}</div>
      </div>
    </div>
  );
}

/** 右の 1 行（見出しと、選ぶもの） */
export function FieldRow({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="cf-row" role="group" aria-label={name}>
      <b>{name}</b>
      <div className="cf-val">{children}</div>
    </div>
  );
}

export function PickChip({ on, onClick, title, children }: { on: boolean; onClick: () => void; title?: string; children: ReactNode }) {
  return <button type="button" className={`nc-chip cf-chip${on ? " on" : ""}`} aria-pressed={on} title={title} onClick={onClick}>{children}</button>;
}

/** ラベルの色の点（まだリポジトリにないラベルは、点線の丸） */
function Dot({ color }: { color: string | null }) {
  return <i className={`cf-dot${color ? "" : " new"}`} aria-hidden="true" style={color ? { background: `#${color}` } : undefined} />;
}

const newNote = (o: LabelOption) => (o.color ? undefined : tr("まだリポジトリにないラベルです（作るときに GitHub が作ります）"));

/** 種別・状態・セクション・優先・見積もり・ほかのラベルの行 */
export function LabelRows({ available, value, onChange, routine = false }: { available: GitHubLabel[]; value: string[]; onChange: (labels: string[]) => void; routine?: boolean }) {
  const unit = useEstimateUnit();
  const [all, setAll] = useState(false);
  const options = useMemo(() => labelOptions(available, value, routine), [available, value, routine]);
  const estimate = value.map(parseEstimateLabel).find((e) => e !== null) ?? null;
  const spec = UNITS[unit];
  // 決めた数にない見積もり・別の単位の見積もりが付いているときは、それも並べる
  const odd = estimate && (estimate.unit !== unit || !spec.values.includes(estimate.value)) ? estimate : null;
  const estimateKey = estimate ? estimateLabel(estimate.value, estimate.unit) : "";
  const others = options.other.length > MANY && !all ? options.other.filter((o) => value.includes(o.name)) : options.other;
  const chip = (o: LabelOption, text: string) => (
    <PickChip key={o.name} on={value.includes(o.name)} title={newNote(o)} onClick={() => onChange(toggleLabel(value, o.name))}><Dot color={o.color} />{text}</PickChip>
  );

  return (
    <>
      {options.kind.length > 0 && (
        <FieldRow name={tr("種別")}>
          <Seg label={tr("種別")} value={pickedIn(value, KIND_PREFIX)} onChange={(name) => onChange(pickOne(value, KIND_PREFIX, name))}
            items={options.kind.map((o) => ({ key: o.name, label: labelValueText(o.name), title: newNote(o) }))} />
        </FieldRow>
      )}
      {options.status.length > 0 && (
        <FieldRow name={tr("状態")}>
          <select className="select-sm" value={pickedIn(value, STATUS_PREFIX)} aria-label={tr("状態")} onChange={(e) => onChange(pickOne(value, STATUS_PREFIX, e.target.value))}>
            <option value="">{tr("なし")}</option>
            {options.status.map((o) => <option key={o.name} value={o.name}>{labelValueText(o.name)}</option>)}
          </select>
        </FieldRow>
      )}
      {options.section.length > 0 && <FieldRow name={tr("セクション")}>{options.section.map((o) => chip(o, sectionOf(o.name)))}</FieldRow>}
      {options.priority.length > 0 && (
        <FieldRow name={tr("優先")}>
          <Seg label={tr("優先")} value={pickedIn(value, PRIORITY_PREFIX)} onChange={(name) => onChange(pickOne(value, PRIORITY_PREFIX, name))}
            items={[{ key: "", label: tr("なし") }, ...options.priority.map((o) => ({ key: o.name, label: <><Dot color={o.color} />{labelValueText(o.name)}</>, title: newNote(o) }))]} />
        </FieldRow>
      )}
      <FieldRow name={tr("見積もり")}>
        <Seg label={tr("見積もり")} value={estimateKey}
          onChange={(key) => { if (key !== estimateKey) onChange(withEstimate(value, key ? parseEstimateLabel(key)!.value : null, unit)); }}
          items={[
            { key: "", label: tr("なし") },
            ...spec.values.map((v) => ({ key: estimateLabel(v, unit), label: formatEstimate(v, unit), title: spec.valueGuide?.[v] })),
            ...(odd ? [{ key: estimateKey, label: formatEstimate(odd.value, odd.unit) }] : []),
          ]} />
      </FieldRow>
      {options.other.length > 0 && (
        <FieldRow name={tr("ほかのラベル")}>
          {others.map((o) => chip(o, labelText(o.name)))}
          {options.other.length > MANY && (
            <button type="button" className="nc-chip cf-more" aria-expanded={all} onClick={() => setAll(!all)}>{all ? tr("たたむ") : tr("+ 選ぶ")}</button>
          )}
        </FieldRow>
      )}
    </>
  );
}
