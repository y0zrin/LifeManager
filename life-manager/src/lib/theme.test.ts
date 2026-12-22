// UT-125（1.1 単体テスト仕様書）: テーマを足したときの、色と画面の決め忘れを見つける
import { describe, expect, it } from "vitest";
import { THEMES } from "./theme";

// vitest は CSS の中身を空にして読むので、ファイルから直に読む（node の型は入れていないので、使う形だけ書く）
const { readFileSync } = (await import("node:fs" as string)) as { readFileSync(file: URL, encoding: "utf-8"): string };
const css = readFileSync(new URL("../App.css", import.meta.url), "utf-8").replace(/\r\n/g, "\n");

/** 名前の付いた場所の、最初のかたまりで決めている変数 */
function varsOf(head: string): string[] {
  const from = css.indexOf(`${head} {\n`);
  if (from < 0) return [];
  return [...css.slice(from, css.indexOf("\n}", from)).matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]).sort();
}

const dark = varsOf(':root[data-theme="night"]');

describe("テーマ", () => {
  it("ナイトの色の変数を読めている", () => {
    expect(dark.length).toBeGreaterThan(90);
  });

  it.each(THEMES.filter((t) => t.key !== "chalk").map((t) => t.key))("%s は、色の変数を全部決めている", (key) => {
    const own = new Set(varsOf(`:root[data-theme="${key}"]`));
    expect(dark.filter((v) => !own.has(v))).toEqual([]);
  });

  it.each(THEMES.map((t) => t.key))("%s は、ボード・机・カード・ミニの画面の見た目がある", (key) => {
    expect(css).toContain(`.bd-wall.look-${key}`);
    expect(css).toContain(`.desk-${key}`);
    expect(varsOf(`.theme-card--${key}`)).toContain("--tc-accent");
    expect(varsOf(`.tm--${key}`)).toContain("--tm-board");
  });

  it("名前と説明が全部にあり、重ならない", () => {
    expect(new Set(THEMES.map((t) => t.label)).size).toBe(THEMES.length);
    for (const t of THEMES) expect(t.about.length).toBeGreaterThan(0);
  });
});
