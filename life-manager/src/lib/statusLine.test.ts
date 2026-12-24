// UT-118（1.1 単体テスト仕様書）: 画面を移ったときに消す知らせと、残す知らせ（7-25）
import { describe, expect, it } from "vitest";
import { isLoadError, isMissing, phoneNotice, repeatsDone, staysOnMove } from "./statusLine";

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

// UT-126（7-33）
describe("phoneNotice", () => {
  it("終わった操作の結果は、少しで消す", () => {
    for (const s of ["#43 完了", "#43 → 進行中（未送信。つながったら GitHub に送ります）", "マイルストーンを作成しました", "2026-12-22のノートを保存しました"])
      expect(phoneNotice(s)).toBe("done");
  });

  it("できなかった知らせは、閉じるまで残す（どの言語でも）", () => {
    for (const s of [
      "エラー: 失敗しました",
      "#999 が見つかりません",
      "コメントを送れませんでした: つながりません",
      "ラベルを変えられませんでした（このリポジトリに書き込む権限がありません）",
      "HTTP 502 Bad Gateway: {}",
      "Error: HTTP 403 Forbidden",
      "Couldn't send the comment: offline",
      "#999 not found",
      "任务更新错误: x",
      "发送失败: x",
      "找不到 #999",
      "無法切換: x",
      NOT_FOUND,
      EXPIRED,
    ])
      expect(phoneNotice(s), s).toBe("error");
  });

  it("途中の知らせと、いつもの「接続済み」は出さない", () => {
    for (const s of ["", "接続済み", "プロジェクトを切り替え中...", "Switching projects..."]) expect(phoneNotice(s), s).toBe(null);
  });

  it("メモに書いた字・ラベルの名前では、見分けない", () => {
    for (const s of ["メモ: エラーの音を付ける", "メモ: 認証エラーの画面", "メモ: あとで…", 'ラベル "エラー" を作成しました', '"失敗" で 3 件ヒット'])
      expect(phoneNotice(s), s).toBe("done");
  });
});

// UT-128（7-36）
describe("repeatsDone", () => {
  it("完了の知らせを出したタスクの「完了」だけを、同じことを言う文とする", () => {
    expect(repeatsDone("#57 完了", "#57")).toBe(true);
    for (const s of ["#5 完了", "#57 再開", "#57 完了（未送信。つながったら GitHub に送ります）", "#57 → 進行中", "エラー: 失敗しました"])
      expect(repeatsDone(s, "#57"), s).toBe(false);
  });

  // UT-169（2-15）
  it("未送信の数がほかに出ている時は、未送信の付いた「完了」も同じことを言う文とする", () => {
    expect(repeatsDone("#57 完了（未送信。つながったら GitHub に送ります）", "#57", true)).toBe(true);
    expect(repeatsDone("#57 完了", "#57", true)).toBe(true);
    for (const s of ["#5 完了（未送信。つながったら GitHub に送ります）", "#57 再開（未送信。つながったら GitHub に送ります）"]) expect(repeatsDone(s, "#57", true), s).toBe(false);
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
