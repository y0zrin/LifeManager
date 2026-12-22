// UT-111（1.1 単体テスト仕様書）: ローカルのプロジェクトを開いているときの「今のアカウント」（7-21）
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "./invoke";
import { currentAccount } from "./auth";

vi.mock("./invoke", () => ({ invoke: vi.fn() }));
const invoked = vi.mocked(invoke);

/** 鍵の有無と、鍵を確かめた答えを決める */
function tokens(hasDefault: boolean, login: string | Error) {
  invoked.mockImplementation(async (cmd: string) => {
    if (cmd === "token_overview") return { has_default: hasDefault, default_kind: null, projects: [] };
    if (login instanceof Error) throw login;
    return { login };
  });
}

describe("currentAccount", () => {
  // 値を返すと、vitest が後始末の関数として呼ぶので、返さない
  beforeEach(() => {
    invoked.mockReset();
  });

  it("GitHub のプロジェクトでは、画面の「自分」がそのままアカウント（鍵は確かめない）", async () => {
    expect(await currentAccount(false, "y0zrin")).toBe("y0zrin");
    expect(invoked).not.toHaveBeenCalled();
  });

  it("ローカルのプロジェクトでは、git の名前ではなく、鍵のアカウント", async () => {
    tokens(true, "y0zrin");
    expect(await currentAccount(true, "山中優介")).toBe("y0zrin");
  });

  it("ローカルのプロジェクトで鍵がなければ、アカウントなし", async () => {
    tokens(false, new Error("呼ばない"));
    expect(await currentAccount(true, "山中優介")).toBeNull();
  });

  it("鍵はあるのに確かめられないときはエラー（git の名前でしまわない）", async () => {
    tokens(true, new Error("つながりません"));
    await expect(currentAccount(true, "山中優介")).rejects.toThrow("つながりません");
  });
});
