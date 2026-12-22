import { useState } from "react";
import { toggleTaskAt } from "../../lib/markdown";
import { tr } from "../../lib/i18n";
import { Markdown } from "./Markdown";

// Issue の本文を Markdown で出し、チェックを付け外しできるようにする（#339。チェックのない本文も、ここで出す）

interface TaskListBodyProps {
  body: string;
  issueNumber: number;
  onToggle: (issueNumber: number, newBody: string) => Promise<void>;
  /** #12 を押したとき */
  onOpenIssue?: (n: number) => void;
}

export function TaskListBody({ body, issueNumber, onToggle, onOpenIssue }: TaskListBodyProps) {
  const [saving, setSaving] = useState(false);
  const [currentBody, setCurrentBody] = useState(body);

  if (body !== currentBody && !saving) {
    setCurrentBody(body);
  }

  async function handleToggle(checkboxIndex: number) {
    if (saving) return;
    const newBody = toggleTaskAt(currentBody, checkboxIndex);
    setCurrentBody(newBody);
    setSaving(true);
    try {
      await onToggle(issueNumber, newBody);
    } catch (e) {
      console.error("タスク更新エラー:", e);
      setCurrentBody(currentBody);
    }
    setSaving(false);
  }

  return (
    <div className="task-list-body">
      {saving && <div className="task-list-overlay">{tr("保存中...")}</div>}
      <Markdown text={currentBody} onToggleTask={handleToggle} busy={saving} onOpenIssue={onOpenIssue} />
    </div>
  );
}
