// 上のバーの知らせ（「#43 完了」など）を、ほかの画面へ移ったときにどうするか（7-25）
import { jaOf } from "./i18n";

/** 一覧を読めなかった知らせか（一覧が空のときに、直し方と一緒に出す）。番号や検索の「見つかりません」は入れない */
export function isLoadError(status: string): boolean {
  const ja = jaOf(status);
  return (ja.startsWith("リポジトリ ") && ja.includes("見つかりません")) || ja.includes("認証エラー") || ja.includes("アクセス拒否");
}

/** ほかの画面へ移っても残す知らせか。途中のもの（「切り替え中...」など）と、読めないままになっているもの */
export function staysOnMove(status: string): boolean {
  const ja = jaOf(status);
  return ja === "" || ja === "接続済み" || /(\.\.\.|…)$/.test(ja) || isLoadError(status);
}

/** 番号のタスク・プルリクが、GitHub に見つからなかったエラーか。プルリクを読む処理は、404 を日本語の文にして返す（7-32） */
export function isMissing(error: unknown): boolean {
  const ja = jaOf(String(error));
  return ja.startsWith("HTTP 404") || ja.includes("見る権限がないため見つかりません");
}

/** 画面を移る操作そのものの知らせ（移る直前に出したもの）は残す。その間（ミリ秒） */
export const MOVE_GRACE = 500;
