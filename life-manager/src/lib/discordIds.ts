// Discord で @ で呼ぶための ID（#589）。ニックネームと同じ config/members.yaml に、自分の分だけを自分で登録する
export type DiscordIds = Record<string, string>;

/** 貼られた文から ID を取り出す（17〜20 桁の数字。Rust の clean_discord_id と同じ）。ID の形でなければ "" */
export function cleanDiscordId(text: string): string {
  return /^(?:<@)?\s*([0-9]{17,20})\s*>?$/.exec(text.trim())?.[1] ?? "";
}

/** その人の ID（GitHub のユーザー名は、大文字と小文字を区別しない）。登録がなければ "" */
export function discordIdOf(ids: DiscordIds, login: string): string {
  const who = login.toLowerCase();
  return Object.entries(ids).find(([l]) => l.toLowerCase() === who)?.[1] ?? "";
}

/** 呼ぶ人の ID。登録していない人と自分は入れない */
export function idsToCall(ids: DiscordIds, logins: string[], me: string): string[] {
  const others = logins.filter((l) => l.toLowerCase() !== me.toLowerCase());
  return [...new Set(others.map((l) => discordIdOf(ids, l)).filter(Boolean))];
}
