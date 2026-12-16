import { describe, expect, it } from "vitest";
import { pullBlockedFiles } from "./git";

// UT-76（4-47 #351）: プルが「この PC の変更が上書きされる」で止まったときのファイル
describe("pullBlockedFiles", () => {
  it("変えたファイルが上書きされるとき、そのファイルを返す", () => {
    const message = [
      "error: Your local changes to the following files would be overwritten by merge:",
      "\t.gitignore",
      "Please commit your changes or stash them before you merge.",
      "Aborting",
      "Merge with strategy ort failed.",
    ].join("\n");
    expect(pullBlockedFiles(message)).toEqual([".gitignore"]);
  });

  it("ファイルが 2 つ・改行が CRLF・checkout のときも読める", () => {
    const message = [
      "error: Your local changes to the following files would be overwritten by checkout:",
      "\t.gitignore",
      "\tProjectSettings/ProjectSettings.asset",
      "Please commit your changes or stash them before you switch branches.",
    ].join("\r\n");
    expect(pullBlockedFiles(message)).toEqual([".gitignore", "ProjectSettings/ProjectSettings.asset"]);
  });

  it("まだ追加していないファイルが上書きされるときも読める", () => {
    const message = [
      "error: The following untracked working tree files would be overwritten by merge:",
      "\tstage.csv",
      "Please move or remove them before you merge.",
      "Aborting",
    ].join("\n");
    expect(pullBlockedFiles(message)).toEqual(["stage.csv"]);
  });

  it("両方が出たときは、両方のファイルを返す", () => {
    const message = [
      "error: Your local changes to the following files would be overwritten by merge:",
      "\ta.txt",
      "Please commit your changes or stash them before you merge.",
      "error: The following untracked working tree files would be overwritten by merge:",
      "\tb.txt",
      "Please move or remove them before you merge.",
    ].join("\n");
    expect(pullBlockedFiles(message)).toEqual(["a.txt", "b.txt"]);
  });

  it("ほかの止まり方は null", () => {
    expect(pullBlockedFiles(" ! [rejected]        main -> main (fetch first)\nerror: failed to push some refs")).toBeNull();
    expect(pullBlockedFiles("fatal: unable to access 'https://github.com/a/b.git/': Could not resolve host: github.com")).toBeNull();
    expect(pullBlockedFiles("CONFLICT (content): Merge conflict in shared.txt\nAutomatic merge failed; fix conflicts and then commit the result.")).toBeNull();
    expect(pullBlockedFiles("")).toBeNull();
  });
});
