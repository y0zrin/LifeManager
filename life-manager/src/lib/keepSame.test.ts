import { expect, test } from "vitest";
import { keepSame } from "./keepSame";

// UT-163（1.1 単体テスト仕様書）: 読み直した中身が同じなら、前のものをそのまま使う（7-40）
test("読み直した中身が同じなら前のもの、違えば新しいもの", () => {
  const prev = [{ name: "a", days: ["mon"] }];
  expect(keepSame([{ name: "a", days: ["mon"] }])(prev)).toBe(prev);
  const next = [{ name: "a", days: ["mon"] }, { name: "b", days: [] }];
  expect(keepSame(next)(prev)).toBe(next);
});
