import { describe, expect, it } from "vitest";
import { branchNameFor } from "./branchName";
import cases from "./branchName.cases.json";

// UT-152（1.1 単体テスト仕様書）: 題名から作るブランチの名前。コマンド（src-tauri/src/cli/branch.rs）も同じ一覧でテストする
describe("branchNameFor", () => {
  it.each(cases as [number, string, string][])("#%i %s", (number, title, name) => {
    expect(branchNameFor({ number, title })).toBe(name);
  });
});
