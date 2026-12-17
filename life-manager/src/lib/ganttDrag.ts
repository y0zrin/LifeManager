// ガントの帯を、どれだけ動かしたら引きはじめるか（#290）

/** 日程のある帯。ピクセル */
export const BAR_DRAG_SLOP = 3;

/** 仮の帯（見積もりから置いた点線の帯）。押しただけで日程が書き込まれないよう、大きくする（「月」の目盛りの 1 日は 4 ピクセル） */
export const TENTATIVE_DRAG_SLOP = 10;

/** 帯の左右の端（長さを変える所）の幅。ピクセル */
export const BAR_EDGE = 6;

/** 真ん中の「動かす所」に少なくとも残す幅。ピクセル */
export const BAR_MOVE_MIN = 6;

/**
 * 帯（左の端 x1・右の端 x2）の x を押したとき、どこを押したか。
 * 狭い帯では端を細くして、真ん中に「動かす所」を残す。「月」の目盛りの 1 日の帯（4〜5 ピクセル）は全部が「動かす所」になる（7-9 #421）
 */
export function barPart(x: number, x1: number, x2: number): "move" | "resize-start" | "resize-end" {
  const edge = Math.max(0, Math.min(BAR_EDGE, (x2 - x1 - BAR_MOVE_MIN) / 2));
  if (edge > 0 && x <= x1 + edge) return "resize-start";
  if (edge > 0 && x >= x2 - edge) return "resize-end";
  return "move";
}

/** 押してから横に dx 動いたとき、帯を引きはじめるか */
export function startsBarDrag(dx: number, tentative: boolean): boolean {
  return Math.abs(dx) > (tentative ? TENTATIVE_DRAG_SLOP : BAR_DRAG_SLOP);
}
