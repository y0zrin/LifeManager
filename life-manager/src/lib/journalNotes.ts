// 日誌の人ごとのノート（journal/日付/ログイン名.md。4-43 #340・4-44 #341）。
// ファイルの形: ノートの文のあとに「## 明日の予定」と「- [#12] 題」の行を書く（見出しと行は GitHub に書く文なので訳さない）

/** その日の、1 人のノート（Rust の PersonNotes と同じ形） */
export interface PersonNotes {
  /** 書いた人（GitHub はログイン名。ローカルは使う人の名前） */
  person: string;
  body: string;
}

/** 明日の予定に並べたタスク */
/** 日誌を書いた日と人（日誌のカレンダーの 📓。4-45 #345） */
export interface JournalDay {
  /** YYYY-MM-DD */
  date: string;
  /** GitHub はログイン名、ローカルは使う人の名前 */
  person: string;
}

export interface PlanItem {
  number: number;
  title: string;
}

const PLAN_HEAD = "## 明日の予定";
const PLAN_LINE = /^\s*[-*]\s+\[#(\d+)\]\s*(.*)$/;

/**
 * 人のファイルの中身を、ノートと明日の予定に分ける。最後の「## 明日の予定」より下の「- [#N] 題」の行を予定にする。
 * 予定の節は次の見出しで終わり、そこから下はノートに戻す（GitHub へ移したときに、何人かのノートを「### 名前」でまとめたファイルなど）
 */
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
  let end = lines.length;
  for (let i = at + 1; i < lines.length; i++) {
    if (/^#{1,6}\s/.test(lines[i])) {
      end = i;
      break;
    }
    const m = PLAN_LINE.exec(lines[i]);
    if (!m) continue;
    const number = Number(m[1]);
    if (!plan.some((p) => p.number === number)) plan.push({ number, title: m[2].trim() });
  }
  return { note: [...lines.slice(0, at), ...lines.slice(end)].join("\n").trim(), plan };
}

/** ノートと明日の予定から、人のファイルの中身を作る（予定がなければノートだけ） */
export function buildPersonNotes(note: string, plan: PlanItem[]): string {
  const text = note.replace(/\r\n/g, "\n").trim();
  if (plan.length === 0) return text;
  const list = plan.map((p) => `- [#${p.number}] ${p.title.replace(/\s+/g, " ").trim()}`.trimEnd()).join("\n");
  return text ? `${text}\n\n${PLAN_HEAD}\n${list}` : `${PLAN_HEAD}\n${list}`;
}

/** 選んだ日の前の日から、days 日前までの日付（新しい順。この PC の日付で） */
export function planDays(date: string, days = 7): string[] {
  const [y, m, d] = date.split("-").map(Number);
  const out: string[] = [];
  for (let back = 1; back <= days; back++) {
    const day = new Date(y, m - 1, d - back);
    out.push(`${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`);
  }
  return out;
}

/** 前に決めた予定: どの日に、だれが、どのタスクを並べたか */
export interface LatestPlans {
  date: string;
  people: { person: string; plan: PlanItem[] }[];
}

/**
 * 選んだ日の前の 7 日のうち、予定のある最後の日の、全員の予定（4-44 #341）。
 * notesOf は、その日の人のノート（読んでいない日は undefined）。予定のない日は飛ばす。なければ null
 */
export function latestPlans(date: string, notesOf: (day: string) => PersonNotes[] | undefined): LatestPlans | null {
  for (const day of planDays(date)) {
    const people = (notesOf(day) ?? [])
      .map((n) => ({ person: n.person, plan: parsePersonNotes(n.body).plan }))
      .filter((p) => p.plan.length > 0);
    if (people.length > 0) return { date: day, people };
  }
  return null;
}
