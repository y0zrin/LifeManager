// UT-42（1.1 単体テスト仕様書）: 設定のラベルのタブの区分（#281）と、足した区分（#282）。UT-68: 足す区分の名前のたしかめ
import { describe, expect, it } from "vitest";
import { labelCategories, prefixOf, validateCategoryName } from "./labelCategory";

const label = (name: string) => ({ name, color: "cccccc", description: "" });

describe("labelCategories", () => {
  const labels = ["優先:高", "種別:メモ", "セクション:プログラマー", "分野:仕事", "見積:4時間", "状態:進行中", "てててててててててｔ", "工程:企画", "種別:バグ"].map(label);
  const cats = labelCategories(labels);

  it("並びは 種別・状態・優先・セクション・見積 → 足した区分 → そのほか", () => {
    expect(cats.map((c) => c.prefix)).toEqual(["種別:", "状態:", "優先:", "セクション:", "見積:", "工程:", ""]);
  });

  it("前の「分野:」はセクションに入る。決まっていない頭のものは足した区分、頭のないものは、そのほか", () => {
    const of = (prefix: string) => cats.find((c) => c.prefix === prefix)!.labels.map((l) => l.name);
    expect(of("種別:")).toEqual(["種別:メモ", "種別:バグ"]);
    expect(of("セクション:")).toEqual(["セクション:プログラマー", "分野:仕事"]);
    expect(of("工程:")).toEqual(["工程:企画"]);
    expect(of("")).toEqual(["てててててててててｔ"]);
  });

  it("足した区分は名前の順。区分の名前はそのまま（訳さない）で、「＋」で作れる", () => {
    const c = labelCategories(["工程:企画", "場面:タイトル", "工程:α", "優先:高"].map(label)).filter((x) => !x.builtin);
    expect(c.map((x) => [x.prefix, x.name, x.labels.length, x.canAdd])).toEqual([
      ["工程:", "工程", 2, true],
      ["場面:", "場面", 1, true],
    ]);
    const sorted = labelCategories(["ばめん:1", "こうてい:1"].map(label)).filter((x) => !x.builtin);
    expect(sorted.map((x) => x.prefix)).toEqual(["こうてい:", "ばめん:"]);
  });

  it("「X:」だけ（値がない）・「:」がないものは、そのほか。GitHub のはじめの 9 つは、どこにも入らない", () => {
    const c = labelCategories(["工程:", ":企画", "bug", "documentation", "wontfix", "メモ"].map(label));
    expect(c.filter((x) => !x.builtin)).toEqual([]);
    expect(c.find((x) => x.prefix === "")!.labels.map((l) => l.name)).toEqual(["工程:", ":企画", "メモ"]);
  });

  it("見積は「＋」で作らない。ラベルがない区分も出す", () => {
    expect(cats.find((c) => c.prefix === "見積:")!.canAdd).toBe(false);
    expect(labelCategories([]).map((c) => c.labels.length)).toEqual([0, 0, 0, 0, 0, 0]);
  });
});

describe("prefixOf", () => {
  const cats = labelCategories([]);
  const section = cats.find((c) => c.prefix === "セクション:")!;
  const other = cats.find((c) => c.prefix === "")!;

  it("区分のラベルは、そのラベルの頭（前の「分野:」も）", () => {
    expect(prefixOf("セクション:プログラマー", section)).toBe("セクション:");
    expect(prefixOf("分野:仕事", section)).toBe("分野:");
  });

  it("そのほかは頭なし（「:」があっても名前ごと）", () => {
    expect(prefixOf("工程:企画", other)).toBe("");
  });

  it("足した区分は、その区分の頭", () => {
    const step = labelCategories([label("工程:企画")]).find((c) => c.prefix === "工程:")!;
    expect(prefixOf("工程:企画", step)).toBe("工程:");
  });
});

describe("validateCategoryName", () => {
  const cats = labelCategories([label("工程:企画")]);

  it("作れる名前なら null（前後の空白は外して見る）", () => {
    expect(validateCategoryName(" 場面 ", "タイトル", cats)).toBeNull();
    expect(validateCategoryName(" 工程 ", "x", cats)).toBe("「工程」の区分はもうあります");
    expect(validateCategoryName("工", ` ${"あ".repeat(48)} `, cats)).toBeNull();
  });

  it("空・「:」（全角も）を含む名前は作らない", () => {
    expect(validateCategoryName("  ", "企画", cats)).toBe("区分の名前を入れてください");
    expect(validateCategoryName("工:程", "企画", cats)).toBe("区分の名前に「:」は使えません");
    expect(validateCategoryName("工程：二", "企画", cats)).toBe("区分の名前に「:」は使えません");
  });

  it("決まった区分・分野・そのほか・足した区分と同じ名前は作らない", () => {
    for (const n of ["種別", "見積", "分野", "そのほか", "工程"]) expect(validateCategoryName(n, "x", cats)).toBe(`「${n}」の区分はもうあります`);
  });

  it("ラベルの名前（区分:値）が 50 字より長いときは作らない", () => {
    expect(validateCategoryName("工", "あ".repeat(48), cats)).toBeNull();
    expect(validateCategoryName("工", "あ".repeat(49), cats)).toBe("ラベルの名前は 50 字までです（今は 51 字）");
  });
});
