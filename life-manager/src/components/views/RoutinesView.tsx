import { useRef, useState, type ReactNode } from "react";
import type { GitHubLabel, Routine } from "../../lib/types";
import { LabelBadge } from "../common/LabelBadge";
import { CreateForm, FieldRow, LabelRows, PickChip } from "../common/CreateForm";
import { Seg, Switch } from "../common/Seg";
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
  const [periodOpen, setPeriodOpen] = useState(false);
  const titleRef = useRef<HTMLInputElement>(null);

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
    setPeriodOpen(!!(r.schedule.start_date || r.schedule.end_date));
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
    setStartDate(""); setEndDate(""); setPeriodOpen(false);
    setEditing(null);
    setShowForm(false);
  }

  /** タイトルのカーソルの所に、{{date}} などを入れる（作るときに、その日の日付になる） */
  function insertInTitle(word: string) {
    const el = titleRef.current;
    const from = el?.selectionStart ?? title.length;
    const to = el?.selectionEnd ?? from;
    setTitle(title.slice(0, from) + word + title.slice(to));
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(from + word.length, from + word.length);
    });
  }

  const isEditing = editing !== null;
  // 毎週は曜日、毎月は日を選ぶまで保存できない
  const ready = !!name.trim() && !!title.trim() && (frequency === "daily" || !!day);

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
          <CreateForm
            write={
              <>
                <label className="cf-label"><span>{tr("ルーチンの名前")}</span><input value={name} autoFocus={!isEditing} onChange={(e) => setName(e.target.value)} className="input-full" /></label>
                <div className="cf-label">
                  <span>{tr("作るタスクのタイトル")}</span>
                  <input ref={titleRef} value={title} aria-label={tr("作るタスクのタイトル")} onChange={(e) => setTitle(e.target.value)} className="input-full" />
                  <div className="cf-words">
                    <button type="button" className="btn-sm" title="{{date}}" onClick={() => insertInTitle("{{date}}")}>{tr("+ 日付")}</button>
                    <button type="button" className="btn-sm" title="{{week}}" onClick={() => insertInTitle("{{week}}")}>{tr("+ 週の番号")}</button>
                    <button type="button" className="btn-sm" title="{{month}}" onClick={() => insertInTitle("{{month}}")}>{tr("+ 月")}</button>
                  </div>
                </div>
                <label className="cf-label cf-body"><span>{tr("本文")}</span><textarea value={body} onChange={(e) => setBody(e.target.value)} className="textarea-full" /></label>
              </>
            }
            pick={
              <>
                <FieldRow name={tr("繰り返し")}>
                  <Seg label={tr("繰り返し")} value={frequency} onChange={(f) => { if (f !== frequency) { setFrequency(f); setDay(""); } }}
                    items={[{ key: "daily", label: tr("毎日") }, { key: "weekly", label: tr("毎週") }, { key: "monthly", label: tr("毎月") }]} />
                </FieldRow>
                {frequency === "monthly" ? (
                  <FieldRow name={tr("日（1-31）")}>
                    <input type="number" value={day} aria-label={tr("日（1-31）")} onChange={(e) => setDay(e.target.value)} className="form-date" min="1" max="31" />
                  </FieldRow>
                ) : (
                  <FieldRow name={tr("曜日")}><span className="cf-days">
                    {weekdays.map((wd) => frequency === "weekly" ? (
                      <PickChip key={wd} on={day === wd} onClick={() => setDay(wd)}>{weekdayLabels[wd]}</PickChip>
                    ) : (
                      <PickChip key={wd} on={days.includes(wd)} onClick={() => setDays(days.includes(wd) ? days.filter((d) => d !== wd) : weekdays.filter((d) => d === wd || days.includes(d)))}>{weekdayLabels[wd]}</PickChip>
                    ))}
                  </span></FieldRow>
                )}
                <FieldRow name={tr("作る時刻")}><input type="time" value={time} aria-label={tr("作る時刻")} onChange={(e) => setTime(e.target.value)} className="form-date" /></FieldRow>
                <FieldRow name={tr("自動で閉じる")}>
                  <Switch on={!!autoClose} label={tr("自動で閉じる")} onChange={(on) => setAutoClose(on ? "23:59" : "")} />
                  {autoClose && <input type="time" value={autoClose} aria-label={tr("閉じる時刻")} onChange={(e) => setAutoClose(e.target.value)} className="form-date" />}
                </FieldRow>
                <FieldRow name={tr("期間")}>
                  {periodOpen ? (
                    <>
                      <input type="date" value={startDate} aria-label={tr("開始日")} onChange={(e) => setStartDate(e.target.value)} className="form-date" />
                      <span className="form-tilde">〜</span>
                      <input type="date" value={endDate} aria-label={tr("終了日")} onChange={(e) => setEndDate(e.target.value)} className="form-date" />
                      <button type="button" className="cf-x" aria-label={tr("期間をなくす")} title={tr("期間をなくす")} onClick={() => { setStartDate(""); setEndDate(""); setPeriodOpen(false); }}>×</button>
                    </>
                  ) : (
                    <button type="button" className="nc-chip cf-more" onClick={() => setPeriodOpen(true)}>{tr("+ 追加")}</button>
                  )}
                </FieldRow>
                <LabelRows available={availableLabels} value={selectedLabels} onChange={setSelectedLabels} routine />
              </>
            }
            foot={
              <>
                <button type="button" className="btn-sm" onClick={resetForm}>{tr("やめる")}</button>
                <button type="button" className="btn-primary" disabled={!ready || saving} onClick={() => void handleSubmit().catch(() => {})}>
                  {saving ? tr("保存中...") : isEditing ? tr("保存") : tr("追加")}
                </button>
              </>
            }
          />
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
