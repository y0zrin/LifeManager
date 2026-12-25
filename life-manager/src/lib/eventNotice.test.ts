import { beforeEach, describe, expect, it, vi } from "vitest";

const sent = vi.hoisted(() => vi.fn((_cmd: string, _args: Record<string, unknown>) => Promise.resolve()));
vi.mock("./invoke", () => ({ invoke: sent }));

import { notifyPullMerged, notifyPullOpened, notifyRelease, notifyReviewed, setEventNotifier } from "./eventNotice";
import { buildNotice } from "./noticeText";
import type { EventNotice } from "./types";

const pull = { number: 21, title: "ステージ 1 の背景", html_url: "https://github.com/o/r/pull/21", draft: false, user: { login: "sota", avatar_url: "" } };
const cards = () => sent.mock.calls.map(([, args]) => (args.notice as EventNotice).card);

beforeEach(() => {
  sent.mockClear();
  setEventNotifier("o", "r", (event, title, text, more) => (event === "release" ? null : buildNotice(more?.event ?? event, { title, text, url: more?.url }, { login: "ken", avatar: "" })));
});

describe("プルリクとリリースの通知（#587）", () => {
  it("作成とレビューの依頼を、プルリクへのリンクを付けて送る", () => {
    notifyPullOpened("o", "r", pull, ["hana"]);
    expect(sent).toHaveBeenCalledWith("send_event_notice", expect.objectContaining({ owner: "o", repo: "r", number: 21 }));
    expect(cards().map((c) => [c.event, c.text, c.url])).toEqual([
      ["pull_opened", "プルリクを作成しました", pull.html_url],
      ["review_requested", "hana にレビューを依頼しました", pull.html_url],
    ]);
  });

  it("マージには、一緒に終わったタスクを書く", () => {
    notifyPullMerged("o", "r", pull, [12, 13]);
    expect(cards()[0].text).toBe("マージしました（#12、#13 も完了）");
  });

  it("レビューの相手と、文の中で呼んだ人を渡す（#589）", () => {
    const calls: (string[] | undefined)[] = [];
    setEventNotifier("o", "r", (_event, _title, _text, more) => (calls.push(more?.calls), null));
    notifyPullOpened("o", "r", pull, ["hana", "ken"]);
    notifyReviewed("o", "r", pull, "COMMENT", "@hana もみてください `@ken`\n> @taro 前の文");
    notifyPullMerged("o", "r", pull, []);
    expect(calls).toEqual([undefined, ["hana", "ken"], ["sota", "hana"], undefined]);
  });

  it("レビューの結果と、書いた文", () => {
    notifyReviewed("o", "r", pull, "REQUEST_CHANGES", "色を直してください");
    notifyReviewed("o", "r", pull, "APPROVE", "");
    expect(cards().map((c) => [c.icon, c.text])).toEqual([
      ["📝", "修正を依頼しました\n色を直してください"],
      ["👍", "承認しました"],
    ]);
  });

  it("送らない設定の時と、ほかのリポジトリへ切り替えた後は送らない", () => {
    notifyRelease("o", "r", { name: "1.0", tag_name: "v1", body: "", html_url: "" });
    notifyPullMerged("o", "other", pull, []);
    expect(sent).not.toHaveBeenCalled();
  });
});
