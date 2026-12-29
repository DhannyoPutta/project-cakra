// A calendar for a first and a last day. The arrow keys go from day to day, and page up and down
// from month to month.

import "./days.css";
import { useLayoutEffect, useRef, useState, type Pressed } from "../react.ts";
import { theme } from "../theme.ts";
import { Sign } from "./Button.tsx";
import { clicked, dayWords, inMonth, monthAfter, monthOf, monthWords, moved, weeksOf, type Span } from "./days.ts";

type Props = Span & {
  /** A day that is worth seeing while none is chosen. */
  near: string;
  onPick: (span: Span) => void;
};

const WEEK = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

export function Days({ from, to, near, onPick }: Props) {
  const chosen = from ?? to ?? near;
  /** The one that the keyboard comes to, and whether a key brought it there. */
  const [at, setAt] = useState({ day: chosen, byKey: false });
  // Another day was typed.
  const last = useRef(chosen);
  if (last.current !== chosen) {
    last.current = chosen;
    if (at.day !== chosen) setAt({ day: chosen, byKey: false });
  }
  /** The first day, if the last click chose it. */
  const began = useRef<string | null>(null);
  const month = monthOf(at.day);
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (at.byKey) place.current!.querySelector<HTMLElement>("[tabindex='0']")!.focus();
  }, [at]);
  const turn = (by: number, byKey = false) => setAt({ day: inMonth(at.day, monthAfter(month, by)), byKey });
  const press = (event: Pressed) => {
    const days = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[event.key];
    const months = { PageUp: -1, PageDown: 1 }[event.key];
    if (days !== undefined) setAt({ day: moved(at.day, days), byKey: true });
    else if (months !== undefined) turn(months, true);
    else return;
    event.preventDefault();
  };
  const isBetween = (day: string) => from !== null && to !== null && day > from && day < to;
  return (
    <div className="part-days" role="group" aria-label="Calendar">
      <div className="part-month">
        <Sign isLow words="The month before" sign={theme.signs.back} onClick={() => turn(-1)} />
        <span role="status">{monthWords(month)}</span>
        <Sign isLow words="The next month" sign={theme.signs.forward} onClick={() => turn(1)} />
      </div>
      <div ref={place} className="part-weeks" onKeyDown={press}>
        {WEEK.map((day) => <span key={day} aria-hidden="true">{day}</span>)}
        {weeksOf(month).map((day) => (
          <button
            key={day}
            type="button"
            aria-label={dayWords(day)}
            aria-pressed={day === from || day === to}
            data-end={(day === from && to !== null && from !== to && "first") || (day === to && from !== null && from !== to && "last") || undefined}
            data-between={isBetween(day) || undefined}
            data-other={monthOf(day) !== month || undefined}
            tabIndex={day === at.day ? 0 : -1}
            onClick={() => {
              setAt({ day, byKey: false });
              const next = clicked({ from, to }, day, began.current);
              began.current = next.from === day ? day : null;
              onPick(next);
            }}
          >
            {Number(day.slice(8))}
          </button>
        ))}
      </div>
    </div>
  );
}
