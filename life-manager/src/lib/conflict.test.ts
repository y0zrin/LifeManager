import { describe, expect, it } from "vitest";
import { sideNames, theirsLabelOf } from "./conflict";

const SHA = "3e5a830c7b9a66679e162774b937da0a0d0caa66";

// UT-86（6-9 #369）: git pull でぶつかったときの、取り込む側の名前
describe("theirsLabelOf", () => {
  it("40 けたの番号は、上流のブランチから取り込んでいるならその名前にする", () => {
    expect(theirsLabelOf(SHA, "origin/main")).toBe("origin/main");
  });

  it("上流が分からなければ、7 けたに縮める", () => {
    expect(theirsLabelOf(SHA, null)).toBe("3e5a830");
    expect(theirsLabelOf(SHA)).toBe("3e5a830");
  });

  it("ブランチの名前や、番号に題の付いた印はそのまま", () => {
    expect(theirsLabelOf("feature", "origin/main")).toBe("feature");
    expect(theirsLabelOf("3e5a830 (2 行目を変える)", "origin/main")).toBe("3e5a830 (2 行目を変える)");
    expect(theirsLabelOf("", "origin/main")).toBe("");
  });
});

describe("sideNames", () => {
  it("プルのマージは、取り込む側を上流の名前で呼ぶ", () => {
    const names = sideNames("merge", "main", { oursLabel: "HEAD", theirsLabel: SHA }, "origin/main");
    expect(names).toEqual({ ours: "今のブランチ（main）", theirs: "取り込む側（origin/main）" });
  });

  it("上流の名前はマージのときだけ使う（チェリーピックは 7 けた）", () => {
    const names = sideNames("cherry-pick", "main", { oursLabel: "HEAD", theirsLabel: SHA }, "origin/main");
    expect(names.theirs).toBe("取り込むコミット（3e5a830）");
  });

  it("退避を戻したときは、今のファイルと退避していた変更", () => {
    const names = sideNames(null, "main", { oursLabel: "Updated upstream", theirsLabel: "Stashed changes" }, "origin/main");
    expect(names).toEqual({ ours: "今のファイル", theirs: "退避していた変更" });
  });
});
