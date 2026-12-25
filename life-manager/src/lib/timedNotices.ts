// 決まった時刻の通知（#590）の設定。オフは、送り先を空にして、元の送り先を paused に残す。
// 前のバージョンのアプリは paused を知らないが、送り先が空なので、オフのまま動く（コマンドの cli/table/config.rs の switched と同じ形）
import type { NotificationSchedule } from "./types";

export const WEEKDAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

export const isOn = (n: NotificationSchedule) => n.channels.length > 0;

/** 送り先（オフの間は、元の送り先） */
export const destinations = (n: NotificationSchedule): string[] => (isOn(n) ? n.channels : (n.paused ?? []));

/** オンとオフを替えたもの。送り先が分からなくてオンにできなければ null */
export function switched(n: NotificationSchedule, on: boolean): NotificationSchedule | null {
  if (on === isOn(n)) return n;
  if (on && !n.paused?.length) return null;
  return withDestinations(n, destinations(n), on);
}

/** 送り先を変えたもの（オフの間に変えても、オフのまま） */
export function withDestinations(n: NotificationSchedule, to: string[], on = isOn(n)): NotificationSchedule {
  const { paused: _, ...rest } = n;
  return on ? { ...rest, channels: to } : { ...rest, channels: [], paused: to };
}

/** 毎日の通知を出す曜日（決めていなければ全部） */
export const daysOf = (n: NotificationSchedule): string[] => (n.schedule.days?.length ? n.schedule.days : WEEKDAYS);

/** 曜日を 1 つ付け外ししたもの。全部なら決めない形に戻す。最後の 1 つは外せない */
export function toggleDay(n: NotificationSchedule, day: string): NotificationSchedule {
  const now = daysOf(n);
  const next = WEEKDAYS.filter((d) => (d === day ? !now.includes(d) : now.includes(d)));
  if (next.length === 0) return n;
  const { days: _, ...schedule } = n.schedule;
  return { ...n, schedule: next.length === WEEKDAYS.length ? schedule : { ...schedule, days: next } };
}

/** 毎日・毎週・毎月を選び直したもの */
export function withFrequency(n: NotificationSchedule, frequency: string): NotificationSchedule {
  if (n.schedule.frequency === frequency) return n;
  const { days: _d, day: _, ...rest } = n.schedule;
  const day = frequency === "weekly" ? { day: "mon" } : frequency === "monthly" ? { day: 1 } : {};
  return { ...n, schedule: { ...rest, frequency, ...day } };
}

/** 一覧の中の original を next に替える。編集している間に読み直されていたら、名前で探す。next が null なら外す */
export function replaceIn(all: NotificationSchedule[], original: NotificationSchedule | null, next: NotificationSchedule | null): NotificationSchedule[] {
  const at = all.indexOf(original!) >= 0 ? all.indexOf(original!) : all.findIndex((n) => n.name === original?.name);
  if (at < 0) return next ? [...all, next] : all;
  return next ? all.map((n, i) => (i === at ? next : n)) : all.filter((_, i) => i !== at);
}

/** 保存できない理由（なければ null）。名前は、1 回だけ送るための目印にも使うので、重ねない */
export function problemOf(n: NotificationSchedule, others: NotificationSchedule[]): "name" | "same" | "time" | "message" | "to" | null {
  if (!n.name.trim()) return "name";
  if (others.some((o) => o.name === n.name.trim())) return "same";
  if (!n.schedule.time) return "time";
  if (n.type === "custom" && !n.message?.trim()) return "message";
  if (destinations(n).length === 0) return "to";
  return null;
}

/** 保存する形（前後の空白と、使わない文を除く） */
export function cleaned(n: NotificationSchedule): NotificationSchedule {
  const { message, ...rest } = n;
  return { ...rest, name: n.name.trim(), ...(n.type === "custom" && message ? { message: message.trim() } : {}) };
}
