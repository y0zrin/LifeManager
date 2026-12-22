/**
 * サマーのテーマの花火。形（火の粉の場所）と、上がる間隔は、時刻だけで決まる計算にして、画面と切り離してある。
 * 描く先の canvas は、呼ぶ側が渡す（背景 = SummerSky、マイルストーンの達成 = HanabiNight、テーマのミニの画面 = ThemeMini）
 */

type RGB = [number, number, number];

/** 花火の種類。kamuro = 冠菊（金の尾が長く落ちる）・fuji = 藤・asagi = 浅葱（小さく淡い）・big = 達成のときの大きな冠菊 */
export type HanabiKind = "kamuro" | "fuji" | "asagi" | "big";

interface KindSpec {
  /** 火の粉の数 */
  n: number;
  /** 空気の抵抗（大きいほど、早く止まる） */
  drag: number;
  /** 落ちる速さ（半径 150px のときの px/秒） */
  fall: number;
  /** 開いてから消えるまでの秒 */
  life: number;
  /** 尾の長さ（秒） */
  tail: number;
  /** 床に映る光の色 */
  light: string;
  /** 開いたときから消えるまでの色 */
  colors: RGB[];
}

const GOLD: RGB[] = [[255, 246, 224], [246, 204, 140], [214, 138, 76], [120, 62, 44]];

export const HANABI: Record<HanabiKind, KindSpec> = {
  kamuro: { n: 120, drag: 1.55, fall: 40, life: 5.4, tail: 1.05, light: "#eeb074", colors: GOLD },
  fuji: { n: 92, drag: 2, fall: 22, life: 3.7, tail: 0.55, light: "#b9a7dc", colors: [[255, 250, 255], [208, 192, 240], [146, 132, 196], [62, 56, 98]] },
  asagi: { n: 80, drag: 2.1, fall: 20, life: 3.4, tail: 0.5, light: "#8fc3c4", colors: [[250, 255, 255], [188, 224, 222], [112, 166, 172], [40, 72, 86]] },
  big: { n: 130, drag: 1.35, fall: 34, life: 7.6, tail: 1.5, light: "#eeb074", colors: GOLD },
};

/** 何秒に一発か（ユーザー決定 2026-12-22）。明るい時間より、消えたあとの暗い時間を長くする */
export const GAP = 18;
/** 上がり始めてから開くまでの秒 */
export const RISE = 1.5;
/** 開いてから、煙が見えなくなるまでの秒 */
export const SMOKE = 11;
/** 動きを止めているときに出す場面（開いて、落ち始めたところ） */
export const STILL_AT = 2.2;

/** 背景で順番に上がる花火。x・y は窓の割合、r は窓 1280×720 のときの半径 */
export const PLAN: { x: number; y: number; r: number; kind: HanabiKind }[] = [
  { x: 0.63, y: 0.6, r: 150, kind: "kamuro" },
  { x: 0.82, y: 0.64, r: 98, kind: "fuji" },
  { x: 0.42, y: 0.65, r: 88, kind: "asagi" },
  { x: 0.71, y: 0.61, r: 142, kind: "kamuro" },
  { x: 0.52, y: 0.635, r: 102, kind: "fuji" },
];

/** 始めてから t 秒のとき、何発目か（no）と、開いてからの秒（q。上がっているあいだはマイナス） */
export function hanabiAt(t: number): { no: number; q: number } {
  const turn = Math.max(0, Math.floor(t / GAP));
  return { no: turn, q: t - turn * GAP - RISE };
}

/**
 * 次に描くまでのミリ秒。光っているあいだは 1 秒に 20 回、煙だけのときは 5 回。
 * 煙も消えたら、次の一発が上がるまで描かない（暗い空のあいだは、何も動かさない）
 */
export function nextDraw(q: number, life: number): number {
  if (q < life) return 50;
  if (q < SMOKE) return 200;
  return Math.max(50, (GAP - RISE - q) * 1000);
}

/** 種から作る乱数（同じ種なら、いつも同じ並び） */
export function seeded(seed: number): () => number {
  let a = seed | 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const clamp = (x: number, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, x));

/** a から b へ、なめらかに 0 → 1 */
export function smooth(a: number, b: number, x: number): number {
  const t = clamp((x - a) / (b - a));
  return t * t * (3 - 2 * t);
}

function ramp(list: RGB[], t: number): string {
  const p = clamp(t) * (list.length - 1);
  const i = Math.min(list.length - 2, Math.floor(p));
  return list[i].map((v, k) => Math.round(v + (list[i + 1][k] - v) * (p - i))).join(",");
}

/** 火の粉 1 つ: 飛ぶ向き（球の表面）・速さ・消える早さ・またたきの組 */
export interface Ember {
  x: number;
  y: number;
  v: number;
  life: number;
  group: number;
}

export function makeShell(seed: number): Ember[] {
  const r = seeded(seed);
  return Array.from({ length: 130 }, (_, i) => {
    const a = r() * Math.PI * 2;
    const z = r() * 2 - 1;
    const s = Math.sqrt(1 - z * z);
    return { x: Math.cos(a) * s, y: Math.sin(a) * s, v: 0.9 + r() * 0.14, life: 0.78 + r() * 0.24, group: i % 3 };
  });
}

/** 開いてから t 秒たった火の粉の場所（花火の真ん中から）。はじめは速く広がり、止まったあとは落ちる */
export function emberAt(p: Ember, t: number, radius: number, kind: HanabiKind): [number, number] {
  const k = HANABI[kind];
  const e = 1 - Math.exp(-k.drag * t);
  return [p.x * p.v * radius * e, p.y * p.v * radius * e + k.fall * (radius / 150) * (t - e / k.drag)];
}

