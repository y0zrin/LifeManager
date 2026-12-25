import { describe, expect, it } from "vitest";
import { labelOptions, pickedIn, pickOne, toggleLabel } from "./labelPick";
import type { GitHubLabel } from "./types";

const label = (name: string, color = "111111") => ({ name, color }) as GitHubLabel;
const repo = ["優先:高", "優先:中", "優先:低", "状態:進行中", "状態:未整理", "種別:ルーチン", "種別:メモ", "種別:イシュー", "セクション:その他", "分野:学習", "見積:3pt", "工程:企画", "急ぎ", "bug"].map((n) => label(n));
const names = (list: { name: string }[]) => list.map((o) => o.name);

describe("labelOptions", () => {
  const o = labelOptions(repo, ["種別:イシュー", "状態:未整理"]);
  it("決まった並びにする", () => {
    expect(names(o.priority)).toEqual(["優先:低", "優先:中", "優先:高"]);
    expect(names(o.status)).toEqual(["状態:未整理", "状態:進行中"]);
  });
  it("種別はバグがなくても選べて、ルーチンは出さない", () => {
    expect(names(o.kind)).toEqual(["種別:イシュー", "種別:バグ", "種別:メモ"]);
    expect(o.kind[1].color).toBeNull();
  });
  it("前の「分野:」はセクション、足した区分とそのほかは「ほか」。見積もりと GitHub がはじめに作るラベルは出さない", () => {
    expect(names(o.section)).toEqual(["セクション:その他", "分野:学習"]);
    expect(names(o.other)).toEqual(["工程:企画", "急ぎ"]);
  });
  it("選んでいるラベルは、リポジトリになくても出す", () => {
    const t = labelOptions(repo, ["優先:至急", "bug", "調査"]);
    expect(names(t.priority)).toEqual(["優先:低", "優先:中", "優先:高", "優先:至急"]);
    expect(t.other.slice(2)).toEqual([{ name: "bug", color: "111111" }, { name: "調査", color: null }]);
  });
  it("ルーチンは種別を出さず、前から付いているほかの種別は「ほか」に入れる", () => {
    const r = labelOptions(repo, ["種別:ルーチン", "種別:メモ"], true);
    expect(r.kind).toEqual([]);
    expect(names(r.other)).toEqual(["工程:企画", "急ぎ", "種別:メモ"]);
  });
});

describe("選ぶ", () => {
  it("同じ項目のラベルは 1 つに付け替える（2 つ付いていても）", () => {
    expect(pickOne(["種別:イシュー", "状態:未整理", "急ぎ"], "状態:", "状態:進行中")).toEqual(["種別:イシュー", "状態:進行中", "急ぎ"]);
    expect(pickOne(["優先:高", "急ぎ", "優先:低"], "優先:", "優先:中")).toEqual(["優先:中", "急ぎ"]);
    expect(pickOne(["急ぎ"], "優先:", "優先:中")).toEqual(["急ぎ", "優先:中"]);
    expect(pickOne(["優先:高", "急ぎ"], "優先:", "")).toEqual(["急ぎ"]);
  });
  it("今の値と、付ける・外す", () => {
    expect(pickedIn(["急ぎ", "優先:高"], "優先:")).toBe("優先:高");
    expect(pickedIn(["急ぎ"], "優先:")).toBe("");
    expect(toggleLabel(["急ぎ"], "急ぎ")).toEqual([]);
    expect(toggleLabel([], "急ぎ")).toEqual(["急ぎ"]);
  });
});
