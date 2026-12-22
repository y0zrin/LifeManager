// UT-124（1.1 単体テスト仕様書）: サマーのテーマの線香花火（ふくらむ → 散る → 弱くなる → 落ちて消える → 字も消える）
import { describe, expect, it } from "vitest";
import { emberGlow, SENKO_LIFE, shadeAlpha, sparkPower, wordAlpha } from "./senko";

describe("線香花火", () => {
  it("はじめと終わりは、何も出ていない", () => {
    for (const f of [emberGlow, sparkPower, wordAlpha, shadeAlpha]) {
      expect(f(0)).toBe(0);
      expect(f(SENKO_LIFE)).toBeCloseTo(0);
    }
  });

  it("火花は強く散ったあと弱くなり、玉が落ちると止まる", () => {
    expect(sparkPower(1)).toBeGreaterThan(0.95);
    expect(sparkPower(2.2)).toBeLessThan(0.3);
    expect(sparkPower(2.2)).toBeGreaterThan(0);
    expect(sparkPower(2.4)).toBe(0);
    expect(emberGlow(2.2)).toBe(1);
    expect(emberGlow(2.9)).toBe(0);
  });

  it("字は、玉が消えたあとも読める時間がある。後ろの暗がりは、玉が落ちたら薄くなる", () => {
    for (const t of [2.9, 3.4, 3.8]) expect(wordAlpha(t)).toBe(1);
    expect(shadeAlpha(1)).toBe(1);
    expect(shadeAlpha(3.6)).toBeCloseTo(0.65);
  });
});
