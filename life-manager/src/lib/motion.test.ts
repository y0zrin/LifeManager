// UT-48 の一部（1.1 単体テスト仕様書）: 動きを少なくしたときは、ガントの帯が伸びて出る動きを使わない（#215）。
// 出さないと決まったら、GanttView は伸び方の記録を持たないので、帯と矢印ははじめから伸びきって描かれる
import { afterEach, describe, expect, it, vi } from "vitest";
import { oneShotMotionOn, setMotionEnabled } from "./motion";

const reduce = (on: boolean) => vi.stubGlobal("window", { matchMedia: () => ({ matches: on }) });

describe("oneShotMotionOn", () => {
  afterEach(() => {
    setMotionEnabled(true);
    vi.unstubAllGlobals();
  });

  it("設定で動きを少なくしたら出さない", () => {
    vi.stubGlobal("document", { visibilityState: "visible" });
    reduce(false);
    expect(oneShotMotionOn()).toBe(true);
    setMotionEnabled(false);
    expect(oneShotMotionOn()).toBe(false);
  });

  it("OS の「視差効果を減らす」があれば出さない。窓が見えていなくても出さない", () => {
    vi.stubGlobal("document", { visibilityState: "visible" });
    reduce(true);
    expect(oneShotMotionOn()).toBe(false);
    reduce(false);
    vi.stubGlobal("document", { visibilityState: "hidden" });
    expect(oneShotMotionOn()).toBe(false);
  });
});
