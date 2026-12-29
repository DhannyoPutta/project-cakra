// Everything that is pressed: a button with words, or one with only a sign on it.
//
// One question has one `main` button. The others are `plain`, or `text` where they stand among
// words. `isLow` is for tight rows.

import "./button.css";
import type { ClickedButton, OfButton, ReactNode } from "../react.ts";

type Both = {
  isLow?: boolean;
  /** It stays in reach of the keyboard and does nothing, so that nobody loses their place. */
  isOff?: boolean;
  /** For one that opens something: whether that is open. */
  isOpen?: boolean | undefined;
  /** For one that stays pressed. */
  isOn?: boolean | undefined;
  isFirst?: boolean;
  /** Whoever has to bring the keyboard here gets it. */
  ref?: { current: HTMLButtonElement | null };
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
  about?: string | undefined;
  /** Shows under the pointer, and says more than the words. */
  hint?: string;
  onClick?: (event: ClickedButton) => void;
  children: ReactNode;
};

export function Button({
  kind = "plain", isSend, isWorking = false, sign, about, hint, onClick, children, className = "", isLow, isOff = false, isOpen, isOn, isFirst, ref,
}: ButtonProps) {
  const isStill = isOff || isWorking;
  return (
    <button
      ref={ref}
      type={isSend ? "submit" : "button"}
      className={`part-button ${className}`}
      data-kind={kind}
      data-low={isLow || undefined}
      title={hint}
      autoFocus={isFirst}
      aria-label={about}
      aria-disabled={isStill || undefined}
      aria-busy={isWorking || undefined}
      aria-expanded={isOpen}
      aria-pressed={isOn}
      onClick={(event) => (isStill ? event.preventDefault() : onClick?.(event))}
    >
      {isWorking ? <i className="part-working" /> : sign && <Shape of={sign} />}
      <span>{children}</span>
    </button>
  );
}

type SignProps = Both & {
  /** What it does. Shows under the pointer. */
  words: string;
  sign: string;
  /** For screen readers, where the words do not say what it is about. */
  about?: string;
  onClick: (event: ClickedButton) => void;
};

export const Sign = ({ words, sign, about = words, isOn, onClick, className = "", isLow, isOff = false, isOpen, isFirst, ref }: SignProps) => (
  <button
    ref={ref}
    type="button"
    className={`part-button ${className}`}
    data-kind="sign"
    data-low={isLow || undefined}
    title={words}
    autoFocus={isFirst}
    aria-label={about}
    aria-disabled={isOff || undefined}
    aria-expanded={isOpen}
    aria-pressed={isOn}
    onClick={(event) => (isOff ? event.preventDefault() : onClick(event))}
  >
    <Shape of={sign} />
  </button>
);

/** Something larger that is pressed as a whole, such as a card or a line with a run. What is on
 * it is up to the screen, so it has no look of its own. */
export const Press = ({ className = "", ...rest }: Omit<OfButton, "type">) => (
  <button type="button" className={`part-press ${className}`} {...rest} />
);

/** Several that belong together, in a row. */
export const Buttons = ({ children }: { children: ReactNode }) => <div className="part-buttons">{children}</div>;

/** One of `theme.signs`. What it means is always said in words too. */
export const Shape = ({ of }: { of: string }) => (
  <svg className="part-shape" viewBox="0 0 16 16" aria-hidden="true">
    <path d={of} />
  </svg>
);
