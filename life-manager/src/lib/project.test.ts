// UT-51（1.1 単体テスト仕様書）: ローカルのプロジェクトの見分け方（4-2 #157）。UT-50: 出さない画面（4-7 #161）。UT-82: 切り替えたときの自分（6-3 #357）
import { describe, expect, it } from "vitest";
import { brokenNotice, followMeAssignees, followMeFilter, hiddenViews, isLocalProject, LOCAL_OWNER, localNameError, projectName } from "./project";

describe("isLocalProject", () => {
  it("owner が _local のときだけ true", () => {
    expect(isLocalProject(LOCAL_OWNER)).toBe(true);
    expect(isLocalProject({ owner: "_local" })).toBe(true);
    expect(isLocalProject("y0zrin")).toBe(false);
    expect(isLocalProject({ owner: "local" })).toBe(false);
    expect(isLocalProject({ owner: "_LOCAL" })).toBe(false);
    expect(isLocalProject("")).toBe(false);
    expect(isLocalProject(null)).toBe(false);
    expect(isLocalProject(undefined)).toBe(false);
  });
});

describe("hiddenViews", () => {
  it("ローカルのときヒストリー・プルリク・Actions・リリースを返し、GitHub のときは空", () => {
    expect([...hiddenViews(true)].sort()).toEqual(["actions", "activity", "pulls", "releases"]);
    expect(hiddenViews(false)).toEqual([]);
  });
});

describe("localNameError", () => {
  it("空とファイル名に使えない字を断る", () => {
    expect(localNameError("action-game")).toBeNull();
    expect(localNameError("ゲーム 2")).toBeNull();
    expect(localNameError("  ")).toBe("プロジェクトの名前を入れてください");
    expect(localNameError("a/b")).toContain("は使えません");
    expect(localNameError("a:b")).toContain("は使えません");
    expect(localNameError("..")).toContain("「.」");
    expect(localNameError("v1.0 game")).toBeNull();
  });
});

describe("followMeFilter・followMeAssignees（6-3 #357）", () => {
  it("前の自分を指していたら、今の自分にする", () => {
    expect(followMeFilter("y0zrin", "y0zrin", "山中優介")).toBe("山中優介");
    expect(followMeAssignees(["y0zrin"], "y0zrin", "山中優介")).toEqual(["山中優介"]);
  });
  it("名前を読み終える前（自分がまだない）の初めの値も、今の自分にする", () => {
    expect(followMeFilter("", "", "y0zrin")).toBe("y0zrin");
    expect(followMeAssignees([], "", "y0zrin")).toEqual(["y0zrin"]);
  });
  it("ほかの人・だれでも・何人か選んでいたら、そのまま", () => {
    expect(followMeFilter("baba", "y0zrin", "山中優介")).toBe("baba");
    expect(followMeFilter("", "y0zrin", "山中優介")).toBe("");
    expect(followMeAssignees(["y0zrin", "baba"], "y0zrin", "山中優介")).toEqual(["y0zrin", "baba"]);
    expect(followMeAssignees([], "y0zrin", "山中優介")).toEqual([]);
  });
});

describe("brokenNotice（6-4 #358）", () => {
  it("移したファイルを、データのフォルダからのパスで並べる", () => {
    expect(brokenNotice(["tasks/3/task.md"])).toBe("読めなかったファイルを broken に移しました: tasks/3/task.md");
    expect(brokenNotice(["tasks/3/task.md", "labels.yaml"])).toBe("読めなかったファイルを broken に移しました: tasks/3/task.md、labels.yaml");
  });
});

// UT-101: 画面に出すプロジェクトの名前（7-5 #417）
describe("projectName", () => {
  it("ローカルのプロジェクトは名前だけ（_local/ を付けない）", () => {
    expect(projectName(LOCAL_OWNER, "ST 作品")).toBe("ST 作品");
  });

  it("GitHub のプロジェクトは owner/repo", () => {
    expect(projectName("y0zrin3", "LMTest")).toBe("y0zrin3/LMTest");
  });
});
