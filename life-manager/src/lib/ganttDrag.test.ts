// UT-52（1.1 単体テスト仕様書）: ガントの帯を引きはじめる距離（#290）
import { describe, expect, it } from "vitest";
import { barPart, startsBarDrag } from "./ganttDrag";

describe("startsBarDrag", () => {
  it("日程のある帯は 3 ピクセルをこえたら引きはじめる", () => {
    expect(startsBarDrag(3, false)).toBe(false);
    expect(startsBarDrag(4, false)).toBe(true);
    expect(startsBarDrag(-4, false)).toBe(true);
    expect(startsBarDrag(-3, false)).toBe(false);
  });

  it("仮の帯は 10 ピクセルをこえるまで引かない（押したときのずれでは動かない）", () => {
    expect(startsBarDrag(4, true)).toBe(false);
    expect(startsBarDrag(-10, true)).toBe(false);
    expect(startsBarDrag(10, true)).toBe(false);
    expect(startsBarDrag(11, true)).toBe(true);
    expect(startsBarDrag(-11, true)).toBe(true);
  });
});

// UT-102: 帯のどこを押したか。狭い帯でも真ん中に「動かす所」を残す（7-9 #421）
describe("barPart", () => {
  it("広い帯は、左右 6 ピクセルが長さを変える所、残りが動かす所（今までどおり）", () => {
    expect(barPart(100, 100, 160)).toBe("resize-start");
    expect(barPart(106, 100, 160)).toBe("resize-start");
    expect(barPart(107, 100, 160)).toBe("move");
    expect(barPart(153, 100, 160)).toBe("move");
    expect(barPart(154, 100, 160)).toBe("resize-end");
    expect(barPart(160, 100, 160)).toBe("resize-end");
  });

  it("12 ピクセルの帯は、端を 3 ピクセルにして、真ん中の 6 ピクセルを動かす所にする", () => {
    expect(barPart(103, 100, 112)).toBe("resize-start");
    expect(barPart(104, 100, 112)).toBe("move");
    expect(barPart(108, 100, 112)).toBe("move");
    expect(barPart(109, 100, 112)).toBe("resize-end");
  });

  it("6 ピクセル以下の帯（「月」の目盛りの 1 日）は、どこを押しても動かす所", () => {
    for (let x = 100; x <= 105; x++) expect(barPart(x, 100, 105)).toBe("move");
    expect(barPart(100, 100, 106)).toBe("move");
    expect(barPart(106, 100, 106)).toBe("move");
  });
});
