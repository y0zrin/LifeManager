import { describe, expect, it } from "vitest";
import { closedAs, inProgressCount, memberDay } from "./journalMembers";
import type { GitHubIssue } from "./types";

/** この PC の時刻で、その日のある時刻（ISO） */
function at(date: string, hour: number): string {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(y, m - 1, d, hour, 30).toISOString();
}

function issue(n: number, o: Partial<GitHubIssue> & { who?: string[]; by?: string; memo?: boolean }): GitHubIssue {
  return {
    number: n,
    title: `課題${n}`,
    body: "",
    state: o.closed_at ? "closed" : "open",
    labels: o.memo ? [{ name: "種別:メモ", color: "ededed" }] : [],
    milestone: null,
    assignees: (o.who ?? []).map((login) => ({ login, avatar_url: "" })),
    comments: 0,
    created_at: o.created_at ?? at("2026-12-01", 9),
    updated_at: o.created_at ?? at("2026-12-01", 9),
    closed_at: o.closed_at ?? null,
    user: { login: o.by ?? "taro", avatar_url: "" },
  } as GitHubIssue;
}

// UT-72: その人が、その日に終えたタスクと作ったメモ（4-43 #340）
// UT-119（7-29 #462）
describe("closedAs", () => {
  it("重複・予定なしで閉じたものだけ、閉じ方を返す", () => {
    expect(closedAs({ state_reason: "duplicate" })).toBe("重複");
    expect(closedAs({ state_reason: "not_planned" })).toBe("予定なし");
    for (const state_reason of ["completed", "reopened", null, undefined]) expect(closedAs({ state_reason })).toBe("");
  });
});

describe("memberDay", () => {
  const closed = [
    issue(1, { who: ["hana"], closed_at: at("2026-12-16", 10) }),
    issue(2, { who: ["hana", "taro"], closed_at: at("2026-12-16", 23) }),
    issue(3, { who: ["hana"], closed_at: at("2026-12-15", 23) }),
    issue(4, { who: ["taro"], closed_at: at("2026-12-16", 0) }),
    issue(5, { who: ["hana"], closed_at: at("2026-12-16", 11), memo: true }),
  ];
  const open = [
    issue(6, { by: "hana", memo: true, created_at: at("2026-12-16", 8) }),
    issue(7, { by: "taro", memo: true, created_at: at("2026-12-16", 8) }),
    issue(8, { by: "hana", memo: true, created_at: at("2026-12-17", 0) }),
    issue(9, { by: "hana", created_at: at("2026-12-16", 8) }),
  ];

  it("担当にその人がいて、その日に閉じたタスクだけ（メモは除く）", () => {
    expect(memberDay(open, closed, "hana", "2026-12-16").done.map((i) => i.number)).toEqual([1, 2]);
  });

  it("担当が 2 人なら両方に出る", () => {
    expect(memberDay(open, closed, "taro", "2026-12-16").done.map((i) => i.number)).toEqual([2, 4]);
  });

  it("メモは、その人がその日に作ったものだけ", () => {
    expect(memberDay(open, closed, "hana", "2026-12-16").memos.map((i) => i.number)).toEqual([6]);
    expect(memberDay(open, closed, "taro", "2026-12-16").memos.map((i) => i.number)).toEqual([7]);
  });

  // 4-45 #345: ローカルのプロジェクト（人で絞らない）は、その日のもの全部
  it("人を決めなければ、その日に閉じたタスクと作ったメモの全部", () => {
    const day = memberDay(open, [...closed, issue(10, { closed_at: at("2026-12-16", 12) })], null, "2026-12-16");
    expect(day.done.map((i) => i.number)).toEqual([1, 2, 4, 10]);
    expect(day.memos.map((i) => i.number)).toEqual([6, 7]);
  });

  it("進行中の数は、開いていて 状態:進行中 のもの（人を決めれば、その人の担当だけ）", () => {
    const doing = (n: number, who: string[]) => ({ ...issue(n, { who }), labels: [{ name: "状態:進行中", color: "" }] }) as GitHubIssue;
    const list = [doing(11, ["hana"]), doing(12, ["taro"]), doing(13, []), issue(14, { who: ["hana"] })];
    expect(inProgressCount(list, "hana")).toBe(1);
    expect(inProgressCount(list, null)).toBe(3);
    const closedDoing = { ...issue(15, { who: ["hana"], closed_at: at("2026-12-16", 9) }), labels: [{ name: "状態:進行中", color: "" }] } as GitHubIssue;
    expect(inProgressCount([...list, closedDoing], "hana")).toBe(1);
    expect(inProgressCount([...list, closedDoing], null)).toBe(3);
  });
});
