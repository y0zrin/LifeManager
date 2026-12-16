// UT-83（1.1 単体テスト仕様書）: 作る欄のラベルの初めの値（6-6 #360）
import { describe, expect, it } from "vitest";
import { BUILTIN_TEMPLATES, newIssueLabels } from "./issueTemplates";

describe("newIssueLabels（6-6 #360）", () => {
  it("種別:イシュー と 状態:未整理。テンプレート「やること」と同じ", () => {
    expect(newIssueLabels()).toEqual(["種別:イシュー", "状態:未整理"]);
    expect(BUILTIN_TEMPLATES.find((t) => t.file === "task.md")?.labels).toEqual(newIssueLabels());
  });
  it("呼ぶたびに新しい配列を返す（作る欄で選び直しても、次の初めの値は変わらない）", () => {
    const first = newIssueLabels();
    first.push("優先:高");
    expect(newIssueLabels()).toEqual(["種別:イシュー", "状態:未整理"]);
  });
});
