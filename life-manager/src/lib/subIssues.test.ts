import { describe, expect, it } from "vitest";
import { isSameRepo, issueApiUrl, parseIssueApiUrl, repoOf } from "./subIssues";
import type { GitHubIssue } from "./types";

// ローカルのプロジェクト（owner は _local、repo は名前）のタスクは、Rust が GitHub の API と同じ形の URL を返す（4-3 #158）
describe("ローカルのプロジェクトの URL", () => {
  const name = "アクション ゲーム";
  const url = "https://api.github.com/repos/_local/アクション ゲーム/issues/12";

  it("親の URL から持ち主・名前・番号を読む", () => {
    expect(parseIssueApiUrl(url)).toEqual({ owner: "_local", repo: name, number: 12 });
    expect(issueApiUrl("_local", name, 12)).toBe(url);
  });

  it("同じプロジェクトのタスクと分かる", () => {
    const parent = parseIssueApiUrl(url)!;
    expect(isSameRepo(parent, "_local", name)).toBe(true);
    expect(isSameRepo(parent, "_local", "別のゲーム")).toBe(false);
    expect(isSameRepo(parent, "y0zrin", name)).toBe(false);
  });

  it("タスクのプロジェクトを読む", () => {
    const issue = { repository_url: "https://api.github.com/repos/_local/アクション ゲーム" } as GitHubIssue;
    expect(repoOf(issue)).toEqual({ owner: "_local", repo: name });
  });
});
