import { describe, expect, it } from "vitest";
import { popoverShift } from "./popoverShift";

// UT-103: ボタンの下に出す窓を、アプリの窓の中に収める（7-11 #423）
describe("popoverShift", () => {
  it("収まるときは、ずらさない", () => {
    expect(popoverShift(300, 600, 1024)).toBe(0);
    expect(popoverShift(416, 600, 1024)).toBe(0);
  });

  it("右の端を越えるときは、越えた分だけ左へずらす（タスク一覧: 508 + 600 > 1024 − 8）", () => {
    expect(popoverShift(508, 600, 1024)).toBe(-92);
    expect(popoverShift(438, 600, 1024)).toBe(-22);
  });

  it("ずらすと左の端が余白より左になるときは、余白で止める", () => {
    expect(popoverShift(100, 600, 500)).toBe(-92);
    expect(popoverShift(4, 600, 500)).toBe(0);
  });
});
