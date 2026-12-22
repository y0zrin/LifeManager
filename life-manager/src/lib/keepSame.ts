/** 読み直した中身が前と同じなら、前のものを使う（setState に渡す。同じ中身で画面を描き直さない） */
export function keepSame<T>(next: T): (prev: T) => T {
  return (prev) => (JSON.stringify(prev) === JSON.stringify(next) ? prev : next);
}
