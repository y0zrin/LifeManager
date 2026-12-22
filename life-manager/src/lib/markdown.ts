// Issue の本文とコメントの Markdown（GitHub の書き方）を、画面に出すかたまりの並びにする（#339）。
// ほかの人が書いた文なので、HTML としては読まない。<!-- --> は外し、ほかの HTML の札は文字のまま出す
// （<br> は改行、<img> は画像の札にする）。リンクにするのは http・https・mailto だけ

export type Inline =
  | { t: "text"; v: string }
  | { t: "code"; v: string }
  | { t: "strong" | "em" | "del"; c: Inline[] }
  | { t: "link"; href: string; c: Inline[] }
  | { t: "img"; src: string; alt: string }
  | { t: "issue"; n: number }
  | { t: "mention"; login: string }
  | { t: "br" };

export interface Task {
  checked: boolean;
  /** 本文の頭から数えて何番目の「- [ ]」「- [x]」か（toggleTaskAt に渡す）。押せない形（「* [ ]」「- [X]」）なら null */
  index: number | null;
}

export interface ListItem {
  task: Task | null;
  blocks: Block[];
}

export type Align = "left" | "center" | "right" | null;

export type Block =
  | { t: "heading"; level: number; c: Inline[] }
  | { t: "p"; c: Inline[] }
  | { t: "list"; ordered: boolean; start: number; items: ListItem[] }
  | { t: "quote"; blocks: Block[] }
  | { t: "code"; lang: string; v: string }
  | { t: "table"; align: Align[]; head: Inline[][]; rows: Inline[][][] }
  | { t: "hr" };

/** 行の文字と、その文字より前（元の本文の頭から）にある「- [ ]」「- [x]」の数 */
interface Line {
  s: string;
  before: number;
}

// チェックの付け外しで数える形（TaskListBody の付け外しと同じ）
const CHECK = /- \[[ x]\]/g;
const countChecks = (s: string) => s.match(CHECK)?.length ?? 0;

/** 本文の index 番目の「- [ ]」「- [x]」を付け外しした本文 */
export function toggleTaskAt(body: string, index: number): string {
  let n = 0;
  return body.replace(CHECK, (m) => (n++ === index ? (m === "- [x]" ? "- [ ]" : "- [x]") : m));
}

/** Markdown をかたまりの並びにする */
export function parseMarkdown(text: string): Block[] {
  return parseBlocks(toLines(text ?? ""));
}

// ---------- 行 ----------

/** 行に分け、<!-- --> を外す。コメントだけの行（何行にまたがるものも）は行ごと外す。外した行のチェックも数える */
function toLines(text: string): Line[] {
  const out: Line[] = [];
  let before = 0;
  let inComment = false;
  for (const line of text.replace(/\r\n?/g, "\n").split("\n")) {
    let kept = "";
    let touched = inComment;
    let i = 0;
    while (i < line.length) {
      if (inComment) {
        const end = line.indexOf("-->", i);
        if (end < 0) break;
        i = end + 3;
        inComment = false;
      } else {
        const start = line.indexOf("<!--", i);
        if (start < 0) {
          kept += line.slice(i);
          break;
        }
        kept += line.slice(i, start);
        touched = true;
        inComment = true;
        i = start + 4;
      }
    }
    if (!(touched && kept.trim() === "")) out.push({ s: kept.replace(/^[ \t]+/, (w) => w.replace(/\t/g, "    ")), before });
    before += countChecks(line);
  }
  return out;
}

const blank = (s: string) => s.trim() === "";
const indentOf = (s: string) => s.length - s.trimStart().length;

/** 行の頭の prefix 文字を外した行（外した所のチェックも数える） */
const cut = (l: Line, n: number): Line => ({ s: l.s.slice(n), before: l.before + countChecks(l.s.slice(0, n)) });

// ---------- かたまり ----------

const FENCE = /^( {0,3})(`{3,}|~{3,})(.*)$/;
const FENCE_CLOSE = /^ {0,3}(`{3,}|~{3,})[ \t]*$/;
const ATX = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/;
const HR = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const SETEXT = /^ {0,3}(=+|-+)[ \t]*$/;
const QUOTE = /^ {0,3}> ?/;
const BULLET = /^( {0,3})([-*+])([ \t]+|$)/;
const ORDERED = /^( {0,3})(\d{1,9})([.)])([ \t]+|$)/;

