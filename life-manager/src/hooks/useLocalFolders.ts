import { useCallback, useEffect, useState } from "react";
import { invoke } from "../lib/invoke";
import { keepSame } from "../lib/keepSame";
import { isMobile } from "../lib/platform";

/**
 * この PC でのリポジトリの場所（git を操作するフォルダ）。キーは "owner/repo"。
 * スマホ版では git を使わないので読み込まない
 */
export function useLocalFolders() {
  const [folders, setFolders] = useState<Record<string, string>>({});

  /** 読み直す（コマンドが変えることがある。7-40） */
  const reload = useCallback(async () => {
    if (isMobile) return;
    try {
      setFolders(keepSame(JSON.parse(await invoke<string>("load_local_folders")) as Record<string, string>));
    } catch (e) {
      console.error("作業フォルダの読み込みに失敗しました:", e);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  /** path が null なら設定を外す */
  const setFolder = useCallback(async (owner: string, repo: string, path: string | null) => {
    const json = await invoke<string>("set_local_folder", { owner, repo, path });
    setFolders(JSON.parse(json));
  }, []);

  return { folders, setFolder, reload };
}
