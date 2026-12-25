import { describe, expect, it } from "vitest";
import { canEditComment, isFixedComment } from "./comments";
import cases from "./fixtures/comments.json";
import type { GitHubComment } from "./types";

describe("isFixedComment（アプリが決まった形で読み取るコメント）", () => {
  it.each(cases)("$name", ({ body, fixed }) => {
    expect(isFixedComment(body)).toBe(fixed);
  });
});

describe("canEditComment（編集できるコメント）", () => {
  const c = (over: Partial<GitHubComment> = {}): GitHubComment => ({ id: 1, body: "届きまs", user: { login: "Me", avatar_url: "" }, created_at: "", updated_at: "", ...over });
  it("自分の、もう送ったコメントだけ", () => {
    expect(canEditComment(c(), "me")).toBe(true);
    expect(canEditComment(c(), "other")).toBe(false);
    expect(canEditComment(c(), "")).toBe(false);
    expect(canEditComment(c({ body: "🆘\n<!-- lm:help -->" }), "me")).toBe(false);
  });
  it("編集して送信待ちのものは、もう一度編集できる。まだ送っていないコメントはできない", () => {
    expect(canEditComment(c({ _pending: true }), "me")).toBe(true);
    expect(canEditComment(c({ id: -1, _pending: true }), "me")).toBe(false);
    expect(canEditComment(c({ id: -5, _sending: true }), "me")).toBe(false);
    expect(canEditComment(c({ id: -5, _failed: "x" }), "me")).toBe(false);
    // ローカルのプロジェクトの、手で書いたファイル（id がない）
    expect(canEditComment(c({ id: -1 }), "me")).toBe(false);
  });
});
