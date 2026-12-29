// What lies above the page goes away as soon as somebody does something else.

import { useEffect, useRef } from "../react.ts";

/** Calls `onAway` after a click elsewhere, or when what opened `place` moves away from it. */
export function useAway(place: { current: HTMLElement | null }, opener: HTMLElement, onAway: () => void): void {
  const away = useRef(onAway);
  away.current = onAway;
  useEffect(() => {
    const isIn = ({ target }: Event) =>
      target instanceof Node && (place.current!.contains(target) || (target !== document && opener.contains(target)));
    const move = (event: Event) => {
      if (!isIn(event)) away.current();
    };
    // The board does not scroll, and a click there does not take the keyboard away.
    const all = ["scroll", "wheel", "pointerdown"];
    for (const one of all) window.addEventListener(one, move, { capture: true, passive: true });
    window.addEventListener("resize", move);
    return () => {
      for (const one of all) window.removeEventListener(one, move, true);
      window.removeEventListener("resize", move);
    };
  }, [opener]);
}
