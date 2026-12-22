// UT-113（1.1 単体テスト仕様書）: 続けて読み直したとき、いちばん新しい頼みの答えだけを使う（7-31）
import { describe, expect, it } from "vitest";
import { Latest } from "./latest";

describe("Latest", () => {
  it("先に頼んだ答えが後から届いても、使わない", () => {
    const latest = new Latest();
    const first = latest.start();
    const second = latest.start();
    expect(second()).toBe(true);
    expect(first()).toBe(false);
  });

  it("続けて頼まなければ、そのまま使う", () => {
    const latest = new Latest();
    const only = latest.start();
    expect(only()).toBe(true);
    expect(only()).toBe(true);
  });

  it("切り替えたあとに届いた、前の頼みの答えは使わない", () => {
    const latest = new Latest();
    const before = latest.start();
    latest.drop();
    expect(before()).toBe(false);
    expect(latest.start()()).toBe(true);
  });
});
