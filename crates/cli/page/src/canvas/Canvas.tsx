// The board: cards on a grid, with wires between them. It can be moved and zoomed, and cards
// can be dragged, all with the mouse, a touchpad or the keyboard.
//
// It only says where a card should go and which one was chosen. Whoever uses it keeps both.
//
// A pane of glass lies over the board and takes the mouse, the wheel and touch, and the boxes
// of the cards say which one was meant. If the cards took them, the browser would sort the
// area of everything that is drawn in every frame: 14 ms with 200 cards, and now 1 ms.

import "./canvas.css";
import {
  useEffect, useId, useLayoutEffect, useMemo, useRef, useState,
  type Clicked, type CSSProperties, type Focused, type Pointed, type Pressed,
} from "../react.ts";
import { CardFace } from "./CardFace.tsx";
import { endsOf, sizeOf, type Card, type Wire } from "./cards.ts";
import { detourOf, type Detour } from "./detour.ts";
import {
  isInside, levelWith, nearestPlace, snap, SQUARE, step, type Box, type Direction, type Point,
} from "./grid.ts";
import { moved, revealing, showingAll, toBoard, zoomed, type View } from "./view.ts";
import { turned } from "./wheel.ts";
import { Wires } from "./Wires.tsx";

type Props = {
  cards: readonly Card[];
  wires: readonly Wire[];
  /** Where each card is, on the grid. */
  places: ReadonlyMap<string, Point>;
  onPlace: (name: string, at: Point) => void;
  chosen: string | null;
  onChoose: (name: string) => void;
  /** Whether cards land on the lines of the grid. */
  isSnapping: boolean;
  onSnap: (isSnapping: boolean) => void;
  /** Puts all cards in order, or takes that back. */
  tidyWords: string;
  onTidy: () => void;
};

/** A card that is being dragged. */
type Held = {
  name: string;
  /** Where on the card the pointer took hold of it. */
  grip: Point;
  /** Where the pointer was and is, in the window of the board. */
  start: Point;
  pointer: Point;
};

/** How far the pointer moves before a click becomes a drag, in pixels. */
const UNSTEADY = 4;

/** This close to the edge, a dragged card moves the board along, by so much in a second. */
const NEAR_EDGE = 40;
const PER_SECOND = 700;
/** The longest pause that counts, so that the board does not jump after one. */
const LONGEST_FRAME = 50;

/** One press of an arrow key, for the board itself. */
const PER_KEY = 3 * SQUARE;
const ZOOM_PER_KEY = 1.2;

/** Shift goes from one strong line of the grid to the next. */
const FAR = 5;

const ARROWS: Record<string, Direction> = {
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
  ArrowDown: "down",
};

/** How long the board stands still before it is drawn sharp again, in milliseconds. */
const STILL = 150;

/** How high the strip with the buttons is. */
const BUTTONS = 34;

const NOWHERE = { x: 0, y: 0 };

