// UT-122・UT-123（1.1 単体テスト仕様書）: サマーのテーマの花火（18 秒に一発・暗い時間の方が長い・落ちて消える・並ぶ人数・床の光）
import { describe, expect, it } from "vitest";
import { burstPath, emberAt, GAP, HANABI, hanabiAt, makeShell, nextDraw, onHanabiLight, PLAN, RISE, seatsOf, shine, SMOKE, type HanabiLight } from "./hanabi";

describe("花火の上がる間隔", () => {
  it("始めるとすぐ 1 発目が上がり、18 秒ごとに次の一発になる", () => {
    expect(hanabiAt(0)).toEqual({ no: 0, q: -RISE });
    expect(hanabiAt(RISE).q).toBeCloseTo(0);
    expect(hanabiAt(GAP - 0.01).no).toBe(0);
    const next = hanabiAt(GAP);
    expect(next.no).toBe(1);
    expect(next.q).toBeCloseTo(-RISE);
    expect(hanabiAt(GAP * 7 + 3).no).toBe(7);
  });

  it("どの花火も、光っている時間より、暗い時間の方が長い", () => {
    for (const { kind } of PLAN) expect(GAP - RISE - HANABI[kind].life).toBeGreaterThan(HANABI[kind].life + RISE);
  });

  it("同じ種類が続かない", () => {
    PLAN.forEach((p, i) => expect(PLAN[(i + 1) % PLAN.length].kind).not.toBe(p.kind));
  });

  it("光っているあいだだけ細かく描き、煙も消えたら次の一発まで描かない", () => {
    const life = HANABI.kamuro.life;
    expect(nextDraw(-1, life)).toBe(50);
    expect(nextDraw(life - 0.1, life)).toBe(50);
    expect(nextDraw(life + 0.1, life)).toBe(200);
    // 煙が消えたところ（開いてから 11 秒）→ 次の一発が上がるのは 16.5 秒
    expect(nextDraw(SMOKE, life)).toBeCloseTo((GAP - RISE - SMOKE) * 1000);
    // 遅れて呼ばれても、0 やマイナスにならない（休まず描き続けない）
    expect(nextDraw(GAP, life)).toBe(50);
  });
});

describe("火の粉の動き", () => {
  it("真ん中から広がり、止まったあとは下へ落ちていく", () => {
    const right = { x: 1, y: 0, v: 1, life: 1, group: 0 };
    const at = (t: number) => emberAt(right, t, 150, "kamuro");
    expect(at(0)).toEqual([0, 0]);
    expect(at(1)[0]).toBeGreaterThan(100);
    // 横は、あとからほとんど進まない。縦は、落ち続ける
    expect(at(4)[0] - at(3)[0]).toBeLessThan(3);
    expect(at(4)[1] - at(3)[1]).toBeGreaterThan(30);
    expect(at(4)[0]).toBeLessThanOrEqual(150);
  });

  it("同じ種からは同じ形になり、全部の種類で火の粉が足りる", () => {
    expect(makeShell(3)).toEqual(makeShell(3));
    expect(makeShell(3)).not.toEqual(makeShell(4));
    for (const k of Object.values(HANABI)) expect(makeShell(1).length).toBeGreaterThanOrEqual(k.n);
  });

  it("テーマのミニの画面の絵は、数字だけの path になる", () => {
    const d = burstPath(makeShell(77), 2, 62, "kamuro");
    expect(d).toMatch(/^(M-?[\d.]+ -?[\d.]+L-?[\d.]+ -?[\d.]+)+$/);
    // 全部の火の粉が消えたあとは、何も描かない
    expect(burstPath(makeShell(77), 9, 62, "kamuro")).toBe("");
  });
});

describe("達成のときに並ぶ人数", () => {
  it("チームの人数。だれもいなければ 1 人、多ければ 8 人まで", () => {
    expect([0, 1, 4, 8, 12].map(seatsOf)).toEqual([1, 1, 4, 8, 8]);
  });
});

describe("床に映る光", () => {
  it("受け取るのをやめるまで届く", () => {
    const got: HanabiLight[] = [];
    const off = onHanabiLight((l) => got.push(l));
    shine({ no: 0, x: 10, color: "#fff", level: 0.5 });
    off();
    shine({ no: 1, x: 20, color: "#fff", level: 0.5 });
    expect(got.map((l) => l.no)).toEqual([0]);
  });
});
