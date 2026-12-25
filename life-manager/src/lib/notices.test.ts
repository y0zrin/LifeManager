import { describe, expect, it } from "vitest";
import { noticeFromTodo, noticeGroups, planNotices } from "./notices";

// UT-100: ローカルのプロジェクトのおしらせでは、起きない知らせの絞り込みを出さない（7-7 #419）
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
