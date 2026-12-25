import { describe, expect, it } from "vitest";
import { canComeLater, groupNotices, isMuted, isQuiet, NOTICE_SWITCHES, noticeAction, noticeFromTodo, noticeGroups, noticeLine, planNotices, summaryNotice } from "./notices";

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

describe("操作した人の顔と、通知のボタン（#591）", () => {
  const ref = { kind: "issue" as const, number: 12, title: "敵の AI を作る" };
  const todo = (key: string, more: object = {}) => ({ key, icon: "💬", tone: "" as const, parts: [ref, " の文"], at: "2026-12-25T04:39:00Z", target: { kind: "issue" as const, number: 12 }, order: 6, ...more });

  it("操作した人がいれば、短い題・顔・どのタスクかに分ける", () => {
    const n = noticeFromTodo(todo("comment:c1", { who: ["ken"], detail: "5m でどう？\n2 行目" }), "o/r", (login) => `https://example.com/${login}.png`);
    expect([n.title, n.who, n.avatar]).toEqual(["ken がコメントしました", "ken", "https://example.com/ken.png"]);
    expect(n.ref).toContain("#12 敵の AI を作る");
    expect(noticeLine(n)).toBe("ken: 5m でどう？");
  });

  it("承認した人が何人かいれば、名前を並べる", () => {
    expect(noticeFromTodo(todo("approved:12:x", { who: ["ken", "hana"] }), "o/r").title).toBe("ken、hana が承認しました");
  });

  it("人のいない通知（期限など）は、今までの題のまま", () => {
    const n = noticeFromTodo(todo("due:12:2026-12-25:today"), "o/r");
    expect(n.who).toBeUndefined();
    expect(n.title).toContain("の文");
  });

  it("ボタンは、コメントは返事、レビューはレビュー、🆘 は答える。ほかは開くだけ", () => {
    const act = (key: string) => noticeAction(noticeFromTodo(todo(key, { who: ["ken"] }), "o/r"));
    expect(["comment:1", "mention:1", "review:1:x", "help:1", "assigned:1", "due:1:x:today"].map(act)).toEqual(["返事を書く", "返事を書く", "レビューする", "答える", null, null]);
  });

  it("起動した時のまとめは、1 時間後に出せない", () => {
    expect(canComeLater(noticeFromTodo(todo("comment:1"), "o/r"))).toBe(true);
    expect(canComeLater(summaryNotice(3, 2, "o/r"))).toBe(false);
  });

  it("りれきでは、同じタスクの通知を、いちばん新しい所にまとめる", () => {
    const n = (key: string, number: number) => noticeFromTodo({ ...todo(key), target: { kind: "issue" as const, number } }, "o/r");
    const groups = groupNotices([n("comment:3", 12), n("comment:2", 14), n("assigned:1", 12), summaryNotice(3, 2, "o/r")]);
    expect(groups.map((g) => g.items.map((x) => x.key))).toEqual([["comment:3", "assigned:1"], ["comment:2"], [expect.any(String)]]);
  });
});
