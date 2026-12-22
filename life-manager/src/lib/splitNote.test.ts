// UT-65（1.1 単体テスト仕様書）: 見出しのかっこの中を分ける（#313）
import { describe, expect, it } from "vitest";
import { plainText, slotText, splitNote, unparen, withoutSlot } from "./splitNote";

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

// UT-66（1.1 単体テスト仕様書）: trx の文から説明の所だけを取り出す・除く（#318）
describe("slotText", () => {
  it("<n>…</n> の中を、印を外して返す", () => {
    expect(slotText("<0>ラベル</0><1>Sourcetree と同じ</1>", 1)).toBe("Sourcetree と同じ");
    expect(slotText("<0>Label</0><1>Same as <2>Sourcetree</2></1>", 1)).toBe("Same as Sourcetree");
    expect(slotText("送った招待 <0>まだ受けていない（7 日で切れます）</0>", 0)).toBe("まだ受けていない（7 日で切れます）");
  });

  it("<n> がない・中が空のときは null", () => {
    expect(slotText("<0>ラベル</0>", 1)).toBeNull();
    expect(slotText("<0>ラベル</0><1> </1>", 1)).toBeNull();
    expect(slotText("印のない文", 0)).toBeNull();
  });
});

describe("withoutSlot", () => {
  it("<n>…</n> を除いた残りを返す（前後の空白は残さない）", () => {
    expect(withoutSlot("送った招待 <0>まだ受けていない</0>", 0)).toBe("送った招待");
    expect(withoutSlot("<0>Members</0> who can use it", 0)).toBe("who can use it");
    expect(withoutSlot("<0>ラベル</0><1>説明</1>", 1)).toBe("ラベル");
  });

  it("<n> がなければ、印を外しただけの文", () => {
    expect(withoutSlot("<0>a</0>b", 1)).toBe("ab");
  });
});

describe("unparen", () => {
  it("全体を囲むかっこだけを外す", () => {
    expect(unparen("（プロジェクトごとに個別設定）")).toBe("プロジェクトごとに個別設定");
    expect(unparen(" (per project) ")).toBe("per project");
    expect(unparen("見積もりのある 8 件の合計（ポイント）")).toBe("見積もりのある 8 件の合計（ポイント）");
  });

  it("途中のかっこは残す。最初のかっこが途中で閉じる文は、全体を囲んでいないのでそのまま（#347）", () => {
    expect(unparen("（A（B）C）")).toBe("A（B）C");
    expect(unparen("（A）と（B）")).toBe("（A）と（B）");
    expect(unparen("(a) and (b)")).toBe("(a) and (b)");
    expect(unparen("（閉じていない")).toBe("（閉じていない");
    expect(unparen("（）")).toBe("");
  });
});
