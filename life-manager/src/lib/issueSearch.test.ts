import { describe, expect, it } from "vitest";
import { findIssues } from "./issueSearch";
import type { GitHubIssue } from "./types";

const issue = (number: number, title: string) => ({ number, title }) as GitHubIssue;

// UT-93: 仮の番号のタスクも、題で探すときは候補に出す（6-20 #395）
describe("findIssues", () => {
  const issues = [issue(6, "メニューを作る"), issue(16, "敵を作る"), issue(-1, "オフラインで作ったメニュー"), issue(-16, "仮の敵")];

  it("題で探すときは、仮の番号のタスクも出す", () => {
    expect(findIssues(issues, "メニュー").map((i) => i.number)).toEqual([6, -1]);
  });

  it("番号で探すときは、本当の番号だけ（-16 を #16 と取り違えない）", () => {
    expect(findIssues(issues, "#16").map((i) => i.number)).toEqual([16]);
    expect(findIssues(issues, "6").map((i) => i.number)).toEqual([6, 16]);
  });

  // UT-168: スマホの日本語のキーボードで打った全角の数字と記号（2-14）
  it("全角と半角を区別しない", () => {
    expect(findIssues(issues, "１６").map((i) => i.number)).toEqual([16]);
    expect(findIssues(issues, "＃６").map((i) => i.number)).toEqual([6, 16]);
    expect(findIssues([issue(1, "Ｕｎｉｔｙ の設定"), issue(2, "ﾒﾆｭｰ")], "unity").map((i) => i.number)).toEqual([1]);
    expect(findIssues([issue(1, "Ｕｎｉｔｙ の設定"), issue(2, "ﾒﾆｭｰ")], "メニュー").map((i) => i.number)).toEqual([2]);
  });

  it("空なら何も出さない", () => {
    expect(findIssues(issues, "  ")).toEqual([]);
  });
});
