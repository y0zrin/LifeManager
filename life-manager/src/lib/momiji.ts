/** もみじ 1 枚の形（100×100 の中。葉の付け根は 50,56）。App.css の --au-leaf1〜5 と同じ形 */
export const LEAF_PATH =
  "M50 58L42 63L41 63L35 65L40 61L40 60L39 58L29 57L28 55L17 50L29 49L31 48L40 50L28 40L28 37L22 22L35 31L38 31L46 45L43 27L45 25L50 8L55 25L57 27L54 45L62 31L65 31L78 22L72 37L72 40L60 50L69 48L71 49L83 50L72 55L71 57L61 58L60 60L60 61L65 65L59 63L58 63Z";

/** もみじの色の数（App.css の --au-leaf1〜5: 朱・橙・黄・深い赤・からし） */
export const LEAF_KINDS = 5;

/** 舞うもみじ 1 枚: 色・場所（画面の割合。y は止めているときの高さ）・大きさ・向き・落ちきるまでの秒・ゆれの秒と幅・はじめのずらし（秒） */
export interface FallingLeaf {
  kind: number;
  x: number;
  y: number;
  size: number;
  rot: number;
  fall: number;
  sway: number;
  width: number;
  delay: number;
}

/** 舞うもみじを count 枚（同じ seed なら、いつも同じ並び）。x と y は画面を count 等分した所に散らすので、かたまらない（左の端はサイドバーの後ろなので、すこし空ける）。pace を小さくすると速く落ちる */
export function makeLeaves(count: number, seed: number, pace = 1): FallingLeaf[] {
  let s = seed;
  const r = () => (s = (s * 16807) % 2147483647) / 2147483647;
  return Array.from({ length: count }, (_, i) => {
    const fall = (13 + r() * 11) * pace;
    return {
      kind: 1 + Math.floor(r() * LEAF_KINDS),
      x: 8 + ((i + r()) / count) * 92,
      y: (((i * 5) % count) + r()) * (92 / count),
      size: Math.round(16 + r() * 22),
      rot: Math.round(r() * 360),
      fall,
      sway: 2.4 + r() * 1.8,
      width: Math.round(16 + r() * 34),
      delay: -r() * fall,
    };
  });
}
