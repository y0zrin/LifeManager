import { describe, expect, it } from "vitest";
import { opensFree, parseIssueChoice } from "./workChoice";
import type { GitFileChange } from "./types";

// UT-78（4-48 #352）: タスクなし
describe("parseIssueChoice", () => {
  it("覚えた値を読み分ける", () => {
    expect(parseIssueChoice("free")).toBe("free");
    expect(parseIssueChoice("12")).toBe(12);
    expect(parseIssueChoice(null)).toBeNull();
    expect(parseIssueChoice("")).toBeNull();
    expect(parseIssueChoice("abc")).toBeNull();
    expect(parseIssueChoice("1.5")).toBeNull();
  });
});

describe("opensFree", () => {
  const file = { path: ".gitignore", orig_path: null, staged: "", unstaged: "M", staged_lines: null, unstaged_lines: null } as GitFileChange;
  const clean = { files: [] as GitFileChange[], conflicted: false, operation: null, upstream: "origin/main", ahead: 0, behind: 0 };

  it("そろっていれば、タスクなしで開かない", () => {
    expect(opensFree(clean, false)).toBe(false);
    expect(opensFree(clean, true)).toBe(false);
  });

  it("変更・競合・マージの途中があれば、タスクなしで開く（ローカルのプロジェクトも）", () => {
    for (const local of [false, true]) {
      expect(opensFree({ ...clean, files: [file] }, local)).toBe(true);
      expect(opensFree({ ...clean, conflicted: true }, local)).toBe(true);
      expect(opensFree({ ...clean, operation: "merge" }, local)).toBe(true);
      expect(opensFree({ ...clean, operation: "rebase" }, local)).toBe(true);
    }
  });

  it("GitHub に新しいコミット・送っていないコミットがあれば開く。ローカルのプロジェクトと、上流がないときは見ない", () => {
    expect(opensFree({ ...clean, behind: 2 }, false)).toBe(true);
    expect(opensFree({ ...clean, ahead: 1 }, false)).toBe(true);
    expect(opensFree({ ...clean, behind: 2, ahead: 1 }, true)).toBe(false);
    expect(opensFree({ ...clean, upstream: null, ahead: 3 }, false)).toBe(false);
  });
});
