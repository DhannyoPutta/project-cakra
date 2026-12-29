// The row on top of an area: what it is about, its tabs, and at the end what one can do with it.
// The middle of all letters in it is on one line.

import "./tabs.css";
import type { Clicked, Pointed, Pressed, ReactNode } from "../react.ts";

type BarProps = {
  /** For a row that is taken to move all of its tabs. */
  onPointerDown?: (event: Pointed) => void;
  /** Only the row is left, and a click on it opens what belongs to it. */
  isClosed?: boolean;
  onClick?: (event: Clicked) => void;
  children: ReactNode;
};

export const Bar = ({ isClosed, children, ...hands }: BarProps) => (
  <header className="part-bar" data-is={isClosed ? "closed" : hands.onPointerDown && "loose"} {...hands}>{children}</header>
);

/** What the area is about. It has an edge of its own, or it would look like a tab. A quiet one is
 * for where another place says it already. */
export const Name = ({ isQuiet, children }: { isQuiet?: boolean; children: ReactNode }) => (
  <h2 className="part-name" data-quiet={isQuiet || undefined}>{children}</h2>
);

type TabsProps = {
  /** Which one is open, counted from 0. */
  at: number;
  count: number;
  /** Somebody goes to this one with the arrow keys. */
  onGo: (at: number) => void;
  /** On the top edge of the page, in front of what they belong to. */
  isTop?: boolean;
  ref: { current: HTMLDivElement | null };
  children: ReactNode;
};

export function Tabs({ at, count, onGo, isTop, ref, children }: TabsProps) {
  const goOn = (event: Pressed) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    // Something else can stand between them, such as what closes one.
    if (by === undefined || !(event.target as Element).matches("[role=tab]")) return;
    event.preventDefault();
    const next = (at + by + count) % count;
    onGo(next);
    focusTab(ref.current!, next);
  };
  return (
    <div ref={ref} className={isTop ? "part-tops" : "part-tabs"} role="tablist" onKeyDown={goOn}>
      {children}
    </div>
  );
}

/** Brings the keyboard to one of the tabs, counted from 0. */
export const focusTab = (tabs: HTMLElement, at: number) =>
  tabs.querySelectorAll<HTMLElement>("[role=tab]")[at]!.focus();

type TabProps = {
  id: string;
  /** The `id` of what it shows. */
  shows: string;
  isOn: boolean;
  onClick: () => void;
  onPointerDown: (event: Pointed) => void;
  onContextMenu: (event: Clicked) => void;
  /** It is about something else than those before it. */
  isApart?: boolean;
  /** To find it again by its name. */
  name?: string;
  children: ReactNode;
};

export const Tab = ({ id, shows, isOn, isApart, name, children, ...hands }: TabProps) => (
  <button
    type="button"
    className="part-tab"
    role="tab"
    id={id}
    data-tab={name}
    data-apart={isApart || undefined}
    aria-selected={isOn}
    aria-controls={shows}
    tabIndex={isOn ? 0 : -1}
    {...hands}
  >
    {children}
  </button>
);
