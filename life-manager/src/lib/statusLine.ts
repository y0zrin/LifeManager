// 上のバーの知らせ（「#43 完了」など）を、ほかの画面へ移ったときにどうするか（7-25）
import { jaOf, tr } from "./i18n";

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

/** 訳した文でも見分けられるように、4 つの言語の「できなかった」の言い方 */
const FAILED =
  /エラー|失敗|ませんでした|できません|られません|見つかりません|拒否|^HTTP \d|error|could not|couldn't|can't|cannot|unable|failed|not found|denied|错误|失败|未能|无法|找不到|未找到|拒绝|錯誤|失敗|無法|未找到|拒絕/i;

/**
 * スマホで画面の下に出すときの、知らせの種類（7-33）。done = 終わった操作の結果（少しで消す）、error = できなかった（閉じるまで残す）、
 * null = 出さない（途中のもの・いつもの「接続済み」）
 */
export function phoneNotice(status: string): "done" | "error" | null {
  // メモの知らせには書いた字がそのまま入るので、字の中の「エラー」や「…」では見分けない
  if (status.startsWith(tr("メモ: "))) return "done";
  if (isLoadError(status)) return "error";
  if (staysOnMove(status) || /(\.\.\.|…)$/.test(status)) return null;
  // ラベルの名前や検索の言葉（"" で囲んで出すもの）は、見分けるのに使わない
  const own = (s: string) => s.replace(/"[^"]*"/g, "");
  return FAILED.test(own(jaOf(status))) || FAILED.test(own(status)) ? "error" : "done";
}

/**
 * 完了の知らせ（label のタスク「#57」を完了しました）と、同じことを言うだけの結果の文か。文は GitHub への書き込みのあとに来る（7-36）。
 * unsentShown = 未送信の数がほかの所に出ている（スマホの帯）。この時は「未送信」の付いた文も同じとする（2-15。重ねると「元に戻す」が隠れる）
 */
export function repeatsDone(status: string, label: string, unsentShown = false): boolean {
  const done = `${label} ${tr("完了")}`;
  return status === done || (unsentShown && status === done + tr("（未送信。つながったら GitHub に送ります）"));
}

/** 番号のタスク・プルリクが、GitHub に見つからなかったエラーか。プルリクを読む処理は、404 を日本語の文にして返す（7-32） */
export function isMissing(error: unknown): boolean {
  const ja = jaOf(String(error));
  return ja.startsWith("HTTP 404") || ja.includes("見る権限がないため見つかりません");
}

/** 画面を移る操作そのものの知らせ（移る直前に出したもの）は残す。その間（ミリ秒） */
export const MOVE_GRACE = 500;
