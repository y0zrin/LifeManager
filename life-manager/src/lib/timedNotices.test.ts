import { describe, expect, it } from "vitest";
import { cleaned, daysOf, destinations, isOn, problemOf, replaceIn, switched, toggleDay, WEEKDAYS, withDestinations, withFrequency } from "./timedNotices";
import type { NotificationSchedule } from "./types";

const morning: NotificationSchedule = { name: "朝の確認", schedule: { frequency: "daily", time: "09:00" }, type: "today_tasks", channels: ["discord"] };

describe("決まった時刻の通知（#590）", () => {
  it("オフにしても、送り先と設定が残る", () => {
    const off = switched(morning, false)!;
    expect([isOn(off), off.channels, off.paused, destinations(off)]).toEqual([false, [], ["discord"], ["discord"]]);
    expect(switched(off, true)).toEqual(morning);
    expect(switched(morning, true)).toBe(morning);
  });

  it("オフの間に送り先を変えても、オフのまま", () => {
    const off = withDestinations(switched(morning, false)!, ["discord", "os"]);
    expect([isOn(off), destinations(off)]).toEqual([false, ["discord", "os"]]);
    expect(switched(off, true)?.channels).toEqual(["discord", "os"]);
  });

  it("前のバージョンが元の送り先を消した物は、すぐにはオンにできない", () => {
    expect(switched({ ...morning, channels: [] }, true)).toBeNull();
  });

  it("曜日の付け外し", () => {
    expect(daysOf(morning)).toEqual(WEEKDAYS);
    const noSunday = toggleDay(morning, "sun");
    expect(noSunday.schedule.days).toEqual(["mon", "tue", "wed", "thu", "fri", "sat"]);
    expect(toggleDay(noSunday, "sun")).toEqual(morning);
    const friday = { ...morning, schedule: { ...morning.schedule, days: ["fri"] } };
    expect(toggleDay(friday, "fri")).toBe(friday);
  });

  it("毎週・毎月に変えると、前の曜日を残さない", () => {
    const weekly = withFrequency(toggleDay(morning, "sun"), "weekly");
    expect(weekly.schedule).toEqual({ frequency: "weekly", time: "09:00", day: "mon" });
    expect(withFrequency(weekly, "monthly").schedule).toEqual({ frequency: "monthly", time: "09:00", day: 1 });
    expect(withFrequency(weekly, "daily").schedule).toEqual({ frequency: "daily", time: "09:00" });
  });

  it("編集している間に一覧が読み直されても、同じ通知を直す", () => {
    const other = { ...morning, name: "週のまとめ" };
    const next = { ...morning, type: "overdue" };
    const reloaded = [structuredClone(other), structuredClone(morning)];
    expect(replaceIn(reloaded, morning, next)).toEqual([other, next]);
    expect(replaceIn([other], morning, next)).toEqual([other, next]);
    expect(replaceIn(reloaded, null, { ...next, name: "新" })).toHaveLength(3);
    expect(replaceIn(reloaded, other, null)).toEqual([morning]);
    expect(replaceIn([other], morning, null)).toEqual([other]);
  });

  it("保存できない理由", () => {
    const of = (patch: Partial<NotificationSchedule>) => problemOf({ ...morning, ...patch }, [{ ...morning, name: "週のまとめ" }]);
    expect([of({}), of({ name: " " }), of({ name: "週のまとめ " }), of({ type: "custom", message: " " }), of({ channels: [] }), of({ channels: [], paused: ["os"] })]).toEqual([null, "name", "same", "message", "to", null]);
    expect(cleaned({ ...morning, name: " 朝 ", message: "使わない" })).toEqual({ ...morning, name: "朝" });
  });
});