interface Marker {
  ordered: boolean;
  /** 箇条書きの記号（- * +）か、番号のうしろの記号（. か )） */
  char: string;
  start: number;
  /** 記号の位置 */
  at: number;
  /** 中身が始まる位置（2 行目からは、ここまで下げた行がこの項目に入る） */
  content: number;
}

function fenceOf(s: string) {
  const m = FENCE.exec(s);
  if (!m || (m[2][0] === "`" && m[3].includes("`"))) return null;
  return { indent: m[1].length, fence: m[2], lang: m[3].trim().split(/\s+/)[0] ?? "" };
}

function markerOf(s: string): Marker | null {
  const b = BULLET.exec(s);
  const o = b ? null : ORDERED.exec(s);
  const m = b ?? o;
  if (!m) return null;
  const at = m[1].length;
  const mark = b ? 1 : o![2].length + 1;
  const space = (b ? b[3] : o![4]).replace(/\t/g, "    ").length;
  // 記号のうしろが 5 つ以上あいていたら、中身は 1 つあけた所から
  const content = at + mark + (space === 0 || space > 4 ? 1 : space);
  return { ordered: !b, char: b ? b[2] : o![3], start: b ? 1 : Number(o![2]), at, content };
}

/** 段落を切って、別のかたまりを始める行か */
function startsBlock(s: string): boolean {
  if (fenceOf(s) || ATX.test(s) || HR.test(s) || QUOTE.test(s)) return true;
  const m = markerOf(s);
  // 段落の途中では、中身のある箇条書きと、1 から始まる番号だけが段落を切る（「2026. 年」などを箇条書きにしない）
  return !!m && !blank(s.slice(m.content)) && (!m.ordered || m.start === 1);
}

function splitRow(s: string): string[] {
  let t = s.trim();
  if (t.startsWith("|")) t = t.slice(1);
  if (t.endsWith("|") && !t.endsWith("\\|")) t = t.slice(0, -1);
  const cells: string[] = [];
  let cur = "";
  for (let k = 0; k < t.length; k++) {
    if (t[k] === "\\" && t[k + 1] === "|") {
      cur += "|";
      k++;
    } else if (t[k] === "|") {
      cells.push(cur.trim());
      cur = "";
    } else cur += t[k];
  }
  cells.push(cur.trim());
  return cells;
}

/** i 行目から表が始まるなら、列のそろえ */
function tableAt(lines: Line[], i: number): Align[] | null {
  const head = lines[i]?.s;
  const delim = lines[i + 1]?.s;
  if (head === undefined || delim === undefined || !head.includes("|") || !delim.includes("|")) return null;
  const cells = splitRow(delim);
  if (!cells.every((c) => /^:?-+:?$/.test(c)) || cells.length !== splitRow(head).length) return null;
  return cells.map((c) => (c.startsWith(":") && c.endsWith(":") ? "center" : c.endsWith(":") ? "right" : c.startsWith(":") ? "left" : null));
}

