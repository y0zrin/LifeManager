import { labelInk } from "../../lib/labelInk";
import { useState, type ReactNode } from "react";
import type { GitHubLabel, Routine } from "../../lib/types";
import { LabelBadge } from "../common/LabelBadge";
import { tr, trx, weekdayName, joinWeekdays, labelText } from "../../lib/i18n";
import { isMobile } from "../../lib/platform";
import { usePhone } from "../../hooks/usePhone";
import { PhoneRoutines, PhoneWeekdays } from "../phone/PhoneRoutines";
import { PhoneSeg } from "../phone/PhoneBar";

interface RoutinesViewProps {
  routines: Routine[];
  availableLabels: GitHubLabel[];
  onSave: (routines: Routine[]) => Promise<void>;
  onRefresh: () => Promise<void>;
}

const weekdays = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const weekdayLabels: Record<string, string> = {
  mon: weekdayName(1), tue: weekdayName(2), wed: weekdayName(3), thu: weekdayName(4), fri: weekdayName(5), sat: weekdayName(6), sun: weekdayName(0),
};

export function RoutinesView({ routines, availableLabels, onSave, onRefresh }: RoutinesViewProps) {
  const phone = usePhone();
  const [showForm, setShowForm] = useState(false);
  const [editing, setEditing] = useState<Routine | null>(null);
  const [saving, setSaving] = useState(false);

  const [name, setName] = useState("");
  const [frequency, setFrequency] = useState("daily");
  const [days, setDays] = useState<string[]>([]);
  const [day, setDay] = useState("");
  const [time, setTime] = useState("09:00");
  const [title, setTitle] = useState("");
  const [selectedLabels, setSelectedLabels] = useState<string[]>(["種別:ルーチン"]);
  const [body, setBody] = useState("");
  const [autoClose, setAutoClose] = useState("");
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");

  // 編集のあいだに一覧を読み直しても、同じルーチンを指すようにする
  const editingIndex = editing ? (routines.includes(editing) ? routines.indexOf(editing) : routines.findIndex((r) => r.name === editing.name)) : -1;

  function buildRoutine(): Routine {
    return {
      name,
      schedule: {
        frequency,
        ...(frequency === "daily" && days.length > 0 ? { days } : {}),
        ...(frequency === "weekly" ? { day } : {}),
        ...(frequency === "monthly" ? { day: parseInt(day) } : {}),
        time,
        ...(startDate ? { start_date: startDate } : {}),
        ...(endDate ? { end_date: endDate } : {}),
      },
      issue: {
        title,
        labels: [...selectedLabels],
        ...(body ? { body } : {}),
      },
      ...(autoClose ? { auto_close: autoClose } : {}),
    };
  }

  async function handleSubmit() {
    const routine = buildRoutine();
    setSaving(true);
    try {
      if (editingIndex >= 0) {
        const updated = [...routines];
        updated[editingIndex] = routine;
        await onSave(updated);
      } else {
        await onSave([...routines, routine]);
      }
      resetForm();
    } finally {
      setSaving(false);
    }
  }

  function handleEdit(index: number) {
    const r = routines[index];
    setName(r.name);
    setFrequency(r.schedule.frequency);
    setDays(r.schedule.days || []);
    setDay(r.schedule.day != null ? String(r.schedule.day) : "");
    setTime(r.schedule.time);
    setTitle(r.issue.title);
    setSelectedLabels([...r.issue.labels]);
    setBody(r.issue.body || "");
    setAutoClose(r.auto_close || "");
    setStartDate(r.schedule.start_date || "");
    setEndDate(r.schedule.end_date || "");
    setEditing(r);
    setShowForm(true);
  }

  async function handleDelete(index: number) {
    if (editingIndex === index) resetForm();
    setSaving(true);
    try {
      await onSave(routines.filter((_, i) => i !== index));
    } finally {
      setSaving(false);
    }
  }

  function resetForm() {
    setName(""); setFrequency("daily"); setDays([]);
    setDay(""); setTime("09:00"); setTitle("");
    setSelectedLabels(["種別:ルーチン"]); setBody(""); setAutoClose("");
    setStartDate(""); setEndDate("");
    setEditing(null);
    setShowForm(false);
  }

  const isEditing = editing !== null;

  const scheduleText = (routine: Routine) =>
    routine.schedule.frequency === "daily"
      ? tr("毎日{v}", { v: routine.schedule.days ? ` (${joinWeekdays(routine.schedule.days.map((d) => weekdayLabels[d] || d))})` : "" })
      : routine.schedule.frequency === "weekly"
      ? tr("毎週{v}曜日", { v: weekdayLabels[String(routine.schedule.day)] || routine.schedule.day })
      : tr("毎月{day}日", { day: routine.schedule.day });
  const periodText = (routine: Routine) =>
    routine.schedule.start_date || routine.schedule.end_date ? ` [${routine.schedule.start_date || ""}〜${routine.schedule.end_date || ""}]` : "";

  if (phone) {
    const field = (label: string, input: ReactNode) => (
      <label className="ph-field"><span className="m-label">{label}</span>{input}</label>
    );
    // 種別は「ルーチン」に決まっているので、ほかの種別は出さない（前から付いている物は、外せるように出す）
    const labels = availableLabels.filter((l) => l.name !== "種別:ルーチン" && (!l.name.startsWith("種別:") || selectedLabels.includes(l.name)));
    // 毎週は曜日、毎月は日を選ぶまで保存できない
    const ready = !!name.trim() && !!title.trim() && (frequency === "daily" || !!day);
    return (
      <PhoneRoutines
        routines={routines}
        when={(r) => `${scheduleText(r)} ${r.schedule.time}${periodText(r)}`}
        editing={showForm}
        isNew={!isEditing}
        busy={saving}
        onAdd={() => { if (isEditing) resetForm(); setShowForm(true); }}
        onEdit={handleEdit}
        onCloseForm={() => { if (isEditing) resetForm(); else setShowForm(false); }}
        onSave={onSave}
        onRefresh={onRefresh}
        form={
          <div className="m-form">
            <input className="m-field" value={name} placeholder={tr("ルーチン名")} aria-label={tr("ルーチン名")} onChange={(e) => setName(e.target.value)} />
            <PhoneSeg label={tr("繰り返し")} value={frequency} onChange={(f) => { setFrequency(f); setDay(""); }}
              items={[{ key: "daily", label: tr("毎日") }, { key: "weekly", label: tr("毎週") }, { key: "monthly", label: tr("毎月") }]} />
            {frequency === "daily" && <PhoneWeekdays value={days} onToggle={(d) => setDays(days.includes(d) ? days.filter((x) => x !== d) : weekdays.filter((x) => x === d || days.includes(x)))} />}
            {frequency === "weekly" && <PhoneWeekdays value={[day]} onToggle={setDay} />}
            <div className="ph-fields">
              {frequency === "monthly" && field(tr("日（1-31）"), <input className="m-field" type="number" inputMode="numeric" min="1" max="31" value={day} onChange={(e) => setDay(e.target.value)} />)}
              {field(tr("作る時刻"), <input className="m-field" type="time" value={time} onChange={(e) => setTime(e.target.value)} />)}
              {field(tr("閉じる時刻"), <input className="m-field" type="time" value={autoClose} onChange={(e) => setAutoClose(e.target.value)} />)}
            </div>
            <input className="m-field" value={title} placeholder={tr("Issue タイトル（{{date}}, {{week}}, {{month}} が使えます）")} aria-label={tr("題")} onChange={(e) => setTitle(e.target.value)} />
            <textarea className="m-field" rows={4} value={body} placeholder={tr("本文（タスクリストは - [ ] で記述）")} aria-label={tr("本文")} onChange={(e) => setBody(e.target.value)} />
            {labels.length > 0 && (
              <div className="m-chips">
                {labels.map((l) => {
                  const on = selectedLabels.includes(l.name);
                  return (
                    <button key={l.name} type="button" className={`m-chip${on ? " on" : ""}`} aria-pressed={on}
                      onClick={() => setSelectedLabels(on ? selectedLabels.filter((n) => n !== l.name) : [...selectedLabels, l.name])}>{labelText(l.name)}</button>
                  );
                })}
              </div>
            )}
            <div className="ph-fields">
              {field(tr("開始日"), <input className="m-field" type="date" value={startDate} onChange={(e) => setStartDate(e.target.value)} />)}
              {field(tr("終了日"), <input className="m-field" type="date" value={endDate} onChange={(e) => setEndDate(e.target.value)} />)}
            </div>
          </div>
        }
        footer={
          <button type="button" className="m-go" disabled={!ready || saving} onClick={() => void handleSubmit().catch(() => {})}>
            {saving ? tr("保存中...") : isEditing ? tr("保存") : tr("追加")}
          </button>
        }
      />
    );
  }

  return (
    <div className="content">
      <div className="toolbar">
        <button onClick={() => { if (showForm) resetForm(); else setShowForm(true); }} className="btn-sm">
          {showForm ? "×" : tr("+ ルーチン追加")}
        </button>
        {/* PC の更新は ↻（タスク一覧と同じ。#314） */}
        <button onClick={onRefresh} className="btn-sm" title={tr("更新")} aria-label={tr("更新")}>{isMobile ? tr("更新") : "↻"}</button>
      </div>

      {showForm && (
        <div className="form-card" style={{ borderLeft: isEditing ? "3px solid var(--accent-blue)" : undefined }}>
          {isEditing && (
            <p style={{ fontSize: "var(--font-sm)", color: "var(--accent-blue)", margin: "0 0 var(--space-xs)" }}>
              {trx("「{name}」を編集中", { name: editing.name })}
            </p>
          )}
          <input value={name} onChange={(e) => setName(e.target.value)}
            placeholder={tr("ルーチン名")} className="input-full" />
          <div className="flex-row">
            <select value={frequency} onChange={(e) => setFrequency(e.target.value)} className="select-sm">
              <option value="daily">{tr("毎日")}</option>
              <option value="weekly">{tr("毎週")}</option>
              <option value="monthly">{tr("毎月")}</option>
            </select>
            <input type="time" value={time} onChange={(e) => setTime(e.target.value)}
              className="input-full" style={{ maxWidth: "120px" }} />
          </div>

          {frequency === "daily" && (
            <div className="flex-row flex-wrap gap-xs">
              {weekdays.map((wd) => (
                <label key={wd} style={{ fontSize: "var(--font-sm)", display: "flex", alignItems: "center", gap: "2px" }}>
                  <input type="checkbox" checked={days.includes(wd)}
                    onChange={(e) => {
                      if (e.target.checked) setDays([...days, wd]);
                      else setDays(days.filter((d) => d !== wd));
                    }}
                  />
                  {weekdayLabels[wd]}
                </label>
              ))}
            </div>
          )}

          {frequency === "weekly" && (
            <select value={day} onChange={(e) => setDay(e.target.value)} className="select-sm">
              <option value="">{tr("曜日を選択...")}</option>
              {weekdays.map((wd) => (
                <option key={wd} value={wd}>{trx("{weekdayLabels}曜日", { weekdayLabels: weekdayLabels[wd] })}</option>
              ))}
            </select>
          )}

          {frequency === "monthly" && (
            <input type="number" value={day} onChange={(e) => setDay(e.target.value)}
              placeholder={tr("日（1-31）")} className="input-full" style={{ maxWidth: "120px" }} min="1" max="31" />
          )}

          <input value={title} onChange={(e) => setTitle(e.target.value)}
            placeholder={tr("Issue タイトル（{{date}}, {{week}}, {{month}} が使えます）")} className="input-full" />
          <div className="label-selector">
            {availableLabels.map((l) => {
              const active = selectedLabels.includes(l.name);
              return (
                <span
                  key={l.name}
                  className={`label-chip ${active ? "active" : ""}`}
                  onClick={() => {
                    if (active) setSelectedLabels(selectedLabels.filter((n) => n !== l.name));
                    else setSelectedLabels([...selectedLabels, l.name]);
                  }}
                  style={{
                    color: labelInk(l.color),
                    backgroundColor: `#${l.color}`,
                  }}
                >
                  {l.name}
                </span>
              );
            })}
          </div>
          <textarea value={body} onChange={(e) => setBody(e.target.value)}
            placeholder={tr("本文（タスクリストは - [ ] で記述）")} className="textarea-full" />
          <div className="flex-row" style={{ alignItems: "center", gap: "var(--space-xs)" }}>
            <span style={{ fontSize: "var(--font-sm)", color: "var(--text-muted)", flexShrink: 0 }}>{tr("期間:")}</span>
            <input type="date" value={startDate} onChange={(e) => setStartDate(e.target.value)}
              className="input-full" style={{ maxWidth: "160px" }} />
            <span style={{ fontSize: "var(--font-sm)", color: "var(--text-faint)" }}>〜</span>
            <input type="date" value={endDate} onChange={(e) => setEndDate(e.target.value)}
              className="input-full" style={{ maxWidth: "160px" }} />
            <span style={{ fontSize: "var(--font-xs)", color: "var(--text-faint)" }}>{tr("（空欄で無期限）")}</span>
          </div>
          <input value={autoClose} onChange={(e) => setAutoClose(e.target.value)}
            placeholder={tr("自動クローズ時刻（例: 23:59、空欄で無効）")} className="input-full" style={{ maxWidth: "200px" }} />
          <div className="flex-row">
            <button onClick={handleSubmit} className="btn-primary" disabled={!name || !title || saving}>
              {saving ? tr("保存中...") : isEditing ? tr("更新") : tr("追加")}
            </button>
            {isEditing && (
              <button onClick={resetForm} className="btn-sm">{tr("キャンセル")}</button>
            )}
          </div>
        </div>
      )}

      {routines.map((routine, index) => {
        const scheduleStr = scheduleText(routine);
        const periodStr = periodText(routine);

        const shownLabels = routine.issue.labels.filter((labelName) => isMobile || labelName !== "種別:ルーチン");

        return (
          <div key={index} className="issue-card" style={editingIndex === index ? { borderColor: "var(--accent-blue)" } : undefined}>
            <div className="issue-card-header">
              <div>
                <strong>{routine.name}</strong>
                <span style={{ color: "var(--text-muted)", fontSize: "var(--font-sm)", marginLeft: "8px" }}>
                  {scheduleStr} {routine.schedule.time}{periodStr}
                </span>
              </div>
              <div className="flex-row" style={{ gap: "var(--space-xs)" }}>
                <button className="btn-sm" onClick={() => handleEdit(index)} disabled={saving}>{tr("編集")}</button>
                <button className="btn-sm" onClick={() => handleDelete(index)} disabled={saving}
                  style={{ color: "var(--accent-red)" }}>{tr("削除")}</button>
              </div>
            </div>
            {/* PC は、作る Issue の題がルーチンの名前と同じなら出さない。本文の書き出しも出さない（#314） */}
            {(isMobile || routine.issue.title !== routine.name) && <p className="issue-card-body">→ {routine.issue.title}</p>}
            {isMobile && routine.issue.body && (
              <p style={{ color: "var(--text-faint)", fontSize: "var(--font-xs)", margin: "2px 0", whiteSpace: "pre-wrap" }}>
                {routine.issue.body.length > 100 ? routine.issue.body.substring(0, 100) + "..." : routine.issue.body}
              </p>
            )}
            {/* PC は、どのルーチンにも付く「種別:ルーチン」を出さず、ほかのラベルは値だけにする。出すものがなければ行ごと出さない（#314） */}
            {(shownLabels.length > 0 || routine.auto_close) && (
              <div className="issue-card-labels">
                {shownLabels.map((labelName) => {
                  const found = availableLabels.find((l) => l.name === labelName);
                  return <LabelBadge key={labelName} name={labelName} color={found?.color || "666666"} short={!isMobile} />;
                })}
                {routine.auto_close && (
                  <span style={{ fontSize: "var(--font-xs)", color: "var(--text-muted)", marginLeft: "4px" }}>
                    {trx("自動クローズ: {auto_close}", { auto_close: routine.auto_close })}
                  </span>
                )}
              </div>
            )}
          </div>
        );
      })}
      {routines.length === 0 && (
        <p className="empty-message">{tr("ルーチンが設定されていません")}</p>
      )}
    </div>
  );
}
