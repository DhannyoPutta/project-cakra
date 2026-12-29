// How a page of settings or findings is divided: boxes with a title, and lines with a name on
// the left.

import "./section.css";
import type { ReactNode } from "../react.ts";

type BoxProps = { title?: ReactNode; about?: string; role?: "status"; isOff?: boolean; ref?: { current: HTMLElement | null }; children: ReactNode };

export const Box = ({ title, about, role, isOff, ref, children }: BoxProps) => (
  <section ref={ref} className="part-section" aria-label={about} role={role} data-off={isOff || undefined}>
    {title && <h3>{title}</h3>}
    {children}
  </section>
);

/** Fields and words that belong to one name. All names have the same width, so what belongs to
 * them begins at one edge. */
export const Row = ({ words, children }: { words: string; children: ReactNode }) => (
  <div className="part-row" role="group" aria-label={words || undefined}>
    <span>{words}</span>
    <div>{children}</div>
  </div>
);