/** 開いた花火を描く。返すのは、床に映る光の強さ（0〜1） */
export function drawBurst(c: CanvasRenderingContext2D, x: number, y: number, radius: number, kind: HanabiKind, shell: Ember[], t: number): number {
  const k = HANABI[kind];
  if (t < 0 || t > k.life) return 0;
  c.save();
  c.translate(x, y);
  c.globalCompositeOperation = "lighter";
  c.lineCap = "butt";
  const glow = c.createRadialGradient(0, 0, 0, 0, 0, radius * 1.5);
  const tint = ramp(k.colors, 0.3);
  glow.addColorStop(0, `rgba(${tint},${(Math.exp(-t * 3.2) * 0.34).toFixed(3)})`);
  glow.addColorStop(1, `rgba(${tint},0)`);
  c.fillStyle = glow;
  c.beginPath();
  c.arc(0, 0, radius * 1.5, 0, Math.PI * 2);
  c.fill();
  const steps = 11;
  const tail = Math.min(k.tail, t);
  for (let g = 0; g < 3; g++) {
    for (let i = 0; i < steps; i++) {
      const ta = t - (tail * i) / steps;
      const tb = t - (tail * (i + 1)) / steps;
      if (tb < 0) continue;
      const age = clamp(ta / k.life + i * 0.025);
      const fade = (1 - smooth(0.42, 0.98, t / k.life)) * Math.pow(1 - i / steps, 1.4);
      const blink = t > k.life * 0.5 ? 0.45 + 0.55 * Math.abs(Math.sin(t * 9 + g * 2.1)) : 1;
      c.strokeStyle = `rgba(${ramp(k.colors, age * 1.15)},${(0.85 * fade * blink).toFixed(3)})`;
      c.lineWidth = Math.max(0.5, (1.9 - i * 0.11) * Math.min(1.35, radius / 190 + 0.35));
      c.beginPath();
      for (let j = 0; j < k.n; j++) {
        const p = shell[j];
        if (p.group !== g || t > k.life * p.life) continue;
        c.moveTo(...emberAt(p, ta, radius, kind));
        c.lineTo(...emberAt(p, tb, radius, kind));
      }
      c.stroke();
    }
  }
  c.restore();
  return clamp(Math.exp(-t * 0.95) * 0.75 * smooth(0, 0.1, t));
}

/** 上がっていく細い光（p は 0 → 1） */
export function drawRise(c: CanvasRenderingContext2D, x: number, from: number, to: number, p: number) {
  if (p <= 0 || p >= 1) return;
  const at = (q: number): [number, number] => [x + Math.sin(q * 15) * 2.2, from + (to - from) * (1 - Math.pow(1 - q, 1.9))];
  c.save();
  c.lineCap = "round";
  for (let i = 0; i < 12; i++) {
    c.strokeStyle = `rgba(246,214,164,${(0.5 * (1 - i / 12) * (1 - p * 0.55)).toFixed(3)})`;
    c.lineWidth = 1.7 - i * 0.1;
    c.beginPath();
    c.moveTo(...at(clamp(p - i * 0.016)));
    c.lineTo(...at(clamp(p - (i + 1) * 0.016)));
    c.stroke();
  }
  c.restore();
}

/** 消えたあとに残る煙（ゆっくり右へ流れて、うすくなる） */
export function drawSmoke(c: CanvasRenderingContext2D, x: number, y: number, radius: number, t: number) {
  if (t < 0.6 || t > SMOKE) return;
  const a = (0.075 * smooth(0.6, 2.4, t) * (1 - smooth(4, SMOKE, t))).toFixed(4);
  for (let i = 0; i < 4; i++) {
    const px = x + (i - 1.5) * radius * 0.42 + t * 9;
    const py = y + Math.sin(i * 2.3) * radius * 0.28 + t * 2;
    const r = radius * (0.42 + i * 0.05 + t * 0.03);
    const g = c.createRadialGradient(px, py, 0, px, py, r);
    g.addColorStop(0, `rgba(196,184,206,${a})`);
    g.addColorStop(1, "rgba(196,184,206,0)");
    c.fillStyle = g;
    c.beginPath();
    c.arc(px, py, r, 0, Math.PI * 2);
    c.fill();
  }
}

/** 花火の形を、SVG の path にする（動かさない絵。テーマのミニの画面で使う） */
export function burstPath(shell: Ember[], t: number, radius: number, kind: HanabiKind): string {
  const k = HANABI[kind];
  const tail = Math.min(k.tail, t) * 0.7;
  return shell
    .slice(0, 72)
    .filter((p) => t <= k.life * p.life)
    .map((p) => {
      const [ax, ay] = emberAt(p, t, radius, kind);
      const [bx, by] = emberAt(p, t - tail, radius, kind);
      return `M${ax.toFixed(1)} ${ay.toFixed(1)}L${bx.toFixed(1)} ${by.toFixed(1)}`;
    })
    .join("");
}

/** 達成のときに縁側に並ぶ人数（チームの人数。だれも担当していないマイルストーンでも 1 人は座り、多いチームは 8 人まで） */
export const seatsOf = (team: number) => clamp(Math.round(team), 1, 8);

// --- 縁側の床に映る光（背景の花火 → ボードの下の机） ---

/** no = 何発目か、x = 窓の左からの px、level = 光の強さ（0〜1） */
export interface HanabiLight {
  no: number;
  x: number;
  color: string;
  level: number;
}

const lights = new Set<(light: HanabiLight) => void>();

export function shine(light: HanabiLight) {
  lights.forEach((f) => f(light));
}

/** 花火の光を受け取る（やめるときは返り値を呼ぶ） */
export function onHanabiLight(f: (light: HanabiLight) => void): () => void {
  lights.add(f);
  return () => {
    lights.delete(f);
  };
}
