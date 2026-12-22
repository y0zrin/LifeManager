// UT-118（1.1 単体テスト仕様書）: 画面を移ったときに消す知らせと、残す知らせ（7-25）
import { describe, expect, it } from "vitest";
import { isLoadError, isMissing, staysOnMove } from "./statusLine";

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

// UT-121（7-32）
describe("isMissing", () => {
  it("404 と、404 を日本語の文にしたものを、見つからないとする", () => {
    expect(isMissing("HTTP 404 Not Found: {}")).toBe(true);
    expect(isMissing("プルリクを読むことができません。消されたか、見る権限がないため見つかりません")).toBe(true);
  });

  it("ほかのエラーは、そのまま出す", () => {
    for (const e of ["HTTP 403 Forbidden", "プルリクを読むことができませんでした: 404 件", "つながりません"]) expect(isMissing(e)).toBe(false);
  });
});

describe("isLoadError", () => {
  it("番号の「見つかりません」には、設定の直し方を出さない", () => {
    expect(isLoadError("#999 が見つかりません")).toBe(false);
    expect(isLoadError(NOT_FOUND)).toBe(true);
    expect(isLoadError(EXPIRED)).toBe(true);
  });
});