function parseBlocks(lines: Line[]): Block[] {
  const blocks: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const s = lines[i].s;
    if (blank(s)) {
      i++;
      continue;
    }

    // コードのかたまり（閉じていなければ最後まで）
    const fence = fenceOf(s);
    if (fence) {
      const body: string[] = [];
      i++;
      while (i < lines.length) {
        const close = FENCE_CLOSE.exec(lines[i].s);
        if (close && close[1][0] === fence.fence[0] && close[1].length >= fence.fence.length) {
          i++;
          break;
        }
        const line = lines[i].s;
        body.push(line.slice(Math.min(fence.indent, indentOf(line))));
        i++;
      }
      blocks.push({ t: "code", lang: fence.lang, v: body.join("\n") });
      continue;
    }

    const h = ATX.exec(s);
    if (h) {
      blocks.push({ t: "heading", level: h[1].length, c: parseInline(h[2] ?? "") });
      i++;
      continue;
    }

    if (HR.test(s)) {
      blocks.push({ t: "hr" });
      i++;
      continue;
    }

    // 引用（> の行と、そのすぐ下に続く段落の行）
    if (QUOTE.test(s)) {
      const inner: Line[] = [];
      while (i < lines.length) {
        const l = lines[i];
        const q = QUOTE.exec(l.s);
        if (q) inner.push(cut(l, q[0].length));
        else if (!blank(l.s) && !startsBlock(l.s) && inner.length > 0 && !blank(inner[inner.length - 1].s)) inner.push(l);
        else break;
        i++;
      }
      blocks.push({ t: "quote", blocks: parseBlocks(inner) });
      continue;
    }

    const marker = markerOf(s);
    if (marker) {
      i = parseList(lines, i, marker, blocks);
      continue;
    }

    const align = tableAt(lines, i);
    if (align) {
      const cols = align.length;
      const fit = (cells: string[]) => Array.from({ length: cols }, (_, k) => parseInline(cells[k] ?? ""));
      const head = fit(splitRow(s));
      const rows: Inline[][][] = [];
      i += 2;
      while (i < lines.length && !blank(lines[i].s) && !startsBlock(lines[i].s)) {
        rows.push(fit(splitRow(lines[i].s)));
        i++;
      }
      blocks.push({ t: "table", align, head, rows });
      continue;
    }

    // 段落（GitHub の Issue とコメントでは、1 つの改行もそのまま改行にする）
    const para: string[] = [s.trim()];
    i++;
    let heading = 0;
    while (i < lines.length) {
      const l = lines[i].s;
      const setext = SETEXT.exec(l);
      if (setext) {
        heading = setext[1][0] === "=" ? 1 : 2;
        i++;
        break;
      }
      if (blank(l) || startsBlock(l) || tableAt(lines, i)) break;
      para.push(l.trim());
      i++;
    }
    const c = parseInline(para.join("\n"));
    blocks.push(heading ? { t: "heading", level: heading, c } : { t: "p", c });
  }
  return blocks;
}

/** 箇条書き（i 行目から）。かたまりを blocks に足し、次に読む行を返す */
function parseList(lines: Line[], i: number, first: Marker, blocks: Block[]): number {
  const items: ListItem[] = [];
  while (i < lines.length) {
    const line = lines[i];
    const m = markerOf(line.s);
    if (!m || m.ordered !== first.ordered || m.char !== first.char || HR.test(line.s)) break;

    // チェック（「- [ ] 」）。付け外しできるのは「- [ ]」「- [x]」の形だけ
    let head = cut(line, Math.min(m.content, line.s.length));
    let task: Task | null = null;
    const t = /^\[([ xX])\](?:[ \t]+|$)/.exec(head.s);
    if (t) {
      const canToggle = /^- \[[ x]\]/.test(line.s.slice(m.at));
      task = { checked: t[1] !== " ", index: canToggle ? line.before + countChecks(line.s.slice(0, m.at)) : null };
      head = cut(head, t[0].length);
    }

    const body: Line[] = [head];
    i++;
    let lastBlank = blank(head.s);
    while (i < lines.length) {
      const l = lines[i];
      if (blank(l.s)) {
        body.push({ s: "", before: l.before });
        lastBlank = true;
      } else if (indentOf(l.s) >= m.content) {
        body.push(cut(l, m.content));
        lastBlank = false;
      } else if (!lastBlank && !startsBlock(l.s) && !markerOf(l.s)) {
        // 下げずに続けて書いた行（段落の続き）
        body.push(l);
      } else break;
      i++;
    }
    while (body.length > 1 && blank(body[body.length - 1].s)) body.pop();
    items.push({ task, blocks: parseBlocks(body) });

    // 空の行のあとに同じ形の項目が来なければ、箇条書きはここまで
    let next = i;
    while (next < lines.length && blank(lines[next].s)) next++;
    const nm = next < lines.length ? markerOf(lines[next].s) : null;
    if (!nm || nm.ordered !== first.ordered || nm.char !== first.char) break;
    i = next;
  }
  blocks.push({ t: "list", ordered: first.ordered, start: first.start, items });
  return i;
}

// ---------- 行の中 ----------

const ENTITY: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " " };

function decodeEntities(s: string): string {
  if (!s.includes("&")) return s;
  return s.replace(/&(#\d{1,7}|#x[0-9a-f]{1,6}|[a-z]+);/gi, (all, name: string) => {
    if (name[0] === "#") {
      const code = name[1] === "x" || name[1] === "X" ? parseInt(name.slice(2), 16) : parseInt(name.slice(1), 10);
      return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : all;
    }
    return ENTITY[name.toLowerCase()] ?? all;
  });
}

