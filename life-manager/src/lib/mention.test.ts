// コメントの欄の @ の候補（#565）
import { afterEach, describe, expect, it } from "vitest";
import { applyMention, mentionAt, mentionCandidates, withMention } from "./mention";
import { setNicknames } from "./nickname";

const team = ["suzuki-hana", "tanaka-ken", "kenji2"].map((login) => ({ login }));
const names = (query: string, first?: string[]) => mentionCandidates(query, team, first).map((p) => p.login);
const at = (text: string) => mentionAt(text, text.length);

afterEach(() => setNicknames({}));

describe("mentionAt", () => {
  it("カーソルのすぐ前の @ を見つける。全角・日本語のすぐあとでもよい", () => {
    expect(at("@")).toEqual({ start: 0, end: 1, query: "" });
    expect(at("見て @ke")).toEqual({ start: 3, end: 6, query: "ke" });
    expect(at("見て＠けん")).toEqual({ start: 2, end: 5, query: "けん" });
    expect(mentionAt("@ke どう？", 3)).toEqual({ start: 0, end: 3, query: "ke" });
  });

  it("空白のあと・メールアドレス・@ のない文では出さない", () => {
    expect(at("@ken どう")).toBeNull();
    expect(at("@ken\n")).toBeNull();
    expect(at("bob@ali")).toBeNull();
    expect(at("@@ken")).toBeNull();
    expect(at("こんにちは")).toBeNull();
    expect(at("")).toBeNull();
  });
});

describe("mentionCandidates", () => {
  it("ユーザー名とニックネームの両方で探し、頭から合う人を先に出す", () => {
    setNicknames({ "suzuki-hana": "はな", "tanaka-ken": "ケン" });
    expect(names("ken")).toEqual(["kenji2", "tanaka-ken"]);
    expect(names("はな")).toEqual(["suzuki-hana"]);
    expect(names("けん")).toEqual(["tanaka-ken"]);
    expect(names("ＫＥＮＪＩ")).toEqual(["kenji2"]);
    expect(names("ない")).toEqual([]);
  });

  it("変換の途中の英字が後ろに残っていても探せる", () => {
    setNicknames({ "tanaka-ken": "けん" });
    expect(names("けｎ")).toEqual(["tanaka-ken"]);
  });

  it("何も入力していない時は全員。この会話にいる人を先に出す", () => {
    expect(names("")).toEqual(["suzuki-hana", "tanaka-ken", "kenji2"]);
    expect(names("", ["Tanaka-Ken", "someone"])).toEqual(["tanaka-ken", "suzuki-hana", "kenji2"]);
  });
});

describe("applyMention", () => {
  it("ユーザー名と空白を入れ、カーソルを空白のあとに置く", () => {
    const token = mentionAt("見て＠けん", 5)!;
    expect(applyMention("見て＠けん", token, "tanaka-ken")).toEqual({ text: "見て@tanaka-ken ", caret: 14 });
  });

  it("続きの文は残し、空白は重ねない", () => {
    expect(applyMention("@ke どう？", mentionAt("@ke どう？", 3)!, "ken")).toEqual({ text: "@ken どう？", caret: 5 });
    expect(applyMention("@keどう？", mentionAt("@keどう？", 3)!, "ken")).toEqual({ text: "@ken どう？", caret: 5 });
  });
});

describe("withMention（返事の書き始め）", () => {
  it("頭に @ を入れ、書きかけの文は残す。もう呼んでいれば重ねない", () => {
    expect(withMention("", "tanaka-ken")).toBe("@tanaka-ken ");
    expect(withMention("どう？", "tanaka-ken")).toBe("@tanaka-ken どう？");
    expect(withMention("@Tanaka-Ken どう？", "tanaka-ken")).toBe("@Tanaka-Ken どう？");
    expect(withMention("どう？", "github-actions[bot]")).toBe("どう？");
    expect(withMention("@tanaka-ken2 どう？", "tanaka-ken")).toBe("@tanaka-ken @tanaka-ken2 どう？");
  });
});
