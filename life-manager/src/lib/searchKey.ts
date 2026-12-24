/**
 * 検索で比べるときの形にする。全角と半角（４０ と 40、＃ と #、ｶﾅ と カナ）、大文字と小文字を同じに見る。
 * スマホの日本語のキーボードは、数字を全角で入力することがある（2-14）。探す言葉と、探される文の両方に使う。
 */
export function searchKey(text: string): string {
  return text.normalize("NFKC").toLowerCase();
}
