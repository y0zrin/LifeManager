import { describe, expect, it } from "vitest";
import { memoButtonFrom } from "./useDisplaySettings";

describe("memoButtonFrom", () => {
  it("はじめは、PC は上のバー、スマホは右下", () => {
    expect(memoButtonFrom({}, false)).toBe("bar");
    expect(memoButtonFrom({ memoButton: "どこか" }, false)).toBe("bar");
    expect(memoButtonFrom({}, true)).toBe("bottom-right");
  });
  it("前の版で左下だった PC は上のバーへ。ほかの場所はそのまま", () => {
    expect(memoButtonFrom({ memoButton: "bottom-left" }, false)).toBe("bar");
    expect(memoButtonFrom({ memoButton: "top-left" }, false)).toBe("top-left");
    expect(memoButtonFrom({ memoButton: "hidden" }, false)).toBe("hidden");
    expect(memoButtonFrom({ memoButton: "bottom-left" }, true)).toBe("bottom-left");
  });
  it("移した後に左下を選び直したら、左下のまま", () => {
    expect(memoButtonFrom({ memoButton: "bottom-left", form: 2 }, false)).toBe("bottom-left");
  });
});
