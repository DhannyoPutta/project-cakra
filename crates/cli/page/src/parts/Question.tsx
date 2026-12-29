// What has to be answered before something happens. No button has the focus at first, so that
// nobody says yes by pressing Enter once too often.

import "./question.css";
import { useEffect, useRef, useState, type ReactNode } from "../react.ts";
import { Buttons } from "./Button.tsx";

type Props = {
  /** For screen readers. */
  about: string;
  title?: ReactNode;
  /** What it is about. The arrow keys can scroll it if it is long. */
  children: ReactNode;
  isLong?: boolean;
  /** The buttons. One of them is the main one. */
  acts: ReactNode;
  /** With Escape. This is never a yes. */
  onLeave: () => void;
  /** Only for where it stands and how wide it is. */
  className?: string;
};

export function Question({ about, title, children, isLong, acts, onLeave, className = "" }: Props) {
  const place = useAsking();
  return (
    <section
      ref={place}
      className={`part-question ${className}`}
      role="group"
      aria-label={about}
      tabIndex={-1}
      onKeyDown={(event) => event.key === "Escape" && onLeave()}
    >
      <div className="part-asked" tabIndex={isLong ? 0 : undefined}>
        {title && <h2>{title}</h2>}
        {children}
      </div>
      <Buttons>{acts}</Buttons>
    </section>
  );
}

const isOnNothing = () =>
  document.activeElement === null || document.activeElement === document.body;

/** Takes the focus while a question is there, and gives it back. */
function useAsking() {
  const place = useRef<HTMLElement>(null);
  useEffect(() => {
    // If the focus was in the panel, that is gone by now, and the focus is on nothing.
    const before = isOnNothing() ? null : document.activeElement;
    place.current!.focus();
    // The other tabs are in the page too.
    const project = place.current!.closest<HTMLElement>(".project")!;
    return () => {
      // Back to where one was, unless one went somewhere else.
      if (!isOnNothing() || project.hidden) return;
      // Hidden areas have only a row.
      const panel = project.querySelector(".step .body") ?? project.querySelector(".area .hide");
      const next = before?.isConnected ? before : panel;
      if (next instanceof HTMLElement) next.focus();
    };
  }, []);
  return place;
}

/** So long the buttons of a new question do nothing, in milliseconds. A second click on a
 * button that was there before must not answer what nobody has read. */
const PAUSE = 600;

/** Whether `what` has been there long enough to be answered. */
export function useReady(what: string): boolean {
  const [ready, setReady] = useState<string | null>(null);
  useEffect(() => {
    const timer = setTimeout(() => setReady(what), PAUSE);
    return () => clearTimeout(timer);
  }, [what]);
  return ready === what;
}
