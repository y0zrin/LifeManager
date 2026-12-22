// UT-118（1.1 単体テスト仕様書）: 画面を移ったときに消す知らせと、残す知らせ（7-25）
import { describe, expect, it } from "vitest";
import { isLoadError, staysOnMove } from "./statusLine";

const NOT_FOUND = "リポジトリ a/b が見つかりません。リポジトリ名を確認するか、トークンの権限を確認してください。";
const EXPIRED = "認証エラー: トークンが無効または期限切れです。設定画面でトークンを再設定してください。";

describe("staysOnMove", () => {
  it("終わった操作の知らせは消す", () => {
    for (const s of ["#43 完了", "メモ: 効果音", "#999 が見つかりません", "エラー: 失敗しました"]) expect(staysOnMove(s)).toBe(false);
  });

  it("途中の知らせと、一覧を読めないままの知らせは残す", () => {
    for (const s of ["", "接続済み", "プロジェクトを切り替え中...", "読んでいます…", NOT_FOUND, EXPIRED]) expect(staysOnMove(s)).toBe(true);
  });
});

describe("isLoadError", () => {
  it("番号の「見つかりません」には、設定の直し方を出さない", () => {
    expect(isLoadError("#999 が見つかりません")).toBe(false);
    expect(isLoadError(NOT_FOUND)).toBe(true);
    expect(isLoadError(EXPIRED)).toBe(true);
  });
});
