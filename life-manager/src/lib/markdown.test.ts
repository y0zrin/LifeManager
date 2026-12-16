import { describe, expect, it } from "vitest";
import { parseInline, parseMarkdown, toggleTaskAt, type Block, type Inline } from "./markdown";

const text = (v: string): Inline => ({ t: "text", v });

/** かたまりの中の、チェックの付いた項目を、出てくる順に全部 */
function tasks(blocks: Block[]): { checked: boolean; index: number | null; text: string }[] {
  const out: { checked: boolean; index: number | null; text: string }[] = [];
  const walk = (bs: Block[]) => {
    for (const b of bs) {
      if (b.t === "list")
        for (const it of b.items) {
          if (it.task) {
            const p = it.blocks[0];
            out.push({ ...it.task, text: p?.t === "p" ? p.c.map((n) => (n.t === "text" ? n.v : "")).join("") : "" });
          }
          walk(it.blocks);
        }
      if (b.t === "quote") walk(b.blocks);
    }
  };
  walk(blocks);
  return out;
}

// UT-69
describe("parseMarkdown（かたまり）", () => {
  it("見出し・段落・線に分ける。段落の中の改行はそのまま改行にする", () => {
    expect(parseMarkdown("## 起きること\n坂の上で\n抜ける\n\n---\n#12 の件")).toEqual([
      { t: "heading", level: 2, c: [text("起きること")] },
      { t: "p", c: [text("坂の上で"), { t: "br" }, text("抜ける")] },
      { t: "hr" },
      { t: "p", c: [{ t: "issue", n: 12 }, text(" の件")] },
    ]);
  });

  it("下に === か --- を引いた行は見出しにする", () => {
    expect(parseMarkdown("題\n===\n小見出し\n---")).toEqual([
      { t: "heading", level: 1, c: [text("題")] },
      { t: "heading", level: 2, c: [text("小見出し")] },
    ]);
  });

  it("入れ子の箇条書きと、始まりの数のある番号", () => {
    const [list, ol] = parseMarkdown("- A\n  - A1\n  - A2\n- B\n\n3. 三\n4. 四");
    expect(list).toEqual({
      t: "list",
      ordered: false,
      start: 1,
      items: [
        {
          task: null,
          blocks: [
            { t: "p", c: [text("A")] },
            {
              t: "list",
              ordered: false,
              start: 1,
              items: [
                { task: null, blocks: [{ t: "p", c: [text("A1")] }] },
                { task: null, blocks: [{ t: "p", c: [text("A2")] }] },
              ],
            },
          ],
        },
        { task: null, blocks: [{ t: "p", c: [text("B")] }] },
      ],
    });
    expect(ol).toMatchObject({ t: "list", ordered: true, start: 3, items: [{}, {}] });
  });

  it("空の行をはさんでも、同じ形の項目なら 1 つの箇条書き。記号が変われば別の箇条書き", () => {
    const blocks = parseMarkdown("- A\n\n- B\n* C");
    expect(blocks).toHaveLength(2);
    expect(blocks[0]).toMatchObject({ t: "list", items: [{}, {}] });
  });

  it("「2026. 年」のような行は、段落の途中では番号にしない", () => {
    expect(parseMarkdown("今年は\n2026. 年")).toEqual([{ t: "p", c: [text("今年は"), { t: "br" }, text("2026. 年")] }]);
  });

  it("引用（下げずに続けた行も引用に入れる）", () => {
    expect(parseMarkdown("> 前に書いた\n続き\n\nあと")).toEqual([
      { t: "quote", blocks: [{ t: "p", c: [text("前に書いた"), { t: "br" }, text("続き")] }] },
      { t: "p", c: [text("あと")] },
    ]);
  });

  it("コードのかたまり（``` と ~~~・言語の名前・中は読まない・閉じていなければ最後まで）", () => {
    expect(parseMarkdown("```csharp\nvoid A() { **x** }\n<!-- y -->\n```\n~~~\n# not heading")).toEqual([
      { t: "code", lang: "csharp", v: "void A() { **x** }" },
      { t: "code", lang: "", v: "# not heading" },
    ]);
  });

  it("表（列のそろえ・\\| ・列の数をそろえる）", () => {
    expect(parseMarkdown("| 場所 | 回数 |\n|:--|--:|\n| 坂\\|上 | 5 |\n| 平ら |")).toEqual([
      {
        t: "table",
        align: ["left", "right"],
        head: [[text("場所")], [text("回数")]],
        rows: [
          [[text("坂|上")], [text("5")]],
          [[text("平ら")], []],
        ],
      },
    ]);
  });

  it("表の列のそろえは、中央とそろえなしも読む", () => {
    expect(parseMarkdown("| a | b |\n|:-:|---|\n| 1 | 2 |")[0]).toMatchObject({ t: "table", align: ["center", null] });
  });

  it("段落のすぐ下から始まる表も読む", () => {
    expect(parseMarkdown("結果:\n| a | b |\n|---|---|\n| 1 | 2 |").map((b) => b.t)).toEqual(["p", "table"]);
  });

  it("<!-- --> を外す。コメントだけの行は、行ごと外す（何行にまたがっても）", () => {
    expect(parseMarkdown("本文<!-- gantt:2026-12-15/2026-12-17 -->\n<!--\nrelated:#3\n-->\nつづき")).toEqual([
      { t: "p", c: [text("本文"), { t: "br" }, text("つづき")] },
    ]);
  });

  it("空の本文・コメントだけの本文は、かたまりなし", () => {
    expect(parseMarkdown("")).toEqual([]);
    expect(parseMarkdown("<!-- depends:#3 -->\n\n")).toEqual([]);
  });
});

