import { afterEach, describe, expect, it } from "vitest";
import { cleanNickname, initialOf, nick, nickFull, nickMentions, setNicknames } from "./nickname";

afterEach(() => setNicknames({}));

describe("ニックネーム（#267）", () => {
  it("登録した人はニックネーム、していない人はユーザー名で出す（大文字と小文字は区別しない）", () => {
    setNicknames({ "suzuki-hana": "はな", "Sato-Taro": "さとう" });
    expect(nick("suzuki-hana")).toBe("はな");
    expect(nick("sato-taro")).toBe("さとう");
    expect(nick("tanaka-ken")).toBe("tanaka-ken");
    expect(nickFull("suzuki-hana")).toBe("はな（suzuki-hana）");
    expect(nickFull("tanaka-ken")).toBe("tanaka-ken");
  });

  it("同じニックネームの人や、ほかの人のユーザー名を付けた人は、ユーザー名も並べる", () => {
    setNicknames({ a: "ハナ", b: "ﾊﾅ", c: "d", d: "けん" });
    expect(nick("a")).toBe("ハナ（a）");
    expect(nick("b")).toBe("ﾊﾅ（b）");
    expect(nick("c")).toBe("d（c）");
    expect(nick("d")).toBe("けん");
  });

  it("自分のユーザー名をそのまま付けても、二重に出さない", () => {
    setNicknames({ "sato-taro": "sato-taro" });
    expect(nick("sato-taro")).toBe("sato-taro");
    expect(nickFull("sato-taro")).toBe("sato-taro");
  });

  it("文の中の @ユーザー名 を置き換える（メールアドレスや、登録のない人は変えない）", () => {
    setNicknames({ "suzuki-hana": "はな", alice: "アリス" });
    expect(nickMentions("@suzuki-hana 見て。（@Alice も）")).toBe("@はな 見て。（@アリス も）");
    expect(nickMentions("bob@alice.com @alice/team @alice-b @ken")).toBe("bob@alice.com @alice/team @alice-b @ken");
  });

  it("保存できる形にする", () => {
    expect(["  さとう\n たろう ", "@はな", "＠ ", "a@b"].map(cleanNickname)).toEqual(["さとう たろう", "はな", "", "a@b"]);
  });

  it("頭の 1 文字", () => {
    setNicknames({ a: "はな", b: "🐱ねこ" });
    expect([initialOf("a"), initialOf("b"), initialOf("ken")]).toEqual(["は", "🐱", "K"]);
  });
});
