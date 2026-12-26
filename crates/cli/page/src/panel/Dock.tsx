// The cards and the panel next to each other. The edge between them can be dragged, and the
// panel can be hidden or moved to the other side. Everything also works with the keyboard.

import "./dock.css";
import {
  useEffect, useRef, useState, type Clicked, type Pointed, type Pressed, type ReactNode,
} from "../react.ts";
import { post } from "../server.ts";
import { theme } from "../theme.ts";
import { limits, sideAt, sized, sizeName, USUAL, type Place, type Side } from "./dock.ts";

/** What the panel needs for its own row. */
export type Bar = {
  isHidden: boolean;
  /** For the row itself, which is taken to move the panel. */
  onPointerDown: (event: Pointed) => void;
  onClick: (event: Clicked) => void;
  buttons: ReactNode;
};

type Props = {
  first: Place;
  /** A question has to be seen, also if the panel is hidden. */
  isAsking: boolean;
  cards: ReactNode;
  panel: (bar: Bar) => ReactNode;
};

/** How far the pointer moves before a click becomes a drag, in pixels. */
const UNSTEADY = 8;
const PER_KEY = 20;

/** Half of the strip with the edge. */
const HALF = 6;

const isText = (what: EventTarget | null) =>
  what instanceof HTMLElement && (what.isContentEditable || what.matches("input, textarea, select"));

