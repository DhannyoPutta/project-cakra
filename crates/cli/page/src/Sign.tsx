// A small button with only a sign on it. Its words show under the pointer.

import "./sign.css";
import type { ClickedButton } from "./react.ts";

type Props = {
  className?: string;
  words: string;
  shape: string;
  /** For one that opens something: whether that is open. */
  isOpen?: boolean;
  onClick: (event: ClickedButton) => void;
};

export function Sign({ className = "", words, shape, isOpen, onClick }: Props) {
  return (
    <button
      type="button"
      className={`sign ${className}`}
      title={words}
      aria-label={words}
      aria-expanded={isOpen}
      onClick={onClick}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d={shape} />
      </svg>
    </button>
  );
}
