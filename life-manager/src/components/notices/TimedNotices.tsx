/**
 * 設定 → 通知 の「決まった時刻の通知」（#588 で SettingsView から分け、#590 で編集できるようにした）。
 * 行を押すと、その場で編集する（スマホは下からパネルが出る）。右のスイッチでオンとオフを替える
 */
import { useState, type ReactNode } from "react";
import { usePhone } from "../../hooks/usePhone";
import { joinWeekdays, tr, weekdayName } from "../../lib/i18n";
import { invoke } from "../../lib/invoke";
import { cleaned, daysOf, destinations, isOn, problemOf, replaceIn, switched, toggleDay, WEEKDAYS, withDestinations, withFrequency } from "../../lib/timedNotices";
import type { NotificationSchedule } from "../../lib/types";
import { MobileSheet } from "../common/MobileSheet";
import { Seg, Switch } from "../common/Seg";
import { NoticeCard } from "./NoticeCard";

const DAY_NAME: Record<string, string> = Object.fromEntries(WEEKDAYS.map((d, i) => [d, weekdayName((i + 1) % 7)]));
const KINDS = [
  { key: "today_tasks", label: tr("今日のタスク"), title: tr("今日が期限のタスクと、進行中のタスク。なければ送りません") },
  { key: "overdue", label: tr("期限を過ぎたタスク"), title: tr("なければ送りません") },
  { key: "summary", label: tr("全体のまとめ"), title: tr("オープン・進行中・ブロックの数") },
  { key: "custom", label: tr("自由な文") },
];
const EVERY = [
  { key: "daily", label: tr("毎日") },
  { key: "weekly", label: tr("毎週") },
  { key: "monthly", label: tr("毎月") },
];
const PROBLEM = { name: null, time: null, message: null, same: tr("⚠️ 同じ名前の通知があります"), to: tr("⚠️ 送り先を選んでください") };

/** いつ出すか（「月火水木金 09:00」） */
function whenText({ schedule: s }: NotificationSchedule): string {
  const time = s.time;
  if (s.frequency === "weekly") return tr("毎週{day}曜 {time}", { day: DAY_NAME[String(s.day)] ?? String(s.day ?? ""), time });
  if (s.frequency === "monthly") return tr("毎月 {day} 日 {time}", { day: String(s.day ?? ""), time });
  return s.days?.length ? `${joinWeekdays(WEEKDAYS.filter((d) => s.days!.includes(d)).map((d) => DAY_NAME[d]))} ${time}` : tr("毎日 {time}", { time });
}

interface TimedNoticesProps {
  owner: string;
  repo: string;
  schedules: NotificationSchedule[];
  local: boolean;
  onSave: (schedules: NotificationSchedule[]) => Promise<void>;
}

export function TimedNotices({ owner, repo, schedules, local, onSave }: TimedNoticesProps) {
  // 編集している通知（original が null なら、新しく作っている）
  const [editing, setEditing] = useState<{ original: NotificationSchedule | null } | null>(null);
  const [busy, setBusy] = useState(false);
  const place = { discord: "Discord", os: local ? tr("この PC") : tr("みんなの PC") };

  const save = async (all: NotificationSchedule[]) => {
    setBusy(true);
    try {
      await onSave(all);
      return true;
    } catch {
      return false; // 理由は、画面の知らせに出ている
    } finally {
      setBusy(false);
    }
  };
  const flip = (n: NotificationSchedule, on: boolean) => {
    const next = switched(n, on);
    // 元の送り先が分からない時は、選んでもらう
    if (next) void save(replaceIn(schedules, n, next));
    else setEditing({ original: n });
  };
  const form = editing && (
    <TimedNoticeForm key={editing.original?.name ?? ""} owner={owner} repo={repo} original={editing.original} place={place} busy={busy}
      first={editing.original ?? { name: "", schedule: { frequency: "daily", time: "09:00" }, type: "today_tasks", channels: [local ? "os" : "discord"] }}
      others={schedules.filter((n) => n !== editing.original && n.name !== editing.original?.name)}
      onSave={async (next) => { if (await save(replaceIn(schedules, editing.original, next))) setEditing(null); }}
      onClose={() => setEditing(null)} />
  );
  const phone = usePhone();
  const isEditing = (n: NotificationSchedule) => !!editing?.original && (n === editing.original || n.name === editing.original.name);

  return (
    <NoticeCard title={tr("決まった時刻の通知")} shared={!local}
      actions={<button type="button" className="btn-sm" disabled={busy} onClick={() => setEditing({ original: null })}>{tr("+ 追加")}</button>}>
      {editing && !editing.original && form}
      {schedules.map((n, i) => !phone && isEditing(n) ? <div key={i}>{form}</div> : (
        <div key={i} className={`tn-row${isOn(n) ? "" : " off"}`}>
          <button type="button" className="tn-main" onClick={() => setEditing({ original: n })}>
            <span className="tn-when">{whenText(n)}</span>
            <b>{n.name}</b>
            <span className="tn-kind">{KINDS.find((k) => k.key === n.type)?.label ?? n.type}</span>
            <span className="tn-to">{destinations(n).map((c) => <span key={c} className={`tn-place ${c}`}>{place[c as keyof typeof place] ?? c}</span>)}</span>
          </button>
          <Switch on={isOn(n)} label={n.name} disabled={busy} onChange={(on) => flip(n, on)} />
        </div>
      ))}
      {phone && editing?.original && form}
      {schedules.length === 0 && !editing && <p className="settings-hint--subtle">{tr("まだありません")}</p>}
    </NoticeCard>
  );
}

