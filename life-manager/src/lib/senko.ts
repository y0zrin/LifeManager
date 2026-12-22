import { clamp, seeded, smooth } from "./hanabi";

/**
 * サマーのテーマでタスクを終えたときの、線香花火。
 * 玉がふくらむ → 松葉の形の火花が散る → 火花が弱くなって垂れる → 玉が落ちて消える。形は時刻だけで決まる
 */

/** 画面に出しておく秒（玉が落ちたあと、字が消えるまで） */
export const SENKO_LIFE = 5;
/** 描く場所の大きさと、玉の場所（canvas の中の px） */
export const SENKO = { w: 340, h: 320, x: 170, y: 130 };
/** 玉が落ち始める秒 */
const DROP = 2.3;
/** 火花の向きを変える間隔（秒） */
const FLICK = 0.045;

/** 玉の明るさ（0〜1）。落ち始めてから 0.55 秒で消える */
export function emberGlow(t: number): number {
  return t > DROP ? clamp(1 - (t - DROP) / 0.55) : smooth(0, 0.5, t);
}

/** 火花の強さ（0〜1）。強く散ったあと、弱い時間があって、玉が落ちると出なくなる */
export function sparkPower(t: number): number {
  return t > DROP ? 0 : smooth(0.3, 0.65, t) * (1 - smooth(1.35, 2.15, t) * 0.8);
}

/** 字の濃さ（0〜1） */
export function wordAlpha(t: number): number {
  return smooth(1.7, 2.7, t) * (1 - smooth(SENKO_LIFE - 1.1, SENKO_LIFE - 0.1, t));
}

/** 後ろの暗がりの濃さ（0〜1）。明るいカードや付箋の上でも火花が見えるように敷き、玉が落ちたら薄くする */
export function shadeAlpha(t: number): number {
  return smooth(0, 0.35, t) * (1 - 0.35 * smooth(DROP + 0.3, DROP + 1, t)) * (1 - smooth(SENKO_LIFE - 0.9, SENKO_LIFE, t));
}

export function drawSenko(c: CanvasRenderingContext2D, t: number) {
  const { w, h, x: X, y: Y } = SENKO;
  c.clearRect(0, 0, w, h);
  const fall = Math.max(0, t - DROP);
  const sway = Math.sin(t * 1.4) * 1.6 * (fall > 0 ? 0.4 : 1);

  // こより（上のほうは、うすくして途切れさせる）
  const cord = c.createLinearGradient(0, 0, 0, Y);
  const cordAlpha = 0.72 * shadeAlpha(t);
  cord.addColorStop(0, "rgba(205,184,176,0)");
  cord.addColorStop(0.45, `rgba(205,184,176,${cordAlpha.toFixed(3)})`);
  c.strokeStyle = cord;
  c.lineWidth = 2;
  c.beginPath();
  c.moveTo(X + 4, 0);
  c.quadraticCurveTo(X + 1, Y * 0.55, X + sway, Y - 4);
  c.stroke();

  const glow = emberGlow(t);
  const y = Y + fall * fall * 560;
  const power = sparkPower(t);
  const droop = smooth(1.15, 2, t);
  c.save();
  c.globalCompositeOperation = "lighter";
  c.lineCap = "round";
  if (glow > 0) {
    const cx = X + sway;
    const r = Math.max(0.1, (5.2 - droop * 1.4) * (1 + Math.sin(t * 31) * 0.05) * (fall > 0 ? 1 : glow));
    const dim = glow * (1 - droop * 0.45);
    const halo = c.createRadialGradient(cx, y, 0, cx, y, 125);
    halo.addColorStop(0, `rgba(238,160,96,${(0.34 * dim).toFixed(3)})`);
    halo.addColorStop(0.35, `rgba(238,160,96,${(0.13 * dim).toFixed(3)})`);
    halo.addColorStop(0.7, `rgba(238,160,96,${(0.03 * dim).toFixed(3)})`);
    halo.addColorStop(1, "rgba(238,160,96,0)");
    c.fillStyle = halo;
    c.fillRect(cx - 125, y - 125, 250, 250);
    const ball = c.createRadialGradient(cx, y, 0, cx, y, r * 1.7);
    ball.addColorStop(0, `rgba(255,240,214,${glow.toFixed(3)})`);
    ball.addColorStop(0.45, `rgba(246,150,78,${glow.toFixed(3)})`);
    ball.addColorStop(1, "rgba(200,70,30,0)");
    c.fillStyle = ball;
    c.beginPath();
    c.arc(cx, y, r * 1.7, 0, Math.PI * 2);
    c.fill();
  }

  // 松葉の形の火花: FLICK ごとに向きを変え、0.22 秒で消える
  if (power > 0.02) {
    for (let b = 0; b < 5; b++) {
      const slot = Math.floor(t / FLICK) - b;
      const a = power * clamp(1 - (t - slot * FLICK) / 0.22);
      if (a <= 0) continue;
      const r = seeded(slot * 977 + 3);
      for (let m = 0; m < 2 + Math.round(power * 2); m++) {
        const an = r() * Math.PI * 2;
        const len = (34 + r() * 56) * (0.55 + power * 0.45);
        const sx = X + sway + Math.cos(an) * 8;
        const sy = Y + Math.sin(an) * 8;
        const ex = sx + Math.cos(an) * len;
        const ey = sy + Math.sin(an) * len + droop * len * 0.55;
        c.strokeStyle = `rgba(255,214,150,${(a * 0.8).toFixed(3)})`;
        c.lineWidth = 1.1;
        c.beginPath();
        c.moveTo(sx, sy);
        c.quadraticCurveTo((sx + ex) / 2, (sy + ey) / 2 - droop * 8, ex, ey);
        for (let q = 0; q < 5; q++) {
          const o = an + (r() - 0.5) * 2.1;
          const l = 8 + r() * 17;
          c.moveTo(ex, ey);
          c.lineTo(ex + Math.cos(o) * l, ey + Math.sin(o) * l + droop * 7);
        }
        c.stroke();
      }
    }
  }
  c.restore();

  // 玉が落ちたあと、こよりの先から細い煙
  if (fall > 0.1) {
    const a = 0.24 * (1 - smooth(1.2, 2.5, fall));
    c.strokeStyle = `rgba(206,196,214,${a.toFixed(3)})`;
    c.lineWidth = 1.4;
    c.beginPath();
    c.moveTo(X, Y - 6);
    for (let k = 1; k < 14; k++) c.lineTo(X + Math.sin(k * 0.55 + t * 1.7) * k * 0.9, Y - 6 - k * 7 * clamp(fall));
    c.stroke();
  }
}