const SAFE_URL = /^(https?:\/\/|mailto:)/i;
const ASCII_PUNCT = /[!-/:-@[-`{-~]/;
const WORD = /[A-Za-z0-9_]/;

/** src[i] から始まるバッククォートの列の長さ */
function runOf(src: string, i: number, c: string): number {
  let n = 0;
  while (src[i + n] === c) n++;
  return n;
}

/** src[i] のバッククォートで始まるコードの終わり（閉じる列の次の位置）。閉じていなければ -1 */
function codeEnd(src: string, i: number): number {
  const n = runOf(src, i, "`");
  let j = i + n;
  while (j < src.length) {
    const k = src.indexOf("`", j);
    if (k < 0) return -1;
    const r = runOf(src, k, "`");
    if (r === n) return k + r;
    j = k + r;
  }
  return -1;
}

/** [ の位置から、対になる ] の位置（なければ -1） */
function closeBracket(src: string, i: number): number {
  let depth = 0;
  for (let j = i; j < src.length; j++) {
    const c = src[j];
    if (c === "\\") j++;
    else if (c === "`") {
      const end = codeEnd(src, j);
      if (end > 0) j = end - 1;
    } else if (c === "[") depth++;
    else if (c === "]" && --depth === 0) return j;
  }
  return -1;
}

/** [文字](URL "題") の形を読む（i は [ の位置） */
function linkAt(src: string, i: number): { label: string; href: string; end: number } | null {
  const close = closeBracket(src, i);
  if (close < 0 || src[close + 1] !== "(") return null;
  let k = close + 2;
  while (src[k] === " " || src[k] === "\t") k++;
  let href = "";
  if (src[k] === "<") {
    const end = src.indexOf(">", k);
    if (end < 0) return null;
    href = src.slice(k + 1, end);
    k = end + 1;
  } else {
    let depth = 0;
    const start = k;
    for (; k < src.length; k++) {
      const c = src[k];
      if (c === "\\") k++;
      else if (/\s/.test(c)) break;
      else if (c === "(") depth++;
      else if (c === ")") {
        if (depth === 0) break;
        depth--;
      }
    }
    href = src.slice(start, k);
  }
  while (src[k] === " " || src[k] === "\t" || src[k] === "\n") k++;
  const q = src[k];
  if (q === '"' || q === "'" || q === "(") {
    const end = src.indexOf(q === "(" ? ")" : q, k + 1);
    if (end < 0) return null;
    k = end + 1;
    while (src[k] === " " || src[k] === "\t") k++;
  }
  if (src[k] !== ")") return null;
  return { label: src.slice(i + 1, close), href: href.replace(/\\([!-/:-@[-`{-~])/g, "$1"), end: k + 1 };
}

/** 強調（** * __ _ ~~）の閉じる位置。なければ -1 */
function emphasisClose(src: string, from: number, c: string, n: number): number {
  for (let j = from; j < src.length; j++) {
    const ch = src[j];
    if (ch === "\\") {
      j++;
      continue;
    }
    if (ch === "`") {
      const end = codeEnd(src, j);
      if (end > 0) j = end - 1;
      continue;
    }
    if (ch !== c) continue;
    const r = runOf(src, j, c);
    const prev = src[j - 1];
    const closes = j > from && prev !== undefined && !/\s/.test(prev) && !(c === "_" && WORD.test(src[j + r] ?? ""));
    if (closes && n === 2 && r >= 2) return j + r - 2;
    if (closes && n === 1 && r === 1) return j;
    j += r - 1;
  }
  return -1;
}

/** 行の中の Markdown を読む */
export function parseInline(src: string): Inline[] {
  const out: Inline[] = [];
  let text = "";
  const flush = () => {
    if (text) out.push({ t: "text", v: decodeEntities(text) });
    text = "";
  };
  const push = (node: Inline) => {
    flush();
    out.push(node);
  };

  let i = 0;
  while (i < src.length) {
    const c = src[i];
    const prev = i > 0 ? src[i - 1] : "";

    if (c === "\n") {
      push({ t: "br" });
      i++;
      continue;
    }

    if (c === "\\" && i + 1 < src.length && ASCII_PUNCT.test(src[i + 1])) {
      text += src[i + 1];
      i += 2;
      continue;
    }

    if (c === "`") {
      const end = codeEnd(src, i);
      const n = runOf(src, i, "`");
      if (end < 0) {
        text += src.slice(i, i + n);
        i += n;
        continue;
      }
      let v = src.slice(i + n, end - n).replace(/\n/g, " ");
      if (v.length > 1 && v.startsWith(" ") && v.endsWith(" ") && v.trim() !== "") v = v.slice(1, -1);
      push({ t: "code", v });
      i = end;
      continue;
    }

    if (c === "!" && src[i + 1] === "[") {
      const link = linkAt(src, i + 1);
      if (link) {
        const alt = decodeEntities(link.label);
        if (SAFE_URL.test(link.href)) push({ t: "img", src: link.href, alt });
        else text += alt;
        i = link.end;
        continue;
      }
    }

    if (c === "[") {
      const link = linkAt(src, i);
      if (link) {
        const children = parseInline(link.label);
        if (SAFE_URL.test(link.href)) push({ t: "link", href: link.href, c: children });
        else {
          flush();
          out.push(...children);
        }
        i = link.end;
        continue;
      }
    }

    if (c === "<") {
      const rest = src.slice(i, i + 2048);
      const auto = /^<((?:https?:\/\/|mailto:)[^\s<>]+)>/i.exec(rest);
      if (auto) {
        push({ t: "link", href: auto[1], c: [{ t: "text", v: auto[1] }] });
        i += auto[0].length;
        continue;
      }
      const br = /^<br\s*\/?>/i.exec(rest);
      if (br) {
        push({ t: "br" });
        i += br[0].length;
        continue;
      }
      // GitHub に貼った画像は <img … src="…"> になるので、画像の札にする（HTML としては読まない）
      const img = /^<img\b[^>]*>/i.exec(rest);
      if (img) {
        const attr = (name: string) => new RegExp(`\\b${name}\\s*=\\s*("([^"]*)"|'([^']*)')`, "i").exec(img[0]);
        const s = attr("src");
        const href = s ? decodeEntities(s[2] ?? s[3] ?? "") : "";
        if (SAFE_URL.test(href)) {
          const a = attr("alt");
          push({ t: "img", src: href, alt: a ? decodeEntities(a[2] ?? a[3] ?? "") : "" });
          i += img[0].length;
          continue;
        }
      }
    }

    if (c === "*" || c === "_" || c === "~") {
      const run = runOf(src, i, c);
      const after = src[i + run];
      const n = c === "~" ? (run === 2 ? 2 : 0) : run >= 2 ? 2 : 1;
      const opens = n > 0 && after !== undefined && !/\s/.test(after) && !(c === "_" && WORD.test(prev));
      const close = opens ? emphasisClose(src, i + n, c, n) : -1;
      if (close > 0) {
        push({ t: n === 2 ? (c === "~" ? "del" : "strong") : "em", c: parseInline(src.slice(i + n, close)) });
        i = close + n;
      } else {
        text += src.slice(i, i + run);
        i += run;
      }
      continue;
    }

    if (c === "#" && !/[A-Za-z0-9_&/#]/.test(prev)) {
      const m = /^#(\d{1,9})(?![A-Za-z0-9_])/.exec(src.slice(i, i + 12));
      if (m) {
        push({ t: "issue", n: Number(m[1]) });
        i += m[0].length;
        continue;
      }
    }

    if (c === "@" && !/[A-Za-z0-9_.+-]/.test(prev)) {
      const m = /^@([A-Za-z0-9](?:[A-Za-z0-9]|-(?=[A-Za-z0-9])){0,38})(?![A-Za-z0-9_])/.exec(src.slice(i, i + 41));
      if (m) {
        push({ t: "mention", login: m[1] });
        i += m[0].length;
        continue;
      }
    }

    // そのままの URL（日本語の文が続くことが多いので、ASCII の文字のところまで）
    if (c === "h" && !/[A-Za-z0-9]/.test(prev)) {
      const m = /^https?:\/\/[!-;=?-~]+/.exec(src.slice(i, i + 4096));
      if (m) {
        let url = m[0];
        for (;;) {
          const last = url[url.length - 1];
          if (/[.,:;!?"'*_~]/.test(last)) url = url.slice(0, -1);
          else if (last === ")" && (url.match(/\(/g)?.length ?? 0) < (url.match(/\)/g)?.length ?? 0)) url = url.slice(0, -1);
          else break;
        }
        if (url.length > "https://".length) {
          push({ t: "link", href: url, c: [{ t: "text", v: url }] });
          i += url.length;
          continue;
        }
      }
    }

    text += c;
    i++;
  }
  flush();
  return out;
}
