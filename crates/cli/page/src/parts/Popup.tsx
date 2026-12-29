// A small menu at a point, with a line for each thing that one can do, or with a few fields. It
// never goes over the edge of what it stands in, and goes away with Escape or when one does
// something else.

import "./popup.css";
import { useEffect, useLayoutEffect, useRef, type ReactNode } from "../react.ts";

type Props = {
  title: string;
  /** Where it opens, in what it stands in. */
  x: number;
  y: number;
  /** What opened it. It gets the focus back. If it says that it is expanded, it closes it itself. */
  opener: HTMLElement;
  onClose: () => void;
  children: ReactNode;
};

export function Popup({ title, x, y, opener, onClose, children }: Props) {
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const menu = place.current!;
    const put = () => {
      if (!menu.offsetParent) return;
      const { clientWidth, clientHeight } = menu.offsetParent;
      const within = (at: number, size: number, room: number) => `${Math.max(0, Math.min(at, room - size))}px`;
      menu.style.left = within(x, menu.offsetWidth, clientWidth);
      menu.style.top = within(y, menu.offsetHeight, clientHeight);
    };
    put();
    // What is in it can come later.
    const watch = new ResizeObserver(put);
    watch.observe(menu);
    return () => watch.disconnect();
  }, [x, y]);
  useLayoutEffect(() => place.current!.focus(), [x, y]);
  const isLeft = (to: Node) =>
    !place.current!.contains(to) && !(opener.hasAttribute("aria-expanded") && opener.contains(to));
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const click = (event: PointerEvent) => {
      if (isLeft(event.target as Node)) close.current();
    };
    // The keyboard can be on what opened it, which is not in here.
    const press = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      close.current();
    };
    window.addEventListener("pointerdown", click);
    opener.addEventListener("keydown", press);
    return () => {
      window.removeEventListener("pointerdown", click);
      opener.removeEventListener("keydown", press);
    };
  }, [opener]);
  return (
    <div
      ref={place}
      className="part-popup"
      role="group"
      aria-label={title}
      tabIndex={-1}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.stopPropagation();
        onClose();
        opener.focus();
      }}
      onBlur={(event) => {
        // Not when the whole window lost it.
        if (event.relatedTarget && isLeft(event.relatedTarget)) onClose();
      }}
    >
      <h2>{title}</h2>
      {children}
    </div>
  );
}
