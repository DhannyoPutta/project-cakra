// Something that follows the pointer until it is let go. Escape takes it back. After that it was
// no click, wherever it was let go.

import "./hold.css";
import { useEffect, useRef, type Pointed } from "./react.ts";

/** How far the pointer moves before a click becomes a drag, in pixels. */
export const UNSTEADY = 8;

/** What happens while it is held. */
type While = {
  move: (event: PointerEvent) => void;
  /** Not called if it was taken back. */
  drop?: () => void;
  /** Always the last. */
  end?: () => void;
};

export function useHold() {
  const letGo = useRef<(() => void) | null>(null);
  useEffect(() => () => letGo.current?.(), []);
  return (event: Pointed, { move, drop, end }: While) => {
    if (letGo.current || !event.isPrimary || event.button !== 0) return;
    const { pointerId, clientX, clientY } = event;
    let isFar = false;
    // Or a page in an area would take the pointer when it is above it.
    event.currentTarget.setPointerCapture(pointerId);
    const moved = (event: PointerEvent) => {
      if (event.pointerId !== pointerId) return;
      // It was released where this page could not hear it.
      if (event.buttons === 0) return over(true);
      isFar ||= Math.hypot(event.clientX - clientX, event.clientY - clientY) >= UNSTEADY;
      move(event);
    };
    const dropped = (event: PointerEvent) => {
      if (event.pointerId !== pointerId) return;
      drop?.();
      over(true);
    };
    const lost = (event: PointerEvent) => {
      if (event.pointerId === pointerId) over(true);
    };
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      over();
    };
    const over = (isUp = false) => {
      letGo.current = null;
      window.removeEventListener("pointermove", moved);
      window.removeEventListener("pointerup", dropped);
      window.removeEventListener("pointercancel", lost);
      window.removeEventListener("keydown", cancel, true);
      if (isFar) noClick(isUp);
      end?.();
    };
    letGo.current = () => over();
    window.addEventListener("pointermove", moved);
    window.addEventListener("pointerup", dropped);
    window.addEventListener("pointercancel", lost);
    window.addEventListener("keydown", cancel, true);
  };
}

/** The browser says that it was a click when the pointer is let go above what it took, at once
 * after that. `isUp` is whether it was let go already. */
function noClick(isUp: boolean) {
  const stop = (event: MouseEvent) => event.stopPropagation();
  const soon = () => setTimeout(end);
  const end = () => {
    window.removeEventListener("click", stop, true);
    window.removeEventListener("pointerup", soon);
    window.removeEventListener("pointerdown", end, true);
  };
  window.addEventListener("click", stop, true);
  // The next one is meant, also if it comes at once.
  window.addEventListener("pointerdown", end, true);
  if (isUp) soon();
  else window.addEventListener("pointerup", soon);
}
