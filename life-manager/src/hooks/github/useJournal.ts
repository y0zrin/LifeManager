// 日誌（人ごとのノートと明日の予定。その日に終えたタスクと作ったメモは、画面がタスクから数える。4-45 #345）
import { invoke } from "../../lib/invoke";
import type { JournalResult } from "../../lib/types";
import type { JournalDay, PersonNotes } from "../../lib/journalNotes";
import { PENDING_NOTE, type RepoScope } from "./shared";
import { tr } from "../../lib/i18n";

export function useJournal({ owner, repo, setStatus }: RepoScope) {
  /** 日誌を書いた日と人（日誌のカレンダーの 📓）。読めなければ空 */
  async function listJournalDays(): Promise<JournalDay[]> {
    try {
      return await invoke<JournalDay[]>("list_journal_days", { owner, repo });
    } catch {
      return [];
    }
  }

  /** その日の、人のノート（journal/日付/ログイン名.md。4-43 #340）。読めなければ空 */
  async function getJournalNotes(date: string): Promise<PersonNotes[]> {
    try {
      return await invoke<PersonNotes[]>("get_journal_notes", { owner, repo, date });
    } catch {
      return [];
    }
  }

  /** 自分のノートを保存する。返すのは保存したノート（前後の空白を除いたもの） */
  async function saveJournalNotes(date: string, notes: string): Promise<string> {
    try {
      const result = await invoke<JournalResult>("save_journal_notes", { owner, repo, date, notes });
      setStatus(tr("{date}のノートを保存しました{v}", { date, v: result.pending ? PENDING_NOTE : "" }));
      return result.content;
    } catch (e) {
      setStatus(tr("ノート保存エラー: ") + e);
      throw e;
    }
  }

  /** 日報を、プロジェクトの Discord に送る（4-6 #154） */
  async function sendDailyReport(text: string): Promise<void> {
    try {
      setStatus(await invoke<string>("send_daily_report", { owner, repo, text }));
    } catch (e) {
      setStatus(String(e));
      throw e;
    }
  }

  /** 日誌を Markdown のファイルに書き出す（保存の窓で場所を選ぶ。やめたら何も出さない） */
  async function exportJournalMarkdown(date: string, text: string): Promise<void> {
    try {
      const result = await invoke<string>("export_journal_markdown", { date, text });
      if (result) setStatus(result);
    } catch (e) {
      setStatus(String(e));
      throw e;
    }
  }

  return { listJournalDays, getJournalNotes, saveJournalNotes, sendDailyReport, exportJournalMarkdown };
}
