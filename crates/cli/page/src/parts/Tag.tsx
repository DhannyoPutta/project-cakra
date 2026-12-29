// Short words with an edge around them.

import "./tag.css";
import type { ReactNode } from "../react.ts";
import { theme } from "../theme.ts";
import { Sign } from "./Button.tsx";

/** What something is, such as O(n). */
export const Tag = ({ children }: { children: ReactNode }) => <span className="part-tag">{children}</span>;

type ChipProps = {
  children: string;
  /** What the sign on it does, for screen readers and under the pointer. */
  remove: string;
  onRemove: () => void;
};

/** Something that somebody chose, and can take away again. */
export const Chip = ({ children, remove, onRemove }: ChipProps) => (
  <span className="part-chip">
    <span title={children}>{children}</span>
    <Sign isLow words={remove} sign={theme.signs.close} onClick={onRemove} />
  </span>
);
