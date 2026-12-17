// ボタンの下に出す窓（「表示するタスク」など）を、アプリの窓の中に収める（7-11 #423）

/** 窓の端から空ける幅。ピクセル */
export const POPOVER_MARGIN = 8;

/**
 * ボタンの左の端（left）にそろえて幅 width の窓を出すとき、左へずらす量（0 か負の数）。
 * 右の端がアプリの窓（viewport − 余白）を越えるときは、越えた分だけ左へずらす。左の端が余白より左になるときは、余白で止める
 */
export function popoverShift(left: number, width: number, viewport: number, margin = POPOVER_MARGIN): number {
  let shift = Math.min(0, viewport - margin - (left + width));
  if (left + shift < margin) shift = Math.min(0, margin - left);
  return shift;
}
