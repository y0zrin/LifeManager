import { describe, expect, it } from "vitest";
import { sprintRange } from "./sprint";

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
