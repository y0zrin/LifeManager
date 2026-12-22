import { describe, expect, it } from "vitest";
import { applyMergeFill, findPoppedStash, isNotRepoError, pullBlockedFiles, stashPopFailure } from "./git";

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

// UT-91: 戻してぶつかった退避を探す（6-15 #391）
describe("findPoppedStash", () => {
  const stashes = [
    { index: 0, message: "On main: 作業中", date: "2026-12-17T10:00:00+09:00", files: 1 },
    { index: 1, message: "On main: 作業中", date: "2026-12-16T09:00:00+09:00", files: 2 },
    { index: 2, message: "On feature: プルの前の変更", date: "2026-12-15T08:00:00+09:00", files: 1 },
  ];

  it("手で戻したもの（日時あり）は、文と日時の両方が同じものを探す", () => {
    expect(findPoppedStash(stashes, { message: "On main: 作業中", date: "2026-12-16T09:00:00+09:00" })?.index).toBe(1);
  });

  it("日時が合わなければ見つからない（別の退避を消さない）", () => {
    expect(findPoppedStash(stashes, { message: "On main: 作業中", date: "2026-12-14T09:00:00+09:00" })).toBeNull();
  });

  it("プルや札の切り替えで戻したもの（日時なし）は、今までどおり文の終わりで探す", () => {
    expect(findPoppedStash(stashes, { message: "プルの前の変更" })?.index).toBe(2);
    expect(findPoppedStash(stashes, { message: "なし" })).toBeNull();
  });
});

// UT-92: 退避を戻せなかったわけを日本語にする（6-16 #393）
describe("stashPopFailure", () => {
  it("退避していた新しいファイルと同じ名前のファイルがある", () => {
    const m = "it48.txt already exists, no checkout\nmenu.txt already exists, no checkout\nerror: could not restore untracked files from stash\n（変更は stash@{0} に退避してあります。「退避中」から戻せます）";
    expect(stashPopFailure(m)).toBe(
      "退避していた新しいファイル（it48.txt、menu.txt）と同じ名前のファイルが、もうフォルダにあるので戻せませんでした。そのファイルを消すか名前を変えてから、「退避中」から戻します",
    );
  });

  it("今の変更が退避の中身で上書きされる", () => {
    const m = "error: Your local changes to the following files would be overwritten by merge:\n\tshared.txt\nPlease commit your changes or stash them before you merge.\nAborting\nThe stash entry is kept in case you need it again.";
    expect(stashPopFailure(m)).toBe("今の変更（shared.txt）が退避の中身で上書きされるので、戻せませんでした。先にコミットするか退避してから、「退避中」から戻します");
  });

  it("追加していないファイルの上書き（プルでも出る）と、ほかの失敗は null", () => {
    expect(stashPopFailure("error: The following untracked working tree files would be overwritten by merge:\n\ta.txt\nAborting")).toBeNull();
    expect(stashPopFailure("fatal: not a git repository")).toBeNull();
  });
});

// UT-96（6-26 #403）
describe("applyMergeFill", () => {
  const msg = "Merge branch 'feature' into main";
  const draft = { summary: "", body: "", mergeFill: null as string | null };

  it("マージの途中になったら、空の要約にマージの文を入れて覚える。そのあとは変えない", () => {
    const filled = applyMergeFill(draft, msg);
    expect(filled).toEqual({ summary: msg, body: "", mergeFill: msg });
    expect(applyMergeFill(filled!, msg)).toBeNull();
    // 消したら、そのマージの間はもう入れない
    expect(applyMergeFill({ ...filled!, summary: "" }, msg)).toBeNull();
    // 書いてあった要約は変えない
    expect(applyMergeFill({ ...draft, summary: "自分の要約" }, msg)).toEqual({ summary: "自分の要約", body: "", mergeFill: msg });
  });

  it("マージが終わった（中止した）ら、要約が入れた文のままなら消す", () => {
    expect(applyMergeFill({ ...draft, summary: msg, mergeFill: msg }, null)).toEqual({ summary: "", body: "", mergeFill: null });
    expect(applyMergeFill({ ...draft, summary: "直した要約", mergeFill: msg }, null)).toEqual({ summary: "直した要約", body: "", mergeFill: null });
    expect(applyMergeFill(draft, null)).toBeNull();
  });

  it("別のマージに変わったら、入れた文のままの要約を今のマージの文にする", () => {
    const other = "Merge branch 'other' into main";
    expect(applyMergeFill({ ...draft, summary: msg, mergeFill: msg }, other)).toEqual({ summary: other, body: "", mergeFill: other });
    expect(applyMergeFill({ ...draft, summary: "直した要約", mergeFill: msg }, other)).toEqual({ summary: "直した要約", body: "", mergeFill: other });
  });
});

// UT-105（7-3 #415）: git のエラーが「git のリポジトリでない」か
describe("isNotRepoError", () => {
  it("git init していないフォルダのエラーを見分ける", () => {
    expect(isNotRepoError("fatal: not a git repository (or any of the parent directories): .git")).toBe(true);
    expect(isNotRepoError("fatal: Not a git repository: 'D:/works/game/.git'")).toBe(true);
  });

  it("ほかのエラーや、空のときは見分けない", () => {
    expect(isNotRepoError("fatal: unable to access 'https://github.com/a/b.git/': Could not resolve host")).toBe(false);
    expect(isNotRepoError("")).toBe(false);
    expect(isNotRepoError(null)).toBe(false);
  });
});
