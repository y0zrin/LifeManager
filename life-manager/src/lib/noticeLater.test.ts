import { describe, expect, it } from "vitest";
import { addLater, LATER_MS, takeDue } from "./noticeLater";
import type { Notice } from "./notices";

const notice = (key: string, repo = "o/r"): Notice => ({ id: key, key, kind: "comment", icon: "💬", tone: "", title: key, at: "2026-12-25T04:00:00Z", repo });

describe("1 時間後に出す（#591）", () => {
  it("1 時間たつまでは出さない。もう一度押すと、その時から数える", () => {
    let list = addLater([], notice("comment:1"), 0);
    expect(takeDue(list, LATER_MS - 1, () => "show")).toEqual({ show: [], rest: list });
    list = addLater(list, notice("comment:1"), 1000);
    expect(list).toHaveLength(1);
    expect(takeDue(list, LATER_MS, () => "show").show).toHaveLength(0);
    expect(takeDue(list, LATER_MS + 1000, () => "show")).toEqual({ show: [notice("comment:1")], rest: [] });
  });

  it("用が済んだ通知は出さずに捨て、読み込み中は待つ", () => {
    const list = [...["a", "b", "c"].map((k) => ({ due: 0, notice: notice(k) }))];
    const state = (n: Notice) => (n.key === "a" ? "gone" : n.key === "b" ? "wait" : "show");
    const { show, rest } = takeDue(list, 1, state);
    expect([show.map((n) => n.key), rest.map((l) => l.notice.key)]).toEqual([["c"], ["b"]]);
  });

  it("ほかのリポジトリの同じ鍵は、別の通知", () => {
    expect(addLater(addLater([], notice("review:1"), 0), notice("review:1", "o/other"), 0)).toHaveLength(2);
  });
});
