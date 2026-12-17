// クリップボードに書く（6-21 #383）
import { invoke } from "./invoke";

/** 文をクリップボードに書く。画面のクリップボード（navigator.clipboard）は、窓にフォーカスがないと断られるので、
 *  そのときは Rust の側（write_clipboard）で書く。どちらもできなければ、画面のクリップボードの断りの理由で失敗する */
export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch (e) {
    try {
      await invoke("write_clipboard", { text });
    } catch {
      throw e;
    }
  }
}
