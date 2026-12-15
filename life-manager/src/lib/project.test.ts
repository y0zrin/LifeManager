// UT-51（1.1 単体テスト仕様書）: ローカルのプロジェクトの見分け方（4-2 #157）。UT-50: 出さない画面（4-7 #161）
import { describe, expect, it } from "vitest";
import { hiddenViews, isLocalProject, LOCAL_OWNER, localNameError } from "./project";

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
