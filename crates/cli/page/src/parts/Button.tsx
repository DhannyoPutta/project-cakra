// Everything that is pressed: a button with words, or one with only a sign on it.
//
// One question has one `main` button. The others are `plain`, or `text` where they stand among
// words. `isLow` is for tight rows.

import "./button.css";
import type { ClickedButton, ReactNode } from "../react.ts";

type Both = {
  isLow?: boolean;
  /** It stays in reach of the keyboard and does nothing, so that nobody loses their place. */
  isOff?: boolean;
  /** For one that opens something: whether that is open. */
  isOpen?: boolean | undefined;
  isFirst?: boolean;
  /** Only for where it stands and how wide it is. */
  className?: string;
};

type ButtonProps = Both & {
  kind?: "main" | "plain" | "text";
  /** Sends the form that it is in. */
  isSend?: boolean;
  /** What it started is still going on. */
  isWorking?: boolean;
  /** Stands before the words. One of `theme.signs`. */
  sign?: string;
  /** For screen readers, where the words alone do not say what it is about. */
  about?: string;
  onClick?: (event: ClickedButton) => void;
  children: ReactNode;
};

export function Button({
  kind = "plain", isSend, isWorking = false, sign, about, onClick, children, className = "", isLow, isOff = false, isOpen, isFirst,
}: ButtonProps) {
  const isStill = isOff || isWorking;
  return (
    <button
      type={isSend ? "submit" : "button"}
      className={`part-button ${className}`}
      data-kind={kind}
      data-low={isLow || undefined}
      autoFocus={isFirst}
      aria-label={about}
      aria-disabled={isStill || undefined}
      aria-busy={isWorking || undefined}
      aria-expanded={isOpen}
      onClick={(event) => (isStill ? event.preventDefault() : onClick?.(event))}
    >
      {isWorking ? <i className="part-working" /> : sign && <Shape of={sign} />}
      {children}
    </button>
  );
}

type SignProps = Both & {
  /** What it does. Shows under the pointer. */
  words: string;
  sign: string;
  /** For one that stays pressed. */
  isOn?: boolean;
  onClick: (event: ClickedButton) => void;
};

export const Sign = ({ words, sign, isOn, onClick, className = "", isLow, isOff = false, isOpen, isFirst }: SignProps) => (
  <button
    type="button"
    className={`part-button ${className}`}
    data-kind="sign"
    data-low={isLow || undefined}
    title={words}
    autoFocus={isFirst}
    aria-label={words}
    aria-disabled={isOff || undefined}
    aria-expanded={isOpen}
    aria-pressed={isOn}
    onClick={(event) => (isOff ? event.preventDefault() : onClick(event))}
  >
    <Shape of={sign} />
  </button>
);

/** One of `theme.signs`. What it means is always said in words too. */
export const Shape = ({ of }: { of: string }) => (
  <svg className="part-shape" viewBox="0 0 16 16" aria-hidden="true">
    <path d={of} />
  </svg>
);
