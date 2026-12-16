import { describe, expect, it } from "vitest";
import { defaultBranchOf, findWorkStash, myWork, opensFree, parseIssueChoice, syncStep, workStashMessage } from "./workChoice";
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

// UT-79（4-46 #350）: 案A の画面
describe("findWorkStash", () => {
  const stashes = [
    { index: 0, message: "On main: プルの前の変更" },
    { index: 1, message: "On jump: jump の作業中" },
    { index: 2, message: "On jump: 作業中" },
    { index: 3, message: "On jump: jump の作業中" },
    { index: 4, message: "On sound: jump の作業中" },
  ];
  it("そのブランチで、印の付いた退避のうち、いちばん新しいもの", () => {
    expect(findWorkStash(stashes, "jump")?.index).toBe(1);
  });
  it("プルの前の退避や、ほかのブランチの退避は選ばない", () => {
    expect(findWorkStash(stashes, "main")).toBeNull();
    expect(findWorkStash(stashes, "sound")).toBeNull();
    expect(findWorkStash(stashes, "")).toBeNull();
  });
  it("印は日本語のまま", () => {
    expect(workStashMessage("feature/jump")).toBe("feature/jump の作業中");
  });
});

describe("syncStep", () => {
  const file = { path: "a.txt", orig_path: null, staged: "", unstaged: "M", staged_lines: null, unstaged_lines: null } as GitFileChange;
  const base = { files: [] as GitFileChange[], conflicted: false, upstream: "origin/main", ahead: 0, behind: 0 };
  it("競合 → 直す、GitHub に新しいコミット → プル、変更 → コミット、送っていない → プッシュ、なければそろった", () => {
    expect(syncStep({ ...base, conflicted: true, behind: 2, files: [file] }, false, true)).toBe(3);
    expect(syncStep({ ...base, behind: 2, files: [file] }, false, false)).toBe(2);
    expect(syncStep({ ...base, files: [file] }, false, true)).toBe(4);
    expect(syncStep(base, false, true)).toBe(5);
    expect(syncStep(base, false, false)).toBe(6);
  });
  it("ローカルのプロジェクトと上流がないときは、プルを見ない。ローカルはプッシュも見ない", () => {
    expect(syncStep({ ...base, behind: 2 }, true, true)).toBe(6);
    expect(syncStep({ ...base, upstream: null, behind: 2 }, false, false)).toBe(6);
  });
});

describe("myWork", () => {
  const ip = "状態:進行中";
  const mk = (number: number, who: string[], labels: string[]) => ({ number, assignees: who.map((login) => ({ login })), labels: labels.map((name) => ({ name })) });
  const issues = [
    mk(18, ["me"], [ip]),
    mk(11, ["me"], [ip]),
    mk(12, ["you"], [ip]),
    mk(13, ["me"], ["状態:未着手"]),
    mk(14, ["me"], [ip]),
    mk(20, [], []),
  ];
  const onPc = new Set([11, 18, 12, 13]);
  const branchOf = (i: { number: number }) => (onPc.has(i.number) ? `b${i.number}` : null);
  it("自分が担当で進行中、ブランチがこの PC にあるもの。番号の順", () => {
    expect(myWork(issues, "me", null, ip, branchOf).map((i) => i.number)).toEqual([11, 18]);
  });
  it("今のタスクは、条件に合わなくても出す", () => {
    expect(myWork(issues, "me", 20, ip, branchOf).map((i) => i.number)).toEqual([11, 18, 20]);
  });
  it("ログインしていなければ、今のタスクだけ", () => {
    expect(myWork(issues, "", 14, ip, branchOf).map((i) => i.number)).toEqual([14]);
  });
});

describe("defaultBranchOf", () => {
  const st = (branch: string, head: string, default_branch: string | null = null) => ({ branch, head, default_branch });
  it("GitHub の既定のブランチが分かればそれ。分からなければ main、なければ master", () => {
    expect(defaultBranchOf(st("work", "abc1234", "develop"), ["main", "work"])).toBe("develop");
    expect(defaultBranchOf(st("work", "abc1234"), ["main", "work"])).toBe("main");
    expect(defaultBranchOf(st("work", "abc1234"), ["master", "work"])).toBe("master");
    expect(defaultBranchOf(st("work", "abc1234"), ["work"])).toBe("master");
  });
  it("まだコミットがない（git init したばかり）ときは、今のブランチ（6-5 #359）", () => {
    expect(defaultBranchOf(st("main", ""), [])).toBe("main");
    expect(defaultBranchOf(st("trunk", ""), [])).toBe("trunk");
    // ブランチから切り離されていてコミットもないことはないが、そのときは今までどおり
    expect(defaultBranchOf(st("", ""), [])).toBe("master");
  });
});
