// スマホの段・メニューの札から、メモの欄（MemoFab）を開く合図
export const MEMO_EVENT = "lm-open-memo";

export function openMemo() {
  window.dispatchEvent(new Event(MEMO_EVENT));
}