export function Canvas({
  cards, wires, places, onPlace, chosen, onChoose, isSnapping, onSnap, tidyWords, onTidy,
}: Props) {
  const frame = useRef<HTMLDivElement>(null);
  const glass = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 0, y: 0, zoom: 1 });
  const [held, setHeld] = useState<Held | null>(null);
  const [isMoving, setMoving] = useState(false);
  const [isOverCard, setOverCard] = useState(false);
  /** Only somebody who uses the keyboard needs to see where the focus is. */
  const [usesPointer, setUsesPointer] = useState(false);
  const [said, say] = useState("");
  /** Ends the drag or the press under way. */
  const letGo = useRef<(() => void) | null>(null);

  const byName = useMemo(() => new Map(cards.map((card) => [card.name, card])), [cards]);
  const boxes = useMemo(() => {
    const box = (card: Card): [string, Box] => [
      card.name,
      { ...(places.get(card.name) ?? NOWHERE), ...sizeOf(card) },
    ];
    return new Map(cards.map(box));
  }, [cards, places]);

  const detours = useMemo(() => {
    const found = new Map<Wire, Detour>();
    for (const wire of wires) {
      const ends = endsOf(wire, byName, (name) => boxes.get(name)!);
      const others = [...boxes].filter(([name]) => name !== wire.from && name !== wire.to);
      const detour = ends && detourOf(...ends, others.map(([, box]) => box));
      if (detour) found.set(wire, detour);
    }
    return found;
  }, [wires, byName, boxes]);

  const othersOf = (name: string) =>
    [...boxes].filter(([other]) => other !== name).map(([, box]) => box);
  const inFrame = (event: { clientX: number; clientY: number }): Point => {
    const { left, top } = frame.current!.getBoundingClientRect();
    return { x: event.clientX - left, y: event.clientY - top };
  };
  /** The card at a point of the window. The last one lies on top. */
  const cardAt = (at: Point): string | null => {
    const point = toBoard(view, at);
    return [...boxes].findLast(([, box]) => isInside(point, box))?.[0] ?? null;
  };
  const sizeOfFrame = () => {
    const { width, height } = frame.current!.getBoundingClientRect();
    return { width, height };
  };

  /** Without the strip at the bottom where the buttons are. */
  const sizeAbove = () => {
    const { width, height } = sizeOfFrame();
    return { width, height: Math.max(height - BUTTONS, height / 2) };
  };

  // The card follows the pointer. The board can move under it at the same time.
  const heldBox = held && boxes.get(held.name);
  const dragTo = (box: Box, name: string, grip: Point, pointer: Point) => {
    const at = toBoard(view, pointer);
    const moved = { ...box, x: at.x - grip.x, y: at.y - grip.y };
    const others = othersOf(name);
    return { box: moved, landing: { ...moved, ...nearestPlace(moved, others, isSnapping) }, others };
  };
  const drag = held && heldBox ? dragTo(heldBox, held.name, held.grip, held.pointer) : null;
  // The end of a drag comes from the browser, which needs what was drawn last.
  const latest = useRef({ dragTo, held, onPlace });
  useLayoutEffect(() => {
    latest.current = { dragTo, held, onPlace };
  });

  /** Until the user moves something, the board keeps showing all of it, also when cards grow. */
  const showsAll = useRef(true);
  const help = useId();
  const seeAll = () => {
    showsAll.current = true;
    setView(showingAll([...boxes.values()], sizeAbove()));
  };
  const look = (change: (view: View) => View) => {
    showsAll.current = false;
    setView(change);
  };
  useLayoutEffect(() => {
    // Nothing fits into a board that is not shown, and it gets its size again later.
    const again = () => showsAll.current && sizeOfFrame().width > 0 && seeAll();
    again();
    // Also when the window gets another size.
    const watch = new ResizeObserver(again);
    watch.observe(frame.current!);
    return () => watch.disconnect();
  }, [boxes]);

  // React listens to the wheel without being allowed to stop the page from moving.
  useEffect(() => {
    const element = glass.current!;
    const turn = (event: WheelEvent) => {
      event.preventDefault();
      // Firefox counts in lines only for those who ask for that first.
      const { deltaMode } = event;
      const { deltaX, deltaY, ctrlKey, metaKey, shiftKey } = event;
      const { wheelDeltaY } = event as WheelEvent & { wheelDeltaY?: number };
      const all = { deltaMode, deltaX, deltaY, wheelDeltaY, ctrlKey, metaKey, shiftKey };
      const at = inFrame(event);
      look((view) => turned(view, all, at));
    };
    element.addEventListener("wheel", turn, { passive: false });
    return () => {
      element.removeEventListener("wheel", turn);
      letGo.current?.();
    };
  }, []);

  const isHolding = held !== null;
  useEffect(() => {
    if (!isHolding) return;
    let before = performance.now();
    let next = requestAnimationFrame(function follow(now) {
      // Screens differ in how many frames they show.
      const far = (PER_SECOND * Math.min(LONGEST_FRAME, Math.max(0, now - before))) / 1000;
      before = now;
      const { held } = latest.current;
      if (held) {
        const { start, pointer } = held;
        const { width, height } = sizeOfFrame();
        // A card can be near the edge already. It then has to go further out.
        const pull = (from: number, at: number, space: number) =>
          at < Math.min(NEAR_EDGE, from) ? far : at > Math.max(space - NEAR_EDGE, from) ? -far : 0;
        const by = { x: pull(start.x, pointer.x, width), y: pull(start.y, pointer.y, height) };
        if (by.x !== 0 || by.y !== 0) look((view) => moved(view, by));
      }
      next = requestAnimationFrame(follow);
    });
    return () => cancelAnimationFrame(next);
  }, [isHolding]);

  const takeHold = (event: Pointed) => {
    if (letGo.current || !event.isPrimary || event.button > 1) return;
    const { pointerId } = event;
    const start = inFrame(event);
    const name = cardAt(start);
    const box = name === null ? undefined : boxes.get(name);
    // The middle button moves the board, also if it starts on a card.
    const takesCard = name !== null && box !== undefined && event.button === 0;
    const at = toBoard(view, start);
    const grip = box ? { x: at.x - box.x, y: at.y - box.y } : NOWHERE;
    let before = start;
    let isDrag = false;

    // Another finger is not the one that holds it.
    const isOther = (event: PointerEvent) => event.pointerId !== pointerId;
    const move = (event: PointerEvent) => {
      if (isOther(event)) return;
      // It was released where this page could not hear it.
      if (event.buttons === 0) return end();
      const pointer = inFrame(event);
      if (!isDrag) {
        if (Math.hypot(pointer.x - start.x, pointer.y - start.y) < UNSTEADY) return;
        isDrag = true;
        // From now on, nothing but the user moves the board.
        showsAll.current = false;
        if (!takesCard) setMoving(true);
      }
      if (takesCard) {
        setHeld({ name, grip, start, pointer });
      } else {
        const by = { x: pointer.x - before.x, y: pointer.y - before.y };
        look((view) => moved(view, by));
      }
      before = pointer;
    };
    const drop = (event: PointerEvent) => {
      if (isOther(event)) return;
      const { dragTo, onPlace } = latest.current;
      if (takesCard && isDrag) {
        // Where the pointer is now. What was drawn last can be a moment older.
        const { x, y } = dragTo(box, name, grip, inFrame(event)).landing;
        onPlace(name, { x, y });
        say(whereTo(name, { x, y }));
      } else if (takesCard && !isDrag) {
        onChoose(name);
      }
      end();
    };
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      end();
    };
    const lose = (event: PointerEvent) => {
      if (!isOther(event)) end();
    };
    const end = () => {
      letGo.current = null;
      setHeld(null);
      setMoving(false);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", drop);
      window.removeEventListener("pointercancel", lose);
      window.removeEventListener("keydown", cancel, true);
    };
    letGo.current = end;
    setUsesPointer(true);
    // The glass itself cannot have the focus.
    const mark = takesCard ? `[data-card="${CSS.escape(name)}"]` : null;
    const button = mark === null ? null : frame.current!.querySelector<HTMLElement>(mark);
    (button ?? frame.current!).focus({ preventScroll: true });
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", drop);
    window.addEventListener("pointercancel", lose);
    window.addEventListener("keydown", cancel, true);
  };

  /** Larger or smaller around the middle, or back to the real size. */
  const zoomBy = (factor: number | null) => {
    const { width, height } = sizeOfFrame();
    const middle = { x: width / 2, y: height / 2 };
    look((view) => zoomed(view, factor ?? 1 / view.zoom, middle));
  };

  const press = (event: Pressed) => {
    setUsesPointer(false);
    // Ctrl and plus belongs to the browser.
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const direction = ARROWS[event.key];
    const name = nameAt(event.target);
    const box = name === null ? undefined : boxes.get(name);
    if (direction && name !== null && box) {
      const at = step(box, direction, event.shiftKey ? FAR : 1, othersOf(name), isSnapping);
      onPlace(name, at);
      say(whereTo(name, at));
      look((view) => revealing(view, { ...box, ...at }, sizeAbove()));
    } else if (direction) {
      const x = { left: PER_KEY, right: -PER_KEY, up: 0, down: 0 }[direction];
      const y = { left: 0, right: 0, up: PER_KEY, down: -PER_KEY }[direction];
      look((view) => moved(view, { x, y }));
    } else if (event.key === "+" || event.key === "=") {
      zoomBy(ZOOM_PER_KEY);
    } else if (event.key === "-") {
      zoomBy(1 / ZOOM_PER_KEY);
    } else if (event.key === "0") {
      zoomBy(null);
    } else if (event.key === "f" || event.key === "F") {
      seeAll();
    } else {
      return;
    }
    event.preventDefault();
  };

  const reveal = (event: Focused) => {
    const name = nameAt(event.target);
    const box = name === null ? undefined : boxes.get(name);
    // After a click, nothing should move away under the pointer.
    if (!box || letGo.current) return;
    setView((view) => revealing(view, box, sizeAbove()));
  };

  /** From Enter, and from programs that read the screen. */
  const choose = (event: Clicked) => {
    const name = nameAt(event.target);
    if (name !== null) onChoose(name);
  };

  // While the view changes, the browser moves the picture it has. Afterwards it paints again,
  // because text that was only made larger is not sharp.
  const isFirst = useRef(true);
  const [isChanging, setChanging] = useState(false);
  useEffect(() => {
    if (isFirst.current) {
      isFirst.current = false;
      return;
    }
    setChanging(true);
    const later = setTimeout(() => setChanging(false), STILL);
    return () => clearTimeout(later);
  }, [view]);

  const placeOf = (name: string): Point =>
    drag && name === held?.name ? drag.box : (boxes.get(name) ?? NOWHERE);
  const heldAt = drag?.box;
  // While the board only moves, nothing in it changes.
  const content = useMemo(
    () => (
      <>
        <Wires
          wires={wires}
          cards={byName}
          placeOf={placeOf}
          detours={detours}
          chosen={chosen}
          held={held && held.name}
        />
        {cards.map((card) => {
          const { x, y } = placeOf(card.name);
          const isHeld = heldAt !== undefined && card.name === held?.name;
          return (
            <CardFace
              key={card.name}
              card={card}
              x={x}
              y={y}
              isChosen={card.name === chosen}
              isHeld={isHeld}
            />
          );
        })}
      </>
    ),
    [cards, wires, byName, boxes, chosen, heldAt?.x, heldAt?.y, held?.name],
  );

  // The grid is a little larger than the window and moves by less than a strong square, so
  // that it does not have to be painted again. Far away, the fine lines would only be grey.
  const square = SQUARE * view.zoom;
  const strong = FAR * square;
  const within = (at: number) => (((at % strong) + strong) % strong) - strong;
  const grid = {
    "--square": `${square}px`,
    transform: `translate(${within(view.x)}px, ${within(view.y)}px)`,
  } as CSSProperties;
  return (
    <div
      ref={frame}
      className="canvas"
      tabIndex={0}
      role="group"
      aria-label="Board"
      aria-describedby={help}
      data-pointer={usesPointer || undefined}
      data-changing={isChanging || held !== null || undefined}
      onKeyDown={press}
      onFocus={reveal}
      onClick={choose}
    >
      <p id={help} className="unseen">
        Tab goes to the next card, Enter shows it, and the arrow keys move it by one square, or
        by five with Shift. Escape cancels a drag. On the board itself, the arrow keys move the
        view. Plus and minus zoom, 0 is the real size, and F shows all cards.
      </p>
      <div className="grid" data-far={square < SQUARE / 2 || undefined} style={grid} />
      <div
        className="world"
        style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})` }}
      >
        {drag && <Landing box={drag.landing} others={drag.others} />}
        {content}
      </div>
      <div
        ref={glass}
        className="glass"
        aria-hidden="true"
        data-over={isOverCard || undefined}
        data-holds={held !== null || isMoving || undefined}
        onPointerDown={takeHold}
        onPointerMove={(event) => setOverCard(cardAt(inFrame(event)) !== null)}
        // Or the browser takes the focus away again, or scrolls with the middle button.
        onMouseDown={(event) => event.preventDefault()}
      />
      <div className="corner">
        <button
          type="button"
          onClick={() => {
            onTidy();
            // Cards that go somewhere else now are shown too.
            seeAll();
          }}
        >
          {tidyWords}
        </button>
        <button type="button" aria-pressed={isSnapping} onClick={() => onSnap(!isSnapping)}>
          Snap: {isSnapping ? "on" : "off"}
        </button>
        <button type="button" aria-label="Smaller" onClick={() => zoomBy(1 / ZOOM_PER_KEY)}>−</button>
        <button type="button" onClick={() => zoomBy(null)}>100%</button>
        <button type="button" aria-label="Larger" onClick={() => zoomBy(ZOOM_PER_KEY)}>+</button>
        <button type="button" onClick={seeAll}>See all</button>
      </div>
      <p className="unseen" role="status">
        {said}
      </p>
    </div>
  );
}

/** Where the card would land, and with which cards it would be level there. */
function Landing({ box, others }: { box: Box; others: Box[] }) {
  const { x, y, width, height } = box;
  return (
    <>
      <div
        className="landing"
        style={{ width, height, transform: `translate(${x}px, ${y}px)` }}
      />
      <svg className="levels" aria-hidden="true">
        {levelWith(box, others).map(({ from, to }) => (
          <path
            key={from.x === to.x ? "down" : "across"}
            d={`M${from.x} ${from.y}L${to.x} ${to.y}`}
          />
        ))}
      </svg>
    </>
  );
}

/** The card that was hit, if any. */
function nameAt(target: EventTarget): string | null {
  const card = target instanceof Element ? target.closest("[data-card]") : null;
  return card?.getAttribute("data-card") ?? null;
}

const whereTo = (name: string, { x, y }: Point) =>
  `${name} moved to column ${snap({ x, y }).x / SQUARE}, row ${snap({ x, y }).y / SQUARE}`;
