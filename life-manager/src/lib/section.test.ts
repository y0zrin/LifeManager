// UT-114（1.1 単体テスト仕様書）: 一覧のまとまりの見出し（7-27）
import { describe, expect, it } from "vitest";
import { groupHeading } from "./section";

describe("groupHeading", () => {
  it("セクションは値だけ（カードの札と同じ。前の「分野:」も）", () => {
    expect(groupHeading("セクション:デザイナー")).toBe("デザイナー");
    expect(groupHeading("分野:仕事")).toBe("仕事");
  });

  it("状態・優先・担当・「〜なし」は、今までの形のまま", () => {
    for (const title of ["状態:進行中", "優先:高", "担当:someone", "セクションなし", "完了", ""]) {
      expect(groupHeading(title)).toBe(title);
    }
  });
});