export function Dock({ first, isAsking, cards, panel }: Props) {
  const room = useRef<HTMLDivElement>(null);
  const { place, setPlace } = useDock(first);
  const { side } = place;
  const isHidden = place.is_hidden && !isAsking;
  /** Where the panel would go if it was let go now. */
  const [target, setTarget] = useState<Side | null>(null);
  const letGo = useRef<(() => void) | null>(null);
  useEffect(() => () => letGo.current?.(), []);

  const roomNow = () => room.current!.getBoundingClientRect();
  const resize = (size: (now: number) => number) =>
    setPlace((place) => sized(place, size(shownSize()), roomNow()));
  /** If the window is small, it is smaller than what was asked for. */
  const shownSize = () =>
    room.current!.querySelector(".dock")!.getBoundingClientRect()[sizeName(side)];

  const toggle = () => {
    if (isAsking) return;
    const button = () => room.current?.querySelector<HTMLElement>(".hide");
    const wasInside = room.current!.querySelector(".dock")!.contains(document.activeElement);
    setPlace((place) => ({ ...place, is_hidden: !place.is_hidden }));
    // What had the focus can be gone now.
    if (wasInside) button()?.focus();
  };
  const latest = useRef(toggle);
  latest.current = toggle;
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const isPlain = !(event.ctrlKey || event.metaKey || event.altKey || event.repeat);
      if (event.key.toLowerCase() !== "p" || !isPlain || isText(event.target)) return;
      event.preventDefault();
      latest.current();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, []);

  /** Follows the pointer until it is let go. `drop` is not called if that was taken back. */
  const hold = (event: Pointed, move: (event: PointerEvent) => void, drop: () => void) => {
    if (letGo.current || !event.isPrimary || event.button !== 0) return;
    const { pointerId } = event;
    // Or a page in the panel would take the pointer when it is above it.
    event.currentTarget.setPointerCapture(pointerId);
    const moved = (event: PointerEvent) => {
      if (event.pointerId !== pointerId) return;
      // It was released where this page could not hear it.
      if (event.buttons === 0) return end();
      move(event);
    };
    const dropped = (event: PointerEvent) => {
      if (event.pointerId !== pointerId) return;
      end();
      drop();
    };
    const lost = (event: PointerEvent) => {
      if (event.pointerId === pointerId) end();
    };
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      end();
    };
    const end = () => {
      letGo.current = null;
      setTarget(null);
      window.removeEventListener("pointermove", moved);
      window.removeEventListener("pointerup", dropped);
      window.removeEventListener("pointercancel", lost);
      window.removeEventListener("keydown", cancel, true);
    };
    letGo.current = end;
    window.addEventListener("pointermove", moved);
    window.addEventListener("pointerup", dropped);
    window.addEventListener("pointercancel", lost);
    window.addEventListener("keydown", cancel, true);
  };

  const takeEdge = (event: Pointed) => {
    const { right, bottom } = roomNow();
    hold(
      event,
      ({ clientX, clientY }) =>
        resize(() => (side === "right" ? right - clientX : bottom - clientY) - HALF),
      () => {},
    );
  };
  const pressEdge = (event: Pressed) => {
    const by = side === "right"
      ? { ArrowLeft: PER_KEY, ArrowRight: -PER_KEY }[event.key]
      : { ArrowUp: PER_KEY, ArrowDown: -PER_KEY }[event.key];
    if (by === undefined) return;
    event.preventDefault();
    resize((now) => now + by);
  };

  const isButton = (event: { target: EventTarget }) => (event.target as Element).closest("button") !== null;
  const takeBar = (event: Pointed) => {
    if (isHidden || isButton(event)) return;
    const { clientX, clientY } = event;
    let to: Side | null = null;
    hold(
      event,
      (event) => {
        if (to === null && Math.hypot(event.clientX - clientX, event.clientY - clientY) < UNSTEADY) return;
        const room = roomNow();
        to = sideAt({ x: event.clientX - room.left, y: event.clientY - room.top }, room);
        setTarget(to);
      },
      () => to && move(to),
    );
  };
  const move = (side: Side) => setPlace((place) => ({ ...place, side }));

  const other = side === "right" ? "bottom" : "right";
  const bar: Bar = {
    isHidden,
    onPointerDown: takeBar,
    onClick: (event) => {
      if (isHidden && !isButton(event)) toggle();
    },
    buttons: (
      <span className="signs">
        {!isHidden && (
          <Sign
            words={`Move to the ${other}`}
            shape={other === "right" ? theme.signs.toRight : theme.signs.toBottom}
            onClick={() => move(other)}
          />
        )}
        <Sign
          className="hide"
          words={isHidden ? "Show (P)" : "Hide (P)"}
          shape={isHidden ? theme.signs.show : theme.signs.hide}
          onClick={toggle}
        />
      </span>
    ),
  };
  const size = place[sizeName(side)];
  const [least, most] = room.current ? limits(side, roomNow()) : [0, size];
  return (
    <div ref={room} className="room" data-side={isHidden ? "bottom" : side} data-hidden={isHidden || undefined}>
      {cards}
      {!isHidden && (
        <div
          className="edge"
          role="separator"
          aria-label="Size of the panel"
          aria-orientation={side === "right" ? "vertical" : "horizontal"}
          aria-valuemin={least}
          aria-valuemax={most}
          aria-valuenow={Math.min(size, most)}
          tabIndex={0}
          onPointerDown={takeEdge}
          onDoubleClick={() => resize(() => USUAL[sizeName(side)])}
          onKeyDown={pressEdge}
        >
          <i />
        </div>
      )}
      <div className="dock" style={isHidden ? undefined : { flexBasis: size }}>
        {panel(bar)}
      </div>
      {target && (
        <div className="target" data-side={target} style={{ [sizeName(target)]: place[sizeName(target)] }}>
          {target === "right" ? "Right side" : "Bottom"}
        </div>
      )}
    </div>
  );
}

type SignProps = { className?: string; words: string; shape: string; onClick: () => void };

function Sign({ className = "", words, shape, onClick }: SignProps) {
  return (
    <button type="button" className={`sign ${className}`} title={words} aria-label={words} onClick={onClick}>
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d={shape} />
      </svg>
    </button>
  );
}

/** How long nothing more has to happen before it is kept, in milliseconds. */
const QUIET = 300;

/** It follows the pointer at once, and the server only keeps it for the next time. */
function useDock(first: Place) {
  const [place, setPlace] = useState(first);
  const kept = useRef(place);
  useEffect(() => {
    if (place === kept.current) return;
    const timer = setTimeout(() => {
      kept.current = place;
      // If that fails, the panel is somewhere else the next time, and nothing is lost.
      post("/api/panel", place).catch(() => {});
    }, QUIET);
    return () => clearTimeout(timer);
  }, [place]);
  return { place, setPlace };
}
