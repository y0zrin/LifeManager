import { describe, expect, it } from "vitest";
import { noticeGroups } from "./notices";

// UT-100: ローカルのプロジェクトのおしらせでは、起きない知らせの絞り込みを出さない（7-7 #419）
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
