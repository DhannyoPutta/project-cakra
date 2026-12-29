// Choosing without a list: one of a few that all show, beside or below each other, a box to tick, and a switch for what
// happens at once. All of them are fields of the browser, so the keyboard works as everywhere.

import "./choice.css";
import { useId, type ReactNode } from "../react.ts";
import { theme } from "../theme.ts";
import { Shape } from "./Button.tsx";

type OneOfProps<T extends string> = {
  /** What is chosen here. */
  words: string;
  /** Up to three. More of them go into a `List`. */
  all: readonly (readonly [T, string])[];
  value: T;
  onPick: (value: T) => void;
  isFirst?: boolean;
  isLow?: boolean;
};

export function OneOf<T extends string>({ words, all, value, onPick, isFirst, isLow }: OneOfProps<T>) {
  const group = useId();
  return (
    <span className="part-one-of" role="radiogroup" aria-label={words} data-low={isLow || undefined}>
      {all.map(([one, words]) => (
        <label key={one} data-on={one === value || undefined}>
          <input
            type="radio"
            name={group}
            checked={one === value}
            onChange={() => onPick(one)}
            autoFocus={isFirst && one === value}
          />
          {words}
        </label>
      ))}
    </span>
  );
}

/** The same below each other, with a tick before the chosen one, for a small menu that stays open. */
export function Lines<T extends string>({ words, all, value, onPick }: Pick<OneOfProps<T>, "words" | "all" | "value" | "onPick">) {
  const group = useId();
  return (
    <div className="part-choices" role="radiogroup" aria-label={words}>
      {all.map(([one, words]) => (
        <label key={one}>
          <input type="radio" name={group} checked={one === value} onChange={() => onPick(one)} />
          <Shape of={theme.signs.tick} />
          {words}
        </label>
      ))}
    </div>
  );
}

type TickProps = {
  isOn: boolean;
  /** Some of what it stands for is ticked, and some is not. */
  isSome?: boolean;
  isOff?: boolean;
  onTurn: (isOn: boolean) => void;
  /** Only for where it stands and how wide it is. */
  className?: string;
  children: ReactNode;
};

export const Tick = ({ isOn, isSome = false, isOff, onTurn, className = "", children }: TickProps) => (
  <label className={`part-tick ${className}`}>
    <input
      type="checkbox"
      checked={isOn}
      disabled={isOff}
      ref={(box) => {
        if (box) box.indeterminate = isSome;
      }}
      onChange={(event) => onTurn(event.target.checked)}
    />
    <Shape of={isSome ? theme.signs.some : theme.signs.tick} />
    {children}
  </label>
);

export const Switch = ({ isOn, onTurn, children }: Pick<TickProps, "isOn" | "onTurn" | "children">) => (
  <label className="part-tick">
    <input type="checkbox" role="switch" checked={isOn} onChange={(event) => onTurn(event.target.checked)} />
    {children}
  </label>
);
