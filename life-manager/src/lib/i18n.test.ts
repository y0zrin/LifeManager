// UT-167（1.1.1 単体テスト仕様書）: 訳した文を、元の日本語に戻す
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { jaOf, loadLanguage, tr } from "./i18n";
import { phoneNotice } from "./statusLine";

describe("jaOf（英語）", () => {
  beforeAll(() => loadLanguage("en"));
  afterAll(() => loadLanguage("ja"));

  it("訳した文は、元の日本語に戻る", () => {
    expect(jaOf(tr("設定"))).toBe("設定");
  });

  it("訳が空の文を使っても、空の知らせは空のままにする", () => {
    expect(tr("個")).toBe("");
    expect(jaOf("")).toBe("");
    expect(phoneNotice("")).toBe(null);
  });
});
