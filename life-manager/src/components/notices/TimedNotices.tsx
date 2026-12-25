/** 設定 → 通知 の「決まった時刻の通知」（#588 で SettingsView から分けた） */
import { useState } from "react";
import { joinWeekdays, tr, trx, weekdayName } from "../../lib/i18n";
import type { NotificationSchedule, RoutineSchedule } from "../../lib/types";
import { NoticeCard } from "./NoticeCard";

const weekdays = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const weekdayLabels: Record<string, string> = {
  mon: weekdayName(1), tue: weekdayName(2), wed: weekdayName(3), thu: weekdayName(4), fri: weekdayName(5), sat: weekdayName(6), sun: weekdayName(0),
};
const notifyTypes: Record<string, string> = {
  today_tasks: tr("今日のタスク一覧"),
  overdue: tr("期限超過チェック"),
  summary: tr("全体サマリー"),
  custom: tr("カスタムメッセージ"),
};

interface TimedNoticesProps {
  schedules: NotificationSchedule[];
  local: boolean;
  onSave: (schedules: NotificationSchedule[]) => Promise<void>;
}

export function TimedNotices({ schedules, local, onSave }: TimedNoticesProps) {
  const [showNotifForm, setShowNotifForm] = useState(false);
  const [notifSaving, setNotifSaving] = useState(false);
  const [notifName, setNotifName] = useState("");
  const [notifTime, setNotifTime] = useState("09:00");
  const [notifFrequency, setNotifFrequency] = useState("daily");
  const [notifDays, setNotifDays] = useState<string[]>([]);
  const [notifDay, setNotifDay] = useState("");
  const [notifType, setNotifType] = useState("today_tasks");
  const [notifMessage, setNotifMessage] = useState("");
  const [notifChannels, setNotifChannels] = useState<string[]>(["os"]);

  async function handleAddNotif() {
    const schedule: RoutineSchedule = {
      frequency: notifFrequency,
      time: notifTime,
      ...(notifFrequency === "daily" && notifDays.length > 0 ? { days: notifDays } : {}),
      ...(notifFrequency === "weekly" ? { day: notifDay } : {}),
      ...(notifFrequency === "monthly" ? { day: parseInt(notifDay) } : {}),
    };
    const newNotif: NotificationSchedule = {
      name: notifName,
      schedule,
      type: notifType,
      ...(notifType === "custom" && notifMessage ? { message: notifMessage } : {}),
      channels: [...notifChannels],
    };
    setNotifSaving(true);
    try {
      await onSave([...schedules, newNotif]);
      setNotifName(""); setNotifTime("09:00"); setNotifFrequency("daily");
      setNotifDays([]); setNotifDay(""); setNotifType("today_tasks");
      setNotifMessage(""); setNotifChannels(["os"]); setShowNotifForm(false);
    } finally {
      setNotifSaving(false);
    }
  }

  async function handleDeleteNotif(index: number) {
    setNotifSaving(true);
    try {
      await onSave(schedules.filter((_, i) => i !== index));
    } finally {
      setNotifSaving(false);
    }
  }

  return (
    <NoticeCard
      title={tr("決まった時刻の通知")}
      shared={!local}
      actions={<button type="button" onClick={() => setShowNotifForm(!showNotifForm)} className="btn-sm">{showNotifForm ? "×" : tr("+ 追加")}</button>}
    >
      {showNotifForm && (
        <div className="settings-form-inner">
          <input value={notifName} onChange={(e) => setNotifName(e.target.value)}
            placeholder={tr("通知名（例: 朝のタスク確認）")} className="input-full" />
          <div className="flex-row flex-wrap" style={{ gap: "6px" }}>
            <select value={notifFrequency} onChange={(e) => setNotifFrequency(e.target.value)} className="select-sm">
              <option value="daily">{tr("毎日")}</option>
              <option value="weekly">{tr("毎週")}</option>
              <option value="monthly">{tr("毎月")}</option>
            </select>
            <input type="time" value={notifTime} onChange={(e) => setNotifTime(e.target.value)}
              className="input-full" style={{ maxWidth: "120px" }} />
          </div>
          {notifFrequency === "daily" && (
            <div className="flex-row flex-wrap gap-xs">
              {weekdays.map((wd) => (
                <label key={wd} style={{ fontSize: "var(--font-sm)", display: "flex", alignItems: "center", gap: "2px" }}>
                  <input type="checkbox" checked={notifDays.includes(wd)}
                    onChange={(e) => {
                      if (e.target.checked) setNotifDays([...notifDays, wd]);
                      else setNotifDays(notifDays.filter((d) => d !== wd));
                    }}
                  />
                  {weekdayLabels[wd]}
                </label>
              ))}
              <span className="settings-hint--subtle">{tr("（未選択＝毎日）")}</span>
            </div>
          )}
          {notifFrequency === "weekly" && (
            <select value={notifDay} onChange={(e) => setNotifDay(e.target.value)} className="select-sm">
              <option value="">{tr("曜日を選択...")}</option>
              {weekdays.map((wd) => (
                <option key={wd} value={wd}>{trx("{weekdayLabels}曜日", { weekdayLabels: weekdayLabels[wd] })}</option>
              ))}
            </select>
          )}
          {notifFrequency === "monthly" && (
            <input type="number" value={notifDay} onChange={(e) => setNotifDay(e.target.value)}
              placeholder={tr("日（1-31）")} className="input-full" style={{ maxWidth: "120px" }} min="1" max="31" />
          )}
          <select value={notifType} onChange={(e) => setNotifType(e.target.value)} className="select-sm">
            {Object.entries(notifyTypes).map(([k, v]) => (
              <option key={k} value={k}>{v}</option>
            ))}
          </select>
          {notifType === "custom" && (
            <input value={notifMessage} onChange={(e) => setNotifMessage(e.target.value)}
              placeholder={tr("通知メッセージ")} className="input-full" />
          )}
          <div className="flex-row">
            <span style={{ fontSize: "var(--font-sm)", color: "var(--text-muted)" }}>{tr("通知先:")}</span>
            <label style={{ fontSize: "var(--font-sm)", display: "flex", alignItems: "center", gap: "2px" }}>
              <input type="checkbox" checked={notifChannels.includes("os")}
                onChange={(e) => {
                  if (e.target.checked) setNotifChannels([...notifChannels, "os"]);
                  else setNotifChannels(notifChannels.filter((c) => c !== "os"));
                }} />
              {tr("OS通知")}
            </label>
            <label style={{ fontSize: "var(--font-sm)", display: "flex", alignItems: "center", gap: "2px" }}>
              <input type="checkbox" checked={notifChannels.includes("discord")}
                onChange={(e) => {
                  if (e.target.checked) setNotifChannels([...notifChannels, "discord"]);
                  else setNotifChannels(notifChannels.filter((c) => c !== "discord"));
                }} />
              Discord
            </label>
          </div>
          <button onClick={handleAddNotif} className="btn-primary" style={{ alignSelf: "flex-start" }}
            disabled={!notifName || notifChannels.length === 0 || notifSaving}>
            {notifSaving ? tr("保存中...") : tr("追加")}
          </button>
        </div>
      )}

      {schedules.map((notif, index) => {
        const scheduleStr = notif.schedule.frequency === "daily"
          ? tr("毎日{v}", { v: notif.schedule.days ? ` (${joinWeekdays(notif.schedule.days.map((d) => weekdayLabels[d] || d))})` : "" })
          : notif.schedule.frequency === "weekly"
          ? tr("毎週{v}曜日", { v: weekdayLabels[String(notif.schedule.day)] || notif.schedule.day })
          : tr("毎月{day}日", { day: notif.schedule.day });
        return (
          <div key={index} className="settings-list-item" style={{ justifyContent: "space-between", marginBottom: "6px" }}>
            <div>
              <strong style={{ fontSize: "var(--font-md)" }}>{notif.name}</strong>
              <span style={{ color: "var(--text-muted)", fontSize: "var(--font-xs)", marginLeft: "var(--space-sm)" }}>
                {scheduleStr} {notif.schedule.time}
              </span>
              <span style={{ color: "var(--accent-blue)", fontSize: "var(--font-xs)", marginLeft: "var(--space-sm)" }}>
                {notifyTypes[notif.type] || notif.type}
              </span>
              <span style={{ color: "var(--text-faint)", fontSize: "var(--font-xs)", marginLeft: "6px" }}>
                [{notif.channels.join(", ")}]
              </span>
            </div>
            <button className="btn-sm" onClick={() => handleDeleteNotif(index)} disabled={notifSaving}
              style={{ color: "var(--accent-red)", fontSize: "var(--font-xs)" }}>{tr("削除")}</button>
          </div>
        );
      })}
      {schedules.length === 0 && !showNotifForm && (
        <p className="settings-hint--subtle">{tr("通知スケジュールが設定されていません")}</p>
      )}
    </NoticeCard>
  );
}
