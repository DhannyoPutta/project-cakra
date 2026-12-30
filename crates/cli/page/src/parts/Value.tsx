// One value of a step with what changes it: arrows and a field for a number, a list for a choice,
// a box to tick for yes and no.
//
// Cards show most of them as a drawing that takes no clicks, because hundreds of real fields
// would make the board slow. The drawing and the real one look the same.

import { selectAll } from "./select.ts";
import "./value.css";
import { useRef, useState } from "../react.ts";
import { theme } from "../theme.ts";
import { hintOf, isChanged, NO_VALUE, stepped, wordOf, type Knob } from "../knobs/knobs.ts";
import { List } from "./List.tsx";

type LineProps = {
  knob: Knob;
  /** How wide the part with the value is, in pixels. */
  width: number;
  /** Without it, this is only a drawing, and whoever shows it draws the signs. */
  turn?: (value: string | null) => void;
  /** What is too long. Nothing else is clipped in a drawing. */
  isLong?: { name: boolean; value: boolean };
};

const cut = (isLong = true) => (isLong ? " cut" : "");

export function KnobLine({ knob, width, turn, isLong }: LineProps) {
  return (
    <span className="part-knob" data-changed={isChanged(knob) || undefined} title={turn && hintOf(knob)}>
      <span className={`part-knob-name${cut(isLong?.name)}`}>{knob.name}</span>
      <Own knob={knob} width={width} turn={turn} isLong={isLong} />
    </span>
  );
}

/** The same without the name, in a line that says it already. */
export const Value = ({ knob, width, turn }: Omit<LineProps, "isLong">) => (
  <span className="part-knob" data-alone data-changed={isChanged(knob) || undefined}>
    <Own knob={knob} width={width} turn={turn} />
  </span>
);

const Shape = ({ d, isSolid }: { d: string; isSolid?: boolean }) => (
  <svg viewBox="0 0 16 16" data-solid={isSolid || undefined} aria-hidden="true"><path d={d} /></svg>
);

/** Only the part with the value. */
function Own({ knob, width, turn, isLong }: LineProps) {
  const { name, takes, value, usual, options, can_go_back } = knob;
  const words = `Value of ${name}`;
  const style = { width };
  switch (takes) {
    case "whole":
    case "number":
      return (
        <span className="part-knob-value" style={style}>
          <Arrow words={`Less ${name}`} d={theme.signs.less} onClick={turn && (() => turn(stepped(knob, -1)))} />
          <Field knob={knob} words={words} turn={turn} isLong={isLong?.value} />
          <Arrow words={`More ${name}`} d={theme.signs.greater} onClick={turn && (() => turn(stepped(knob, 1)))} />
        </span>
      );
    case "text":
      return <span className="part-knob-value" style={style}><Field knob={knob} words={words} turn={turn} isLong={isLong?.value} /></span>;
    case "switch":
      return (
        <label className="part-knob-value part-knob-switch" style={style}>
          {value === null ? NO_VALUE : wordOf(value)}
          {turn ? (
            <input
              type="checkbox"
              aria-label={words}
              checked={value === "true"}
              onChange={(event) => turn(String(event.target.checked))}
            />
          ) : (
            <span className="part-knob-box" data-on={value === "true" || undefined} />
          )}
          {turn && <Shape d={theme.signs.tick} />}
        </label>
      );
    case "one_of": {
      // Only the code knows what `NO_VALUE` is. The others have a sign in front, so that none of
      // them can be the same as this one.
      const canBeNone = can_go_back && (value === null || usual === null);
      const all = [...(canBeNone ? [{ value: "", words: NO_VALUE }] : []), ...options!.map((one) => ({ value: `=${one}`, words: one }))];
      return (
        <span className="part-knob-value part-knob-choice" style={style}>
          {turn ? (
            <List
              kind="bare"
              isCode
              words={words}
              value={value === null ? "" : `=${value}`}
              all={all}
              // What stands there can be nothing that one could choose.
              hint={value ?? NO_VALUE}
              onPick={(one) => turn(one === "" ? null : one.slice(1))}
            />
          ) : (
            <span className={`part-knob-one${cut(isLong?.value)}`}>{value ?? NO_VALUE}</span>
          )}
        </span>
      );
    }
  }
}

function Arrow({ words, d, onClick }: { words: string; d: string; onClick?: () => void }) {
  if (!onClick) return <span className="part-knob-arrow" />;
  return (
    <button type="button" className="part-knob-arrow" aria-label={words} onClick={onClick}>
      <Shape d={d} isSolid />
    </button>
  );
}

/** What is typed counts with Enter, or when one goes somewhere else. */
function Field({ knob, words, turn, isLong }: { words: string } & Omit<LineProps, "width" | "isLong"> & { isLong?: boolean }) {
  const { value, usual, takes, can_go_back } = knob;
  const [typed, type] = useState<string | null>(null);
  // Leaving a field right after a key can come before it is drawn again.
  const latest = useRef(typed);
  const set = (text: string | null) => {
    latest.current = text;
    type(text);
  };
  if (!turn) return <span className={`part-knob-text${cut(isLong)}`} data-none={value === null || undefined}>{value ?? NO_VALUE}</span>;
  const isNumber = takes !== "text";
  const commit = () => {
    const text = latest.current;
    set(null);
    if (text === null || text === (value ?? "")) return;
    // A text can be empty, but not where the code has nothing at all.
    if (!isNumber) return turn(text === "" && can_go_back && usual === null ? null : text);
    // Without a number, it is again what the code says.
    if (text.trim() !== "") turn(text.trim());
    else if (can_go_back) turn(null);
  };
  return (
    <input
      type="text"
      className="part-knob-text"
      aria-label={words}
      inputMode={isNumber ? "decimal" : undefined}
      placeholder={NO_VALUE}
      value={typed ?? value ?? ""}
      spellCheck={false}
      autoComplete="off"
      onFocus={(event) => selectAll(event.target)}
      onChange={(event) => set(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        const by = { ArrowUp: 1, ArrowDown: -1 }[event.key];
        const field = event.currentTarget;
        if (event.key === "Enter") commit();
        else if (event.key === "Escape") set(null);
        else if (by !== undefined && isNumber) {
          event.preventDefault();
          const from = latest.current?.trim() || value;
          set(null);
          turn(stepped({ ...knob, value: from }, by * (event.shiftKey ? 10 : 1)));
        } else return;
        // Once it is drawn again. Whoever types on wants another value and not more digits.
        queueMicrotask(() => field.select());
      }}
    />
  );
}
