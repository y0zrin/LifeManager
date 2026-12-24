// スマホ: どの画面からでも、タスクを作るパネル（PhoneCreate）を開く合図
export interface CreateSeed {
  /** 入れておくマイルストーン */
  milestone?: number | null;
  /** 作る先の状態のラベル（ボードの区画から作る時） */
  status?: string;
  /** 付けておくラベル（ボードの絞り込み。足したタスクが、今の絞り込みでも見えるように） */
  labels?: string[];
  assignee?: string;
}

/** パネルで決めた中身（「くわしく」で、一覧の作る欄へ渡す） */
export interface TaskDraft {
  title: string;
  labels: string[];
  assignees: string[];
  milestone: number | null;
  /** 期限（YYYY-MM-DD）。なければ空 */
  due: string;
}

export const CREATE_EVENT = "lm-open-create";

export function openCreate(seed: CreateSeed = {}) {
  window.dispatchEvent(new CustomEvent<CreateSeed>(CREATE_EVENT, { detail: seed }));
}