interface TimedNoticeFormProps {
  owner: string;
  repo: string;
  original: NotificationSchedule | null;
  first: NotificationSchedule;
  others: NotificationSchedule[];
  place: Record<"discord" | "os", string>;
  busy: boolean;
  /** null なら、この通知を外す */
  onSave: (next: NotificationSchedule | null) => Promise<void>;
  onClose: () => void;
}

function TimedNoticeForm({ owner, repo, original, first, others, place, busy, onSave, onClose }: TimedNoticeFormProps) {
  const phone = usePhone();
  const [draft, setDraft] = useState(first);
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState<string | null>(null);
  const change = (next: NotificationSchedule) => { setDraft(next); setSent(null); };
  const problem = problemOf(draft, others);
  const { schedule } = draft;
  const to = destinations(draft);

  const sendNow = async () => {
    setSending(true);
    setSent(null);
    try {
      setSent(await invoke<string>("send_notice_now", { owner, repo, schedule: JSON.stringify(cleaned(draft)) }));
    } catch (e) {
      setSent(tr("⚠️ 送れませんでした: {why}", { why: String(e) }));
    } finally {
      setSending(false);
    }
  };

  const row = (label: string, body: ReactNode) => (
    <div className="nc-row">
      <b>{label}</b>
      <div className="tn-field">{body}</div>
    </div>
  );
  const chip = (key: string, on: boolean, label: string, onClick: () => void, title?: string) => (
    <button key={key} type="button" className={`nc-chip${on ? " on" : ""}`} aria-pressed={on} title={title} onClick={onClick}>{label}</button>
  );
  const fields = (
    <>
      {row(tr("名前"), <input className="input-full" value={draft.name} aria-label={tr("名前")} placeholder={tr("朝の確認")} autoFocus={!original} onChange={(e) => change({ ...draft, name: e.target.value })} />)}
      {row(tr("時刻"), (
        <>
          <input type="time" className="tn-time" value={schedule.time} aria-label={tr("時刻")} onChange={(e) => change({ ...draft, schedule: { ...schedule, time: e.target.value } })} />
          <Seg label={tr("くり返し")} value={schedule.frequency} items={EVERY} onChange={(f) => change(withFrequency(draft, f))} />
          {schedule.frequency === "daily" && <span className="nc-chips">{WEEKDAYS.map((d) => chip(d, daysOf(draft).includes(d), DAY_NAME[d], () => change(toggleDay(draft, d))))}</span>}
          {schedule.frequency === "weekly" && <span className="nc-chips">{WEEKDAYS.map((d) => chip(d, schedule.day === d, DAY_NAME[d], () => change({ ...draft, schedule: { ...schedule, day: d } })))}</span>}
          {schedule.frequency === "monthly" && (
            <select className="select-sm" value={String(schedule.day ?? 1)} aria-label={tr("日にち")} onChange={(e) => change({ ...draft, schedule: { ...schedule, day: Number(e.target.value) } })}>
              {Array.from({ length: 31 }, (_, i) => <option key={i} value={i + 1}>{tr("{n} 日", { n: i + 1 })}</option>)}
            </select>
          )}
        </>
      ))}
      {row(tr("中身"), (
        <>
          <span className="tn-kinds"><Seg label={tr("中身")} value={draft.type} items={KINDS} onChange={(type) => change({ ...draft, type })} /></span>
          {draft.type === "custom" && <textarea className="input-full" rows={2} maxLength={1000} value={draft.message ?? ""} aria-label={tr("送る文")} placeholder={tr("送る文")} onChange={(e) => change({ ...draft, message: e.target.value })} />}
        </>
      ))}
      {row(tr("送り先"), (
        <span className="nc-chips">
          {(["discord", "os"] as const).map((c) => chip(c, to.includes(c), place[c], () => change(withDestinations(draft, to.includes(c) ? to.filter((x) => x !== c) : [...to, c], isOn(first))),
            c === "discord" ? tr("チームで 1 回だけ送ります") : undefined))}
        </span>
      ))}
      {problem && PROBLEM[problem] && <p className="tn-note">{PROBLEM[problem]}</p>}
      {sent && <p className="tn-note" role="status">{sent}</p>}
    </>
  );
  const saveButton = <button type="button" className={phone ? "m-go" : "btn-primary"} disabled={busy || !!problem} onClick={() => void onSave(cleaned(draft))}>{busy ? tr("保存中...") : tr("保存")}</button>;
  const tryButton = <button type="button" className="btn-sm" disabled={sending || !!problem} onClick={() => void sendNow()}>{sending ? tr("送っています…") : tr("今すぐ送ってみる")}</button>;
  const removeButton = original && <button type="button" className="btn-sm tn-remove" disabled={busy} onClick={() => void onSave(null)}>{tr("削除")}</button>;

  if (phone) {
    return (
      <MobileSheet open title={original ? original.name : tr("通知を追加")} onClose={onClose}
        footer={<><button type="button" className="m-sub" onClick={onClose}>{tr("やめる")}</button>{saveButton}</>}>
        <div className="tn-form">{fields}<div className="tn-buttons">{tryButton}{removeButton}</div></div>
      </MobileSheet>
    );
  }
  return (
    <div className="tn-form tn-form--open">
      {fields}
      <div className="tn-buttons">{saveButton}{tryButton}<button type="button" className="btn-sm" onClick={onClose}>{tr("やめる")}</button>{removeButton}</div>
    </div>
  );
}
