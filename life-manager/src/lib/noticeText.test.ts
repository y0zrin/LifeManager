import { afterEach, describe, expect, it } from "vitest";
import { setNicknames } from "./nickname";
import { buildNotice, createdText, excerpt, newAssignees, statusText, todoText, updatedText } from "./noticeText";
import type { GitHubIssue } from "./types";

afterEach(() => setNicknames({}));

const me = { login: "tanaka-ken", avatar: "https://avatars.githubusercontent.com/u/3" };

describe("Discord に送る通知の中身（#586）", () => {
  it("操作した人の名前とアイコン、タスクの題、したことが入る", () => {
    setNicknames({ "tanaka-ken": "けん" });
    const n = buildNotice("issue_closed", { title: "敵の AI", text: "完了しました" }, me);
    expect(n.message).toBe("✅ {issue} 敵の AI: 完了しました");
    expect(n.card).toEqual({ event: "issue_closed", icon: "✅", title: "敵の AI", text: "完了しました", who: "けん", login: "tanaka-ken", avatar: me.avatar, url: "", everyone: false, calls: [] });
  });

  it("まぎらわしい名前には、画面の言語に関係なく日本語の形でユーザー名を付ける", () => {
    setNicknames({ "tanaka-ken": "けん", "sato-ken": "けん" });
    expect(buildNotice("issue_closed", { title: "", text: "" }, me).card.who).toBe("けん（tanaka-ken）");
    expect(buildNotice("issue_closed", { title: "", text: "" }, { login: "", avatar: "" }).card.who).toBe("");
  });

  it("コメントは、見えない印を除いて、画像とチェックを読める形にする", () => {
    expect(excerpt("🆘 助けて\n<!-- lm:help -->\n\n\n\nプッシュできません")).toBe("🆘 助けて\n\nプッシュできません");
    expect(excerpt("![画面](https://x/y.png)\n![](a.png)\n<img src=\"a\" width=3>")).toBe("🖼 画面\n🖼 画像\n🖼 画像");
    expect(excerpt("- [ ] まだ\r\n- [x] 済み")).toBe("☐ まだ\n☑ 済み");
  });

  it("コメントの @ は、ニックネームにする", () => {
    setNicknames({ "suzuki-hana": "はな" });
    expect(excerpt("@suzuki-hana 見ました。@sato-taro も a@suzuki-hana.jp も")).toBe("@はな 見ました。@sato-taro も a@suzuki-hana.jp も");
  });

  it("新しく担当になった人だけを選ぶ", () => {
    const before = { assignees: [{ login: "Sato-Taro", avatar_url: "" }] } as Pick<GitHubIssue, "assignees">;
    expect(newAssignees(before, ["sato-taro", "suzuki-hana"])).toEqual(["suzuki-hana"]);
    expect(newAssignees(before, undefined)).toEqual([]);
    expect(newAssignees(undefined, ["suzuki-hana"])).toEqual(["suzuki-hana"]);
  });

  it("長いコメントは切り、コードの途中なら閉じる", () => {
    expect(excerpt("あ".repeat(600))).toBe(`${"あ".repeat(500)}…`);
    const long = excerpt("```ts\n" + Array.from({ length: 30 }, (_, i) => `const a${i} = 1;`).join("\n") + "\n```");
    expect(long.endsWith("…\n```")).toBe(true);
    expect(long.split("\n").length).toBe(13);
    expect(excerpt("👍".repeat(500))).toBe("👍".repeat(500));
  });

  it("状態と Todo", () => {
    expect(statusText("状態:未着手", "状態:進行中")).toBe("未着手 → 進行中");
    expect(statusText(undefined, "")).toBe("未分類 → 未分類");
    expect(todoText("- [x] a\n- [ ] b\n- [X] c")).toBe("Todo 2 / 3");
    expect(todoText("なし")).toBe("");
  });

  it("作った時は、ほかの人を担当にした時だけ担当を出す", () => {
    setNicknames({ "suzuki-hana": "はな" });
    expect(createdText("作成しました", ["suzuki-hana", "tanaka-ken"], "Tanaka-Ken")).toBe("作成しました\n担当: はな");
    expect(createdText("作成しました", ["tanaka-ken"], "tanaka-ken")).toBe("作成しました");
    expect(createdText("作成しました", null, "tanaka-ken")).toBe("作成しました");
  });

  it("編集は、変わった所だけを出す", () => {
    setNicknames({ "suzuki-hana": "はな" });
    const before = {
      title: "BGM", body: "本文\n<!-- gantt:2026-12-01/2026-12-05 -->", labels: [{ name: "種別:イシュー", color: "" }, { name: "優先:低", color: "" }],
      assignees: [{ login: "tanaka-ken", avatar_url: "" }], milestone: null,
    } as unknown as GitHubIssue;
    const ms = [{ number: 2, title: "β版" }];
    expect(updatedText(before, { title: "BGM", body: before.body!, labels: ["優先:低", "種別:イシュー"], assignees: ["tanaka-ken"], milestone: null }, ms)).toBe("");
    expect(updatedText(before, { title: "タイトルの BGM", assignees: ["tanaka-ken", "suzuki-hana"], milestone: 2, labels: ["種別:イシュー", "優先:高"] }, ms)).toBe(
      "題を変更しました（前の題: BGM）\n担当: tanaka-ken、はな\nマイルストーン: β版\nラベル: ＋優先:高　－優先:低",
    );
    expect(updatedText(before, { body: "本文\n<!-- gantt:2026-12-02/2026-12-06 -->" }, ms)).toBe("日程や進み具合を変更しました");
    expect(updatedText(before, { body: "別の本文" }, ms)).toBe("本文を変更しました");
    expect(updatedText(before, { assignees: [] }, ms)).toBe("担当を外しました");
    expect(updatedText({ ...before, milestone: { number: 2, title: "β版" } } as GitHubIssue, { milestone: null }, ms)).toBe("マイルストーンを外しました");
  });
});
