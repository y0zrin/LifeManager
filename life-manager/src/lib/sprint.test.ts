import { describe, expect, it } from "vitest";
import type { TimelineEvent } from "./types";
import { cycleDays, sprintRange, startedAt } from "./sprint";

// UT-115（7-26 #459）: 閉じるときに状態を外しても、サイクルタイムは「進行中」を最初に付けた時刻から数える
describe("startedAt", () => {
  it("最初に付けた時刻。閉じるときに外したことは見ない", () => {
    const at = (event: string, day: number, name = "状態:進行中") => ({ event, label: { name, color: "" }, created_at: `2026-12-${day}T03:00:00Z` }) as unknown as TimelineEvent;
    const events = [at("labeled", 10, "状態:未着手"), at("labeled", 12), at("unlabeled", 15), at("closed", 15), at("labeled", 16)];
    expect(startedAt(events)).toBe("2026-12-12T03:00:00Z");
    expect(cycleDays("2026-12-15T03:00:00Z", startedAt(events)!)).toBe(3);
    expect(startedAt([at("closed", 15)])).toBeNull();
  });
});

// UT-98（6-30 #411）
describe("sprintRange", () => {
  it("開始日を書いていなければ、作った日から期限まで", () => {
    expect(sprintRange({ description: "", due_on: "2026-12-10T12:00:00Z", created_at: "2026-12-01T03:00:00Z" })).toEqual({
      start: "2026-12-01",
      written: false,
      end: "2026-12-10",
      days: 10,
    });
  });

  it("作った日が期限より後なら、始まりは分からないもの（「〜12/10」）にする", () => {
    expect(sprintRange({ description: "", due_on: "2026-12-10T12:00:00Z", created_at: "2026-12-17T03:00:00Z" })).toEqual({
      start: null,
      written: false,
      end: "2026-12-10",
      days: null,
    });
  });

  it("開始日を書いてあれば、作った日が期限より後でもその日から", () => {
    expect(sprintRange({ description: "前の分\n開始: 2026-12-01", due_on: "2026-12-10T12:00:00Z", created_at: "2026-12-17T03:00:00Z" })).toEqual({
      start: "2026-12-01",
      written: true,
      end: "2026-12-10",
      days: 10,
    });
  });
});
