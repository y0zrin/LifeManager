import { describe, expect, it } from "vitest";
import { isMuted, isQuiet, NOTICE_SWITCHES, noticeFromTodo, noticeGroups, planNotices } from "./notices";

// UT-100: ローカルのプロジェクトの通知では、起きない知らせの絞り込みを出さない（7-7 #419）
describe("担当のタスクへのコメント", () => {
  const todo = { key: "comment:c1", icon: "💬", tone: "" as const, parts: ["ken が、担当の #11 にコメントしました"], detail: "ここはどうする？", at: null, target: { kind: "issue" as const, number: 11 }, order: 6 };

  it("コメントの種類で知らせ、自分の番 で絞り込める", () => {
    const n = noticeFromTodo(todo, "a/b");
    expect([n.kind, n.key, n.body]).toEqual(["comment", "comment:c1", "ここはどうする？"]);
    expect(noticeGroups(false).find((g) => g.key === "mine")?.kinds).toContain("comment");
  });

  it("同じコメントは 1 回だけ知らせる。新しいコメントはまた知らせる", () => {
    const { fresh, store } = planNotices([todo], [], true);
    expect(fresh).toHaveLength(1);
    expect(planNotices([todo], store!, true).fresh).toHaveLength(0);
    expect(planNotices([{ ...todo, key: "comment:c2" }], store!, true).fresh).toHaveLength(1);
  });
});

describe("noticeGroups", () => {
  it("GitHub のプロジェクトでは、全部の組を出す", () => {
    expect(noticeGroups(false).map((g) => g.key)).toEqual(["all", "help", "mine", "review", "fail", "done"]);
  });

  it("ローカルのプロジェクトでは、助けて・レビュー・失敗を外す", () => {
    expect(noticeGroups(true).map((g) => g.key)).toEqual(["all", "mine", "done"]);
  });

  it("ローカルで残す組は、期限と達成の知らせを拾う", () => {
    const kinds = noticeGroups(true).flatMap((g) => g.kinds ?? []);
    expect(kinds).toContain("due");
    expect(kinds).toContain("milestone");
  });
});

describe("自分への通知の設定（#588）", () => {
  const at = (h: number, m = 0) => new Date(2026, 11, 25, h, m);

  it("止めた種類の通知は出さない", () => {
    expect(isMuted("helped", ["help"])).toBe(true);
    expect(isMuted("run", ["fail"])).toBe(true);
    expect(isMuted("due", ["fail", "help"])).toBe(false);
    // 起動した時のまとめは、種類で止めない
    expect(isMuted("summary", NOTICE_SWITCHES.map((s) => s.key))).toBe(false);
  });

  it("引き継ぎは「担当」の通知にする", () => {
    const todo = { key: "handover:9", icon: "🤝", tone: "" as const, parts: [], at: null, target: { kind: "issue" as const, number: 1 }, order: 0 };
    expect(noticeFromTodo(todo, "o/r").kind).toBe("assigned");
  });

  it("窓を出さない時間は、日をまたげる", () => {
    const night = { on: true, from: "22:00", to: "08:00" };
    expect([at(21, 59), at(22), at(3), at(7, 59), at(8)].map((t) => isQuiet(night, t))).toEqual([false, true, true, true, false]);
    const noon = { on: true, from: "09:00", to: "12:30" };
    expect([at(8), at(9), at(12, 29), at(12, 30)].map((t) => isQuiet(noon, t))).toEqual([false, true, true, false]);
    expect(isQuiet({ ...night, on: false }, at(23))).toBe(false);
    expect(isQuiet({ on: true, from: "10:00", to: "10:00" }, at(3))).toBe(true);
  });
});
