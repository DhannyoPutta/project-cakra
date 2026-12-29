// What the page says by itself: that something happened and what one can do about it, or why a
// place is empty.

import "./message.css";
import type { ReactNode } from "../react.ts";
import { Buttons } from "./Button.tsx";

type MessageProps = {
  /** Something new, something to notice, or a mistake. */
  is: "news" | "note" | "wrong";
  /** `alert` interrupts whoever listens to the page, `status` waits. */
  role?: "alert" | "status";
  /** What it is about as a whole, if nothing around it says that. */
  about?: string;
  /** Buttons for what one can do, at the right. */
  acts?: ReactNode;
  children: ReactNode;
};

export const Message = ({ is, role, about, acts, children }: MessageProps) => (
  <section className="part-message" data-is={is} aria-label={about}>
    <div role={role}>{children}</div>
    {acts && <Buttons>{acts}</Buttons>}
  </section>
);

type EmptyProps = {
  /** Paragraphs that say why. */
  children: ReactNode;
  /** How far it is, from 0 to 1, if it only is not ready yet. */
  part?: number | undefined;
  isFailed?: boolean;
  /** The button for what helps. */
  act?: ReactNode;
};

/** In a place where nothing is yet. */
export const Empty = ({ children, part, isFailed, act }: EmptyProps) => (
  <div className="part-empty" data-failed={isFailed || undefined}>
    {children}
    {part !== undefined && (
      <span className="part-far" role="progressbar" aria-label="How far it is" aria-valuenow={Math.floor(100 * part)}>
        <i style={{ width: `${100 * part}%` }} />
      </span>
    )}
    {act}
  </div>
);