// UT-70
describe("parseInline（行の中）", () => {
  it("太字・斜体・打ち消し・コード", () => {
    expect(parseInline("**重要**と*少し*と~~前の案~~と`code`")).toEqual([
      { t: "strong", c: [text("重要")] },
      text("と"),
      { t: "em", c: [text("少し")] },
      text("と"),
      { t: "del", c: [text("前の案")] },
      text("と"),
      { t: "code", v: "code" },
    ]);
  });

  it("斜体の中の太字、*** は太字と斜体", () => {
    expect(parseInline("*a **b** c*")).toEqual([{ t: "em", c: [text("a "), { t: "strong", c: [text("b")] }, text(" c")] }]);
    expect(parseInline("***x***")).toEqual([{ t: "strong", c: [{ t: "em", c: [text("x")] }] }]);
  });

  it("強調にならない形（前後があいている・単語の中の _・閉じていない）", () => {
    expect(parseInline("2 * 3 * 4")).toEqual([text("2 * 3 * 4")]);
    expect(parseInline("snake_case_name")).toEqual([text("snake_case_name")]);
    expect(parseInline("**閉じていない")).toEqual([text("**閉じていない")]);
    expect(parseInline("~1 つ~")).toEqual([text("~1 つ~")]);
  });

  it("コードの中は読まない（** も #12 も <!-- も）", () => {
    expect(parseInline("``a ` **b** #12``")).toEqual([{ t: "code", v: "a ` **b** #12" }]);
  });

  it("リンクは http・https・mailto だけ。ほかは文字のまま", () => {
    expect(parseInline("[手順](https://example.com/a_(b)) と [x](javascript:alert(1)) と [y](/docs)")).toEqual([
      { t: "link", href: "https://example.com/a_(b)", c: [text("手順")] },
      text(" と "),
      text("x"),
      text(" と "),
      text("y"),
    ]);
    expect(parseInline("<mailto:a@example.com>")).toEqual([{ t: "link", href: "mailto:a@example.com", c: [text("mailto:a@example.com")] }]);
    expect(parseInline("[a](http://example.com)")).toEqual([{ t: "link", href: "http://example.com", c: [text("a")] }]);
    expect(parseInline("[b](mailto:a@example.com)")).toEqual([{ t: "link", href: "mailto:a@example.com", c: [text("b")] }]);
  });

  it("そのままの URL（うしろの句読点と日本語は入れない）", () => {
    expect(parseInline("見て: https://example.com/runs/1?x=1#step:5。次")).toEqual([
      text("見て: "),
      { t: "link", href: "https://example.com/runs/1?x=1#step:5", c: [text("https://example.com/runs/1?x=1#step:5")] },
      text("。次"),
    ]);
    expect(parseInline("(https://example.com/a)")).toEqual([text("("), { t: "link", href: "https://example.com/a", c: [text("https://example.com/a")] }, text(")")]);
  });

  it("画像（![alt](URL) と、GitHub に貼った <img>）", () => {
    expect(parseInline('![hit-box.png](https://example.com/h.png "題")')).toEqual([{ t: "img", src: "https://example.com/h.png", alt: "hit-box.png" }]);
    expect(parseInline('<img width="300" alt="image" src="https://github.com/user-attachments/assets/abc" />')).toEqual([
      { t: "img", src: "https://github.com/user-attachments/assets/abc", alt: "image" },
    ]);
    expect(parseInline('<img src="javascript:alert(1)" onerror="x()">')).toEqual([text('<img src="javascript:alert(1)" onerror="x()">')]);
  });

  it("HTML の札は文字のまま（<br> は改行）。文字の参照はもとの字に", () => {
    expect(parseInline("<script>alert(1)</script>a<br>b &lt;tag&gt; &amp; &#x41;")).toEqual([
      text("<script>alert(1)</script>a"),
      { t: "br" },
      text("b <tag> & A"),
    ]);
  });

  it("#番号と @名前（前が英数字なら、そのまま）", () => {
    expect(parseInline("は#12と@suzuki-hana、a#3・x@y.com・#12a")).toEqual([
      text("は"),
      { t: "issue", n: 12 },
      text("と"),
      { t: "mention", login: "suzuki-hana" },
      text("、a#3・x@y.com・#12a"),
    ]);
  });

  it("\\ のうしろの記号はそのまま", () => {
    expect(parseInline("\\*a\\* \\#12")).toEqual([text("*a* #12")]);
  });
});

