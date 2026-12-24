// スマホの日誌の、下の段の 1 週間（日を押すと、その日の日誌）。📓 は日誌を書いた日、🎯 はマイルストーンの期限
import { tr, weekdayName } from "../../lib/i18n";
import { fromYmd, ymd } from "../views/JournalCalendar";

interface PhoneWeekProps {
  selected: string;
  today: string;
  journals: Set<string>;
  milestones: Set<string>;
  onSelect: (date: string) => void;
}

export function PhoneWeek({ selected, today, journals, milestones, onSelect }: PhoneWeekProps) {
  const sun = fromYmd(selected);
  sun.setDate(sun.getDate() - sun.getDay());
  return (
    <div className="phone-week">
      {Array.from({ length: 7 }, (_, i) => {
        const d = new Date(sun);
        d.setDate(sun.getDate() + i);
        const key = ymd(d);
        return (
          <button key={key} type="button" className={`${key === selected ? "on" : ""}${key === today ? " today" : ""}`.trim() || undefined} aria-pressed={key === selected}
            aria-label={tr("{v}月{getDate}日", { v: d.getMonth() + 1, getDate: d.getDate() })} onClick={() => onSelect(key)}>
            <small>{weekdayName(i)}</small>
            <b>{d.getDate()}</b>
            <span aria-hidden="true">{journals.has(key) && "📓"}{milestones.has(key) && "🎯"}</span>
          </button>
        );
      })}
    </div>
  );
}
