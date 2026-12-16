// 日誌の人ごとのノート（journal/日付/ログイン名.md。4-43 #340・4-44 #341）。
// ファイルの形: ノートの文のあとに「## 明日の予定」と「- [#12] 題」の行を書く（見出しと行は GitHub に書く文なので訳さない）

/** その日の、1 人のノート（Rust の PersonNotes と同じ形） */
export interface PersonNotes {
  /** 書いた人（GitHub はログイン名。ローカルは使う人の名前） */
  person: string;
  body: string;
}

/** 明日の予定に並べたタスク */
export interface PlanItem {
  number: number;
  title: string;
}

const PLAN_HEAD = "## 明日の予定";
const PLAN_LINE = /^\s*[-*]\s+\[#(\d+)\]\s*(.*)$/;

/** 人のファイルの中身を、ノートと明日の予定に分ける。最後の「## 明日の予定」より下の「- [#N] 題」の行を予定にする */
export function parsePersonNotes(body: string): { note: string; plan: PlanItem[] } {
  const lines = body.replace(/\r\n/g, "\n").split("\n");
  let at = -1;
  for (let i = lines.length - 1; i >= 0; i--) {
    if (lines[i].trim() === PLAN_HEAD) {
      at = i;
      break;
    }
  }
  if (at < 0) return { note: lines.join("\n").trim(), plan: [] };
  const plan: PlanItem[] = [];
  for (const line of lines.slice(at + 1)) {
    const m = PLAN_LINE.exec(line);
    if (!m) continue;
    const number = Number(m[1]);
    if (!plan.some((p) => p.number === number)) plan.push({ number, title: m[2].trim() });
  }
  return { note: lines.slice(0, at).join("\n").trim(), plan };
}

/** ノートと明日の予定から、人のファイルの中身を作る（予定がなければノートだけ） */
export function buildPersonNotes(note: string, plan: PlanItem[]): string {
  const text = note.replace(/\r\n/g, "\n").trim();
  if (plan.length === 0) return text;
  const list = plan.map((p) => `- [#${p.number}] ${p.title.replace(/\s+/g, " ").trim()}`.trimEnd()).join("\n");
  return text ? `${text}\n\n${PLAN_HEAD}\n${list}` : `${PLAN_HEAD}\n${list}`;
}
