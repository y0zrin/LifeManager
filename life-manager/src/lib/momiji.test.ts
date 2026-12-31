import { describe, expect, it } from "vitest";
import { LEAF_KINDS, makeLeaves } from "./momiji";

describe("舞うもみじ", () => {
  it("同じ seed なら、いつも同じ並びになる", () => {
    expect(makeLeaves(16, 7)).toEqual(makeLeaves(16, 7));
    expect(makeLeaves(16, 7)).not.toEqual(makeLeaves(16, 8));
  });

  it("画面の中に散らばり、はじめから途中まで落ちている", () => {
    const leaves = makeLeaves(16, 7);
    for (const l of leaves) {
      expect(l.x).toBeGreaterThanOrEqual(0);
      expect(l.x).toBeLessThanOrEqual(100);
      expect(l.y).toBeGreaterThanOrEqual(0);
      expect(l.y).toBeLessThanOrEqual(92);
      expect(l.kind).toBeGreaterThanOrEqual(1);
      expect(l.kind).toBeLessThanOrEqual(LEAF_KINDS);
      expect(l.delay).toBeLessThanOrEqual(0);
      expect(-l.delay).toBeLessThanOrEqual(l.fall);
    }
    // 左右と上下の、どの三分の一にも 1 枚はある
    for (const at of [0, 1, 2]) {
      expect(leaves.some((l) => Math.floor(l.x / 33.4) === at)).toBe(true);
      expect(leaves.some((l) => Math.floor(l.y / 30.7) === at)).toBe(true);
    }
  });
});
