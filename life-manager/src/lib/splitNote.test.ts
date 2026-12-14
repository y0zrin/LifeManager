// UT-65（1.1 単体テスト仕様書）: 見出しのかっこの中を分ける（#313）
import { describe, expect, it } from "vitest";
import { plainText, splitNote } from "./splitNote";

describe("splitNote", () => {
  it("末尾の全角のかっこの中を分ける", () => {
    expect(splitNote("状態ごと（件数）")).toEqual({ head: "状態ごと", note: "件数" });
    expect(splitNote("サイクルタイム（「進行中」にしてから閉じるまで）")).toEqual({ head: "サイクルタイム", note: "「進行中」にしてから閉じるまで" });
  });

  it("英語の半角のかっこも分ける（前の空白は見出しに残さない）", () => {
    expect(splitNote("By status (count)")).toEqual({ head: "By status", note: "count" });
    expect(splitNote('Cycle time (from "In progress" to closed)')).toEqual({ head: "Cycle time", note: 'from "In progress" to closed' });
  });

  it("かっこが 2 つあるときは、末尾のものだけを分ける", () => {
    expect(splitNote("A（B）と C（D）")).toEqual({ head: "A（B）と C", note: "D" });
  });

  it("かっこがない・かっこだけ・末尾でないときは分けない", () => {
    expect(splitNote("メンバーの今")).toEqual({ head: "メンバーの今", note: null });
    expect(splitNote("（件数）")).toEqual({ head: "（件数）", note: null });
    expect(splitNote("期限（3 日）を過ぎた")).toEqual({ head: "期限（3 日）を過ぎた", note: null });
  });
});

describe("plainText", () => {
  it("trx の印を外す", () => {
    expect(plainText("目安: <0>21pt</0>（最近 3 個の平均）")).toBe("目安: 21pt（最近 3 個の平均）");
    expect(plainText("<0>a</0><1>b</1><12>c</12>")).toBe("abc");
  });
});
