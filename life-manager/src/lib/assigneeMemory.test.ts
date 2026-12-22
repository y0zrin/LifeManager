// UT-117（1.1 単体テスト仕様書）: タスク一覧の担当者の絞り込みを、アプリを閉じるまで覚える（7-24）
import { beforeEach, describe, expect, it } from "vitest";
import { followAssignee, forgetAssignees, rememberAssignee, startAssignee } from "./assigneeMemory";

describe("担当者の絞り込みの記憶", () => {
  beforeEach(() => {
    forgetAssignees();
  });

  it("選んでいなければ自分から。外したら、開き直しても外れたまま", () => {
    expect(startAssignee("a/b", "hana")).toBe("hana");
    rememberAssignee("a/b", "", "hana");
    expect(startAssignee("a/b", "hana")).toBe("");
  });

  it("プロジェクトごとに覚える", () => {
    rememberAssignee("a/b", "taro", "hana");
    expect(startAssignee("a/b", "hana")).toBe("taro");
    expect(startAssignee("a/c", "hana")).toBe("hana");
  });

  it("自分を選んだら、名前が変わっても自分", () => {
    rememberAssignee("a/b", "hana", "hana");
    expect(startAssignee("a/b", "花子")).toBe("花子");
  });

  it("「だれでも」を選んでいたら、名前を読み終えても自分に戻さない。選んでいなければ自分にする", () => {
    expect(followAssignee("a/b", "", "", "hana")).toBe("hana");
    rememberAssignee("a/b", "", "hana");
    expect(followAssignee("a/b", "", "", "hana")).toBe("");
    expect(followAssignee("a/b", "taro", "", "hana")).toBe("taro");
  });
});
