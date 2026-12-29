// What one can do with something, behind the button that was pressed: a line for each. The
// button has `isOpen`, and a click on it while the menu is there closes it.

import "./menu.css";
import { useLayoutEffect, useRef, type Pressed, type ReactNode } from "../react.ts";
import { useAway } from "./away.ts";
import { lineWith, nextLine, putBeside } from "./pick.ts";

export type Act = {
  words: string;
  onPick: () => void;
  /** It stays in reach of the keyboard and does nothing. */
  isOff?: boolean;
  /** With a line between it and those above. */
  isApart?: boolean;
};

type Props = {
  /** For screen readers, such as "More about the card Next week". */
  words: string;
  /** It gets the keyboard back. */
  opener: HTMLElement;
  items: readonly Act[];
  onClose: () => void;
};

export function Menu({ words, opener, items, onClose }: Props) {
  const place = useRef<HTMLDivElement>(null);
  const lines = () => [...place.current!.children] as HTMLElement[];
  const put = () => {
    const menu = place.current!;
    const area = areaOf(opener);
    const around = opener.getBoundingClientRect();
    const own = { width: menu.offsetWidth, height: menu.offsetHeight };
    // At the right side, its right edge is that of the button.
    const isRight = around.left + around.width / 2 > area.left + area.width / 2;
    const start = isRight ? around.right - own.width : around.left;
    const { left, top, most } = putBeside(
      { left: start - area.left, top: around.top - area.top, bottom: around.bottom - area.top, width: around.width },
      own,
      area,
    );
    Object.assign(menu.style, { left: `${area.left + left}px`, top: `${area.top + top}px`, maxHeight: `${most}px` });
  };
  useLayoutEffect(() => {
    place.current!.showPopover();
    put();
    lines()[0]?.focus({ preventScroll: true });
  }, []);
  // Beside a button that is not there any more, it would say something about nothing.
  useAway(place, opener, onClose, () => (opener.isConnected ? put() : onClose()));
  const press = (event: Pressed) => {
    const { key } = event;
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (key === "Tab" || key === "Escape") {
      // It closes only this, and Tab goes on from the button.
      opener.focus();
      onClose();
      if (key === "Tab") return;
    } else {
      const at = lines().indexOf(document.activeElement as HTMLElement);
      const isLetter = key.length === 1 && key !== " ";
      const next = isLetter ? lineWith(key, items.map(({ words }) => words), at) : nextLine(key, at, items.length);
      if (next === null) return;
      lines()[next]!.focus();
    }
    event.preventDefault();
    event.stopPropagation();
  };
  return (
    <div
      ref={place}
      className="part-menu"
      popover="manual"
      role="menu"
      aria-label={words}
      onKeyDown={press}
      onBlur={(event) => {
        // Not when the whole window lost it.
        const to = event.relatedTarget;
        if (to && !place.current!.contains(to) && !opener.contains(to)) onClose();
      }}
    >
      {items.map(({ words, onPick, isOff, isApart }) => (
        <Item
          key={words}
          role="menuitem"
          isOff={isOff}
          isApart={isApart}
          onClick={() => {
            // First, because what is picked can bring the keyboard somewhere else.
            opener.focus();
            onClose();
            onPick();
          }}
        >
          {words}
        </Item>
      ))}
    </div>
  );
}

/** What can be seen of the place that the button stands in. */
function areaOf(opener: HTMLElement) {
  let [left, top, right, bottom] = [0, 0, document.documentElement.clientWidth, window.innerHeight];
  for (let one = opener.parentElement; one && one !== document.body; one = one.parentElement) {
    if (getComputedStyle(one).overflowY === "visible") continue;
    const box = one.getBoundingClientRect();
    [left, top] = [Math.max(left, box.left), Math.max(top, box.top)];
    [right, bottom] = [Math.min(right, box.right), Math.min(bottom, box.bottom)];
  }
  return { left, top, width: right - left, height: bottom - top };
}

type ItemProps = {
  onClick: () => void;
  children: ReactNode;
  role?: "menuitem";
  isOff?: boolean | undefined;
  isApart?: boolean | undefined;
  /** At the right, such as the value that one would get. */
  more?: ReactNode;
  /** In a second line, for something long, such as a folder. */
  below?: ReactNode;
};

/** One line of a menu. */
export const Item = ({ onClick, children, role, isOff, isApart, more, below }: ItemProps) => (
  <button
    type="button"
    className="part-item"
    role={role}
    tabIndex={role && -1}
    data-apart={isApart || undefined}
    aria-disabled={isOff || undefined}
    onClick={() => isOff || onClick()}
  >
    <span>{children}</span>
    {/* The space is for whoever hears it. */}
    {more !== undefined && <>{" "}<span className="part-more">{more}</span></>}
    {below !== undefined && <span className="part-below">{below}</span>}
  </button>
);
