// Everything that is typed into. A field is as high as a button, so both stand in one row.

import "./field.css";
import { useId, useState, type Pressed, type ReactNode } from "../react.ts";
import { theme } from "../theme.ts";
import { Shape, Sign } from "./Button.tsx";

type Both = {
  /** What belongs into it. */
  words: string;
  /** Shows the words above it. Otherwise something beside it says them already. */
  isNamed?: boolean;
  /** Why what is in it cannot be used. A whole sentence. */
  wrong?: ReactNode;
  isOff?: boolean;
  isFirst?: boolean | undefined;
  isLow?: boolean;
  /** Stands behind what is typed, such as `minutes`. */
  unit?: string;
  /** Only for where it stands and how wide it is. */
  className?: string;
};

type TextProps = Both & {
  value: string;
  onType: (text: string) => void;
  /** In the empty field. */
  hint?: string | undefined;
  /** A name or a piece of code. */
  isCode?: boolean;
  isSearch?: boolean;
  onKey?: (event: Pressed) => void;
};

export function TextField({ value, onType, hint, isCode, isSearch, onKey, ...both }: TextProps) {
  const own = useOwn(both);
  return (
    <Around {...both} own={own} before={isSearch && <Shape of={theme.signs.search} />}>
      <input
        {...own.input}
        className={isCode ? "code" : undefined}
        type={isSearch ? "search" : "text"}
        value={value}
        placeholder={hint}
        spellCheck={isCode || isSearch ? false : undefined}
        onChange={(event) => onType(event.target.value)}
        onKeyDown={onKey}
      />
    </Around>
  );
}

type NumberProps = Both & { value: number; onType: (value: number) => void; from?: number; to?: number; step?: number };

/** Always gives a number from `from` to `to`. While somebody types, it can be empty. */
export function NumberField({ value, onType, from = -Infinity, to = Infinity, step = 1, ...both }: NumberProps) {
  const own = useOwn(both);
  const [typed, setTyped] = useState<string | null>(null);
  const give = (next: number) => onType(Math.max(from, Math.min(to, next)));
  const turn = (by: number) => {
    setTyped(null);
    give(value + by);
  };
  return (
    <Around
      {...both}
      own={own}
      after={!both.isOff && (
        <span className="part-turns">
          <Sign isLow words={`Less: ${both.words}`} sign={theme.signs.less} isOff={value <= from} onClick={() => turn(-step)} />
          <Sign isLow words={`More: ${both.words}`} sign={theme.signs.greater} isOff={value >= to} onClick={() => turn(step)} />
        </span>
      )}
    >
      <input
        {...own.input}
        type="number"
        value={typed ?? value}
        min={Number.isFinite(from) ? from : undefined}
        max={Number.isFinite(to) ? to : undefined}
        step={step}
        onChange={({ target }) => {
          setTyped(target.value);
          if (!Number.isNaN(target.valueAsNumber)) give(target.valueAsNumber);
        }}
        onBlur={() => setTyped(null)}
      />
    </Around>
  );
}

type LongProps = Omit<Both, "unit" | "isLow"> & { value: string; onType: (text: string) => void; hint?: string; rows?: number };

export function LongField({ value, onType, hint, rows = 3, ...both }: LongProps) {
  const own = useOwn(both);
  return (
    <Around {...both} own={own} isLong>
      <textarea {...own.input} rows={rows} value={value} placeholder={hint} onChange={(event) => onType(event.target.value)} />
    </Around>
  );
}

/** What each kind says about itself in the same way. */
function useOwn({ words, isNamed, wrong, isOff, isFirst }: Both) {
  const id = useId();
  const why = `${id}why`;
  const input = {
    id,
    "aria-label": isNamed ? undefined : words,
    "aria-invalid": wrong ? true : undefined,
    "aria-describedby": wrong ? why : undefined,
    disabled: isOff,
    autoFocus: isFirst,
    autoComplete: "off",
  };
  return { id, why, input };
}

type AroundProps = Both & {
  own: ReturnType<typeof useOwn>;
  isLong?: boolean;
  before?: ReactNode;
  after?: ReactNode;
  children: ReactNode;
};

const Around = ({ words, isNamed, wrong, isOff, isLow, unit, className = "", own, isLong, before, after, children }: AroundProps) => (
  <span className={`part-field ${className}`}>
    {isNamed && <label htmlFor={own.id}>{words}</label>}
    <span
      className="part-box"
      data-low={isLow || undefined}
      data-long={isLong || undefined}
      data-off={isOff || undefined}
      data-wrong={wrong ? true : undefined}
    >
      {before}
      {children}
      {unit && <span className="part-unit">{unit}</span>}
      {after}
    </span>
    {wrong && <span id={own.why} className="part-why" role="alert">{wrong}</span>}
  </span>
);
