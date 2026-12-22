// UT-127（1.1 単体テスト仕様書）: 出したお祝いを、あとから消す合図（7-34）
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CELEBRATE_CANCEL_EVENT, CELEBRATE_EVENT, celebrateDone, type CelebrateDetail } from "./celebrate";

describe("celebrateDone", () => {
  const shown: CelebrateDetail[] = [];
  const cancelled: number[] = [];
  beforeEach(() => {
    shown.length = 0;
    cancelled.length = 0;
    const target = new EventTarget();
    target.addEventListener(CELEBRATE_EVENT, (e) => shown.push((e as CustomEvent<CelebrateDetail>).detail));
    target.addEventListener(CELEBRATE_CANCEL_EVENT, (e) => cancelled.push((e as CustomEvent<number>).detail));
    vi.stubGlobal("window", target);
  });
  afterEach(() => vi.unstubAllGlobals());

  it("返した関数を呼ぶと、そのお祝いだけを消す合図を出す", () => {
    const first = celebrateDone("#1");
    celebrateDone("#2");
    expect(cancelled).toEqual([]);
    first();
    const keys = shown.map((d) => (d.kind === "done" ? d.key : null));
    expect(keys[0]).not.toBe(keys[1]);
    expect(cancelled).toEqual([keys[0]]);
  });
});