describe("チェックの番号", () => {
  const body = [
    "<!-- - [ ] コメントの中 -->",
    "- [ ] 一つ目",
    "  - [x] 入れ子",
    "```",
    "- [ ] コードの中",
    "```",
    "> - [ ] 引用の中",
    "* [ ] 星の記号",
    "- [X] 大文字",
    "1. [ ] 番号",
    "- [ ] 最後",
    "<!-- gantt:2026-12-15/2026-12-17 -->",
  ].join("\n");

  it("toggleTaskAt と同じ数え方（コメントやコードの中のものも数える）。付け外しできない形は null", () => {
    expect(tasks(parseMarkdown(body))).toEqual([
      { checked: false, index: 1, text: "一つ目" },
      { checked: true, index: 2, text: "入れ子" },
      { checked: false, index: 4, text: "引用の中" },
      { checked: false, index: null, text: "星の記号" },
      { checked: true, index: null, text: "大文字" },
      { checked: false, index: null, text: "番号" },
      { checked: false, index: 5, text: "最後" },
    ]);
  });

  it("番号で付け外しすると、その項目の行だけが変わる", () => {
    for (const t of tasks(parseMarkdown(body))) {
      if (t.index === null) continue;
      const after = toggleTaskAt(body, t.index).split("\n");
      const before = body.split("\n");
      const changed = before.map((l, i) => (l !== after[i] ? i : -1)).filter((i) => i >= 0);
      expect(changed).toHaveLength(1);
      expect(before[changed[0]]).toContain(t.text);
      expect(tasks(parseMarkdown(after.join("\n"))).find((x) => x.index === t.index)?.checked).toBe(!t.checked);
    }
  });

  it("CRLF の本文でも同じ番号", () => {
    expect(tasks(parseMarkdown(body.replace(/\n/g, "\r\n")))).toEqual(tasks(parseMarkdown(body)));
  });
});
