// The board: cards on a grid, with wires between them. It can be moved and zoomed, and cards
// can be dragged, all with the mouse, a touchpad or the keyboard.
//
// It only says where a card should go and which one was chosen. Whoever uses it keeps both.
//
// A pane of glass lies over the board and takes the mouse, the wheel and touch, and the boxes
// of the cards say which one was meant. If the cards took them, the browser would sort the
// area of everything that is drawn in every frame: 14 ms with 200 cards, and now 1 ms.

import "./canvas.css";
import "./world.css";
import {
  atOnce, useEffect, useId, useLayoutEffect, useMemo, useRef, useState,
  type Clicked, type CSSProperties, type Focused, type Pointed, type Pressed, type ReactNode,
} from "../react.ts";
import type { Turn } from "../knobs/knobs.ts";
import { Button } from "../parts/Button.tsx";
import { CardFace, KnobsOnTop } from "./CardFace.tsx";
import { ChartCard } from "./ChartCard.tsx";
import { bendOf, endsOf, foldOf, middleOf as middleOfWay, resultPoint, sizeOf, type Card, type Wire } from "./cards.ts";
import { detourOf, pointsOf, type Detour } from "./detour.ts";
import {
  isInside, levelWith, nearestPlace, snap, SQUARE, step, type Box, type Direction, type Point,
} from "./grid.ts";
import { lanesOf } from "./lanes.ts";
import { notesOf } from "./notes.ts";
import { closedTo, startAt, wireAt, type Start } from "./pull.ts";
import { isSimple, moved, revealing, shiftOfMost, showingAll, showsEach, toBoard, toWindow, zoomed, type View } from "./view.ts";
import { turned } from "./wheel.ts";
import { Wires } from "./Wires.tsx";

type Props = {
  cards: readonly Card[];
  wires: readonly Wire[];
  /** Where each card is, on the grid. */
  places: ReadonlyMap<string, Point>;
  /** Without it, the cards stay where they are. */
  onPlace?: (name: string, at: Point) => void;
  chosen: string | null;
  onChoose: (name: string) => void;
  /** Whether cards land on the lines of the grid. */
  isSnapping: boolean;
  onSnap: (isSnapping: boolean) => void;
  /** Puts all cards in order, or takes that back. */
  tidyWords: string;
  onTidy: () => void;
  /** Without it, there is no layer with stories. */
  telling?: Telling;
  /** Without it, wires can only be looked at. */
  editing?: Editing;
  /** Without it, the values on the cards can only be looked at. */
  turning?: Turning;
  /** Opens the settings of a card, or folds them. */
  onFold?: (name: string) => void;
  /** What is on the cards of charts, by their names. */
  faces?: ReadonlyMap<string, ReactNode>;
};

/** What to do when somebody changes a value on a card. */
export type Turning = {
  onTurn: Turn;
  /** Somebody wants to see all values of a step, because the card does not show them all. */
  onMore: (name: string) => void;
};

/** The layer that shows how the story of each card begins. */
export type Telling = {
  stories: ReadonlyMap<string, string>;
  isOn: boolean;
  onTurn: (isOn: boolean) => void;
  /** Somebody wants to read all of it. */
  onOpen: (name: string) => void;
};

/** What to do when somebody pulls a wire out of a card, or takes one away. */
export type Editing = {
  /** It was let go on a card, */
  onConnect: (from: Start, to: string, at: Point) => void;
  /** or on an empty place of the board. */
  onPull: (from: Start, at: Point) => void;
  onCut: (wire: Wire) => void;
  /** At the left of the strip at the bottom. */
  buttons: ReactNode;
  menu: Menu | null;
  onCloseMenu: () => void;
};

/** Lies above the board. Without a place, it is at the buttons. */
export type Menu = {
  at: Point | null;
  /** The wire to it stays while it is open. */
  from: Start | null;
  /** It has more on it than a few fields. */
  isWide?: boolean;
  content: ReactNode;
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

/** A wire that is being pulled, with where the pointer was and is. */
type Pulled = { from: Start; start: Point; pointer: Point };

/** What is under the pointer. */
type Over = "card" | "point" | "note" | "wire" | null;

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
const BUTTONS = 36;

const NOWHERE = { x: 0, y: 0 };
const NONE: ReadonlySet<string> = new Set();
const NO_NOTES: ReadonlyMap<string, Box> = new Map();

/** How far beside a wire one can click it, in pixels of the window. */
const NEAR_WIRE = 7;
/** So long the second click of a double click can take, in milliseconds. */
const DOUBLE_CLICK = 400;

export function Canvas({
  cards, wires, places, onPlace, chosen, onChoose, isSnapping, onSnap, tidyWords, onTidy,
  telling, editing, turning, onFold, faces,
}: Props) {
  const frame = useRef<HTMLDivElement>(null);
  const glass = useRef<HTMLDivElement>(null);
  const above = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 0, y: 0, zoom: 1 });
  const [held, setHeld] = useState<Held | null>(null);
  const [isMoving, setMoving] = useState(false);
  const [pulled, setPulled] = useState<Pulled | null>(null);
  const [clicked, setClicked] = useState<Wire | null>(null);
  // It may be gone, or be another one now.
  const picked = clicked && wires.includes(clicked) ? clicked : null;
  const [over, setOver] = useState<Over>(null);
  /** Where a card was opened or folded just now. The board may have moved, so the second half of a
   * double click would be on something else. */
  const [turnedAt, setTurnedAt] = useState<Point | null>(null);
  useEffect(() => {
    if (!turnedAt) return;
    const later = setTimeout(() => setTurnedAt(null), DOUBLE_CLICK);
    return () => clearTimeout(later);
  }, [turnedAt]);
  const [overFold, setOverFold] = useState<string | null>(null);
  /** The card under the pointer, and the one in which somebody types. Only these have real fields. */
  const [near, setNear] = useState<string | null>(null);
  const [typedIn, setTypedIn] = useState<string | null>(null);
  /** Only somebody who uses the keyboard needs to see where the focus is. */
  const [usesPointer, setUsesPointer] = useState(false);
  const [said, say] = useState("");
  /** Ends the drag or the press under way. */
  const letGo = useRef<(() => void) | null>(null);

  const byName = useMemo(() => new Map(cards.map((card) => [card.name, card])), [cards]);
  const steps = useMemo(() => cards.filter(({ chart }) => !chart), [cards]);
  const boxes = useMemo(() => {
    const box = (card: Card): [string, Box] => [
      card.name,
      { ...(places.get(card.name) ?? NOWHERE), ...sizeOf(card) },
    ];
    return new Map(cards.map(box));
  }, [cards, places]);

  /** Whether cards show only their name and grade. While somebody zooms, they stay as they are,
   * because another look of 200 cards takes longer than a frame. */
  const [isFar, setFar] = useState(false);
  // What somebody types in is not there far away. The card itself goes on having the keyboard.
  useLayoutEffect(() => {
    const own = isFar && above.current!.contains(document.activeElement) && document.activeElement!.closest("[data-card], [data-knobs]");
    if (!own || own.matches("[data-card]:focus")) return;
    const name = knobsAt(own) ?? nameAt(own)!;
    frame.current!.querySelector<HTMLElement>(`[data-card="${CSS.escape(name)}"]`)!.focus({ preventScroll: true });
  }, [isFar]);

  const stories = telling?.isOn ? telling.stories : null;
  const notes = useMemo(() => (stories ? notesOf(stories, boxes) : NO_NOTES), [stories, boxes]);

  /** What the wire of each chart carries. */
  const shapes = useMemo(() => {
    const shapeOf = ({ from, result }: Wire) => byName.get(from)?.results.find(({ name }) => name === result)?.shape;
    return new Map(wires.flatMap((wire) => {
      const shape = byName.get(wire.to)?.chart && shapeOf(wire);
      return shape ? [[wire.to, shape] as const] : [];
    }));
  }, [wires, byName]);

  const lanes = useMemo(() => lanesOf(wires, byName), [wires, byName]);
  const detours = useMemo(() => {
    const found = new Map<Wire, Detour>();
    for (const wire of wires) {
      const ends = endsOf(wire, byName, (name) => boxes.get(name)!);
      const others = [...boxes].filter(([name]) => name !== wire.from && name !== wire.to);
      const detour = ends && detourOf(...ends, others.map(([, box]) => box), lanes.get(wire));
      if (detour) found.set(wire, detour);
    }
    return found;
  }, [wires, byName, boxes, lanes]);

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
  /** The card with the story at a point of the window. */
  const noteAt = (at: Point): string | null => {
    const point = toBoard(view, at);
    return [...notes].findLast(([, box]) => isInside(point, box))?.[0] ?? null;
  };
  const wireNear = (at: Point): Wire | null => {
    const ways = wires.flatMap((wire): [Wire, Point[]][] => {
      // Without its wire, a chart would be about nothing.
      if (byName.get(wire.to)?.chart) return [];
      const ends = endsOf(wire, byName, (name) => boxes.get(name) ?? NOWHERE);
      return ends ? [[wire, pointsOf(...ends, detours.get(wire) ?? null, lanes.get(wire))]] : [];
    });
    return wireAt(toBoard(view, at), ways, NEAR_WIRE / view.zoom);
  };
  const pointAt = (at: Point) => (editing ? startAt(toBoard(view, at), byName, boxes, view.zoom) : null);
  const seeNear = (at: Point) => {
    if (turning) setNear(cardAt(at));
  };
  /** The card whose settings a click here opens or folds. */
  const foldAt = (at: Point): string | null => {
    const name = onFold && !isFar ? cardAt(at) : null;
    if (name === null) return null;
    const fold = foldOf(byName.get(name)!);
    const below = toBoard(view, at).y - boxes.get(name)!.y;
    return fold && below >= fold.top && below < fold.top + fold.height ? name : null;
  };
  /** The one that was just opened. */
  const opening = useRef<string | null>(null);
  const turnFold = (name: string) => {
    const isOpen = !byName.get(name)!.isOpen;
    // The line stays under the pointer if the card has room below.
    showsAll.current = false;
    opening.current = isOpen ? name : null;
    onFold!(name);
    say(`The settings of ${name} are ${isOpen ? "open" : "folded"}.`);
  };
  const whatIsAt = (at: Point): Over =>
    pointAt(at) ? "point" : cardAt(at) !== null ? "card" : noteAt(at) !== null ? "note" : editing && wireNear(at) ? "wire" : null;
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
  const from = pulled?.from ?? null;
  const closed = useMemo(
    () => (from ? closedTo(from.step, cards, wires) : NONE),
    [from?.step, cards, wires],
  );
  const endOf = (pointer: Point) => {
    const card = cardAt(pointer);
    return { card, isClosed: card !== null && closed.has(card), at: toBoard(view, pointer) };
  };
  const aim = pulled && endOf(pulled.pointer);
  const target = aim && !aim.isClosed ? aim.card : null;
  const latest = useRef({ dragTo, held: held ?? pulled, onPlace, telling, endOf, editing });
  useLayoutEffect(() => {
    latest.current = { dragTo, held: held ?? pulled, onPlace, telling, endOf, editing };
  });

  /** Until the user moves something, the board keeps showing all of it, also when cards grow. */
  const showsAll = useRef(true);
  const help = useId();
  const seeAll = () => {
    showsAll.current = true;
    setView(showingAll([...boxes.values(), ...notes.values()], sizeAbove()));
  };
  const look = (change: (view: View) => View) => {
    showsAll.current = false;
    setView(change);
  };
  /** Where the board was in the page, and which cards it showed then. */
  const settled = useRef<{ place: DOMRect; cards: string } | null>(null);
  useLayoutEffect(() => {
    const all = [...boxes.values(), ...notes.values()];
    const cards = JSON.stringify([...boxes, ...notes]);
    const settle = (place: DOMRect) => {
      // Nothing fits into a board that is not shown, and it gets its size again later.
      if (place.width === 0) return;
      const old = settled.current;
      settled.current = { place, cards };
      const by = old ? old.place.top - place.top : 0;
      const isPushed = by !== 0 && old!.place.width === place.width;
      const isSame = by === 0 && old?.place.height === place.height && old.place.width === place.width;
      if (isSame && old!.cards === cards) return;
      setView((view) => {
        // A warning above came or went. No card moves away from under the pointer for that.
        const same = by === 0 ? view : moved(view, { x: 0, y: by });
        if (!showsAll.current) return same;
        const canStay = isPushed && old!.cards === cards && showsEach(same, all, sizeAbove());
        return canStay ? same : showingAll(all, sizeAbove());
      });
    };
    const measure = () => frame.current!.getBoundingClientRect();
    // If the board gets another place in the same moment, its size does not fit to that yet.
    settle(settled.current?.place ?? measure());
    // Or the next picture would still have the cards where they were.
    const watch = new ResizeObserver(() => atOnce(() => settle(measure())));
    watch.observe(frame.current!);
    return () => watch.disconnect();
  }, [boxes, notes]);

  // What opens should be seen whole, if there is room for it.
  useLayoutEffect(() => {
    const box = opening.current === null ? undefined : boxes.get(opening.current);
    opening.current = null;
    if (box) setView((view) => revealing(view, box, sizeAbove()));
  }, [boxes]);

  // Cards make room for a new one, and close up when one goes. The board moves along, so that
  // most of them stay where they were in the window. A card that is new and open at once should
  // not have to be looked for: the one that feeds it stays, and the new one is where the wire
  // was let go.
  const known = useRef(boxes);
  /** New cards that nobody chose yet: where all were before, and how far the board moved along since
   * then. The board can hear of a card before it is chosen. */
  const fresh = useRef(new Map<string, { before: ReadonlyMap<string, Point>; along: Point }>());
  /** The one that somebody chose here. */
  const pressed = useRef<string | null>(null);
  const pick = (name: string) => {
    pressed.current = name;
    onChoose(name);
  };
  useLayoutEffect(() => {
    const before = known.current;
    known.current = boxes;
    // A new card can have the name of one that is gone.
    if (pressed.current !== null && !boxes.has(pressed.current)) pressed.current = null;
    const isSame = before.size === boxes.size && [...boxes.keys()].every((name) => before.has(name));
    for (const name of boxes.keys()) if (!before.has(name)) fresh.current.set(name, { before, along: NOWHERE });
    const box = chosen === null ? undefined : boxes.get(chosen);
    const own = box && fresh.current.get(chosen!);
    if (own) fresh.current.delete(chosen!);
    if (showsAll.current) return;
    if (!own) {
      // Whoever drags a card wants it to move.
      if (isSame) return;
      const { x, y } = shiftOfMost(before, boxes);
      for (const [name, { before, along }] of fresh.current) fresh.current.set(name, { before, along: { x: along.x + x, y: along.y + y } });
      if (x !== 0 || y !== 0) setView((view) => moved(view, { x: x * view.zoom, y: y * view.zoom }));
      return;
    }
    // Whoever pressed on it sees it.
    if (pressed.current === chosen) return;
    const from = wires.find(({ from, to }) => to === chosen && own.before.has(from))?.from;
    const [old, now] = from === undefined ? [own.along, NOWHERE] : [own.before.get(from)!, boxes.get(from)!];
    setView((view) => {
      const by = { x: (old.x - now.x - own.along.x) * view.zoom, y: (old.y - now.y - own.along.y) * view.zoom };
      return revealing(moved(view, by), box!, sizeAbove());
    });
  }, [boxes, chosen]);

  // React listens to the wheel without being allowed to stop the page from moving.
  useEffect(() => {
    const elements = [glass.current!, above.current!];
    const turn = (event: WheelEvent) => {
      // An open list of a card lies above the board, and scrolls itself.
      if ((event.target as Element).closest("[popover]")) return;
      event.preventDefault();
      // Firefox counts in lines only for those who ask for that first.
      const { deltaMode } = event;
      const { deltaX, deltaY, ctrlKey, metaKey, shiftKey } = event;
      const { wheelDeltaY } = event as WheelEvent & { wheelDeltaY?: number };
      const all = { deltaMode, deltaX, deltaY, wheelDeltaY, ctrlKey, metaKey, shiftKey };
      const at = inFrame(event);
      look((view) => turned(view, all, at));
    };
    for (const element of elements) element.addEventListener("wheel", turn, { passive: false });
    return () => {
      for (const element of elements) element.removeEventListener("wheel", turn);
      letGo.current?.();
    };
  }, []);

  const isHolding = held !== null || pulled !== null;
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
    if (turnedAt && Math.hypot(start.x - turnedAt.x, start.y - turnedAt.y) < UNSTEADY) return;
    seeNear(start);
    editing?.onCloseMenu();
    const point = event.button === 0 ? pointAt(start) : null;
    const fold = event.button === 0 && !point ? foldAt(start) : null;
    const name = point?.step ?? cardAt(start);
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
        if (!takesCard || !latest.current.onPlace) setMoving(true);
      }
      if (point) {
        setPulled({ from: point, start, pointer });
      } else if (takesCard && latest.current.onPlace) {
        setHeld({ name, grip, start, pointer });
      } else {
        const by = { x: pointer.x - before.x, y: pointer.y - before.y };
        look((view) => moved(view, by));
      }
      before = pointer;
    };
    const drop = (event: PointerEvent) => {
      if (isOther(event)) return;
      const { dragTo, onPlace, endOf, editing } = latest.current;
      if (point && isDrag) {
        const { card, isClosed, at } = endOf(inFrame(event));
        if (card === null) editing?.onPull(point, at);
        else if (!isClosed) editing?.onConnect(point, card, at);
      } else if (takesCard && isDrag && onPlace) {
        // Where the pointer is now. What was drawn last can be a moment older.
        const { x, y } = dragTo(box, name, grip, inFrame(event)).landing;
        onPlace(name, { x, y });
        say(whereTo(name, { x, y }));
      } else if (fold !== null && !isDrag) {
        turnFold(fold);
        setTurnedAt(start);
      } else if (takesCard && !isDrag) {
        setClicked(null);
        pick(name);
      } else if (!isDrag && event.button === 0) {
        const note = noteAt(start);
        const wire = editing && note === null ? wireNear(start) : null;
        setClicked(wire);
        if (note !== null) latest.current.telling?.onOpen(note);
        if (wire) say(`The wire from ${wire.from} to ${wire.to}. Delete removes it.`);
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
      setPulled(null);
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
    if (direction && name !== null && box && onPlace) {
      const at = step(box, direction, event.shiftKey ? FAR : 1, othersOf(name), isSnapping);
      onPlace(name, at);
      say(whereTo(name, at));
      look((view) => revealing(view, { ...box, ...at }, sizeAbove()));
    } else if (direction) {
      const x = { left: PER_KEY, right: -PER_KEY, up: 0, down: 0 }[direction];
      const y = { left: 0, right: 0, up: PER_KEY, down: -PER_KEY }[direction];
      look((view) => moved(view, { x, y }));
    } else if (event.key === "Enter" && name !== null && byName.get(name)?.chart) {
      pick(name);
    } else if (picked && (event.key === "Delete" || event.key === "Backspace")) {
      editing?.onCut(picked);
    } else if (picked && event.key === "Escape") {
      setClicked(null);
    } else if (event.key === "+" || event.key === "=") {
      zoomBy(ZOOM_PER_KEY);
    } else if (event.key === "-") {
      zoomBy(1 / ZOOM_PER_KEY);
    } else if (event.key === "0") {
      zoomBy(null);
    } else if (event.key === "f" || event.key === "F") {
      seeAll();
    } else if ((event.key === "s" || event.key === "S") && name !== null && onFold && !isFar && byName.get(name)!.knobs.length > 0) {
      turnFold(name);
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
    // A press on a chart was heard before, and what is on it can be pressed too.
    if (name !== null && !byName.get(name)?.chart) pick(name);
  };

  // While the view changes, the browser moves the picture it has. Afterwards it paints again,
  // because text that was only made larger is not sharp.
  const isFirst = useRef(true);
  useLayoutEffect(() => {
    // Nobody zooms, so the first picture is right already.
    if (showsAll.current) setFar(isSimple(view));
  }, [view]);
  const [isChanging, setChanging] = useState(false);
  useEffect(() => {
    if (isFirst.current) {
      isFirst.current = false;
      return;
    }
    setChanging(true);
    const later = setTimeout(() => {
      setChanging(false);
      setFar(isSimple(view));
    }, STILL);
    return () => clearTimeout(later);
  }, [view]);

  const placeOf = (name: string): Point =>
    drag && name === held?.name ? drag.box : (boxes.get(name) ?? NOWHERE);
  const startOf = ({ step, result }: Start): Point => {
    const card = byName.get(step);
    return card ? resultPoint(card, placeOf(step), result) : NOWHERE;
  };
  const middleOf = (wire: Wire): Point => {
    const ends = endsOf(wire, byName, placeOf);
    return ends ? middleOfWay(pointsOf(...ends, detours.get(wire) ?? null, lanes.get(wire))) : NOWHERE;
  };
  const menu = editing?.menu ?? null;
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
          lanes={lanes}
          chosen={chosen}
          picked={picked}
          held={held && held.name}
        />
        {steps.map((card) => {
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
              isClosed={closed.has(card.name) && card.name !== from?.step}
              isTarget={card.name === target}
              isOverFold={card.name === overFold && !isHolding}
            />
          );
        })}
      </>
    ),
    [cards, wires, byName, boxes, chosen, picked, closed, from?.step, target, heldAt?.x, heldAt?.y, held?.name, overFold, isHolding],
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
      data-simple={isFar || undefined}
      data-changing={isChanging || held !== null || undefined}
      onKeyDown={(event) => {
        // What is typed into a menu or a field is not for the board.
        const from = event.target as Element;
        if (from.matches(".chart-card") || !from.closest(".on-board, .above")) press(event);
      }}
      onFocus={reveal}
      onClick={choose}
    >
      <p id={help} className="unseen">
        Tab goes to the next card, Enter shows it{onPlace && `, and the arrow keys move it by one square, or
        by five with Shift. Escape cancels a drag`}. On the board itself, the arrow keys move the
        view. {editing && "Delete removes a wire that was clicked. The Setup tab of a step does it without a mouse. "}
        {onFold && "S opens or folds the settings on a card. "}
        Plus and minus zoom, 0 is the real size, and F shows all cards.
      </p>
      <div className="grid" data-far={square < SQUARE / 2 || undefined} style={grid} />
      {/* So that a card that is dragged can be above the charts and still below the buttons. */}
      <div className="layers" data-lifts={(held !== null && !byName.get(held.name)?.chart) || undefined}>
        <div
          className="world"
          style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})` }}
        >
          {drag && <Landing box={drag.landing} others={drag.others} />}
          {content}
          {[...notes].map(([name, { x, y, width, height }]) => (
            // The one of a card that is dragged would be in the way.
            held?.name !== name && (
              <div key={name} className="note" data-note={name} style={{ left: x, top: y, width, height }}>
                <b className="cut">{name}</b>
                <span>{stories!.get(name)}</span>
              </div>
            )
          ))}
          {menu?.at && menu.from && <Pulling start={startOf(menu.from)} end={menu.at} />}
          {pulled && aim && <Pulling start={startOf(pulled.from)} end={aim.at} />}
        </div>
        <div
          ref={glass}
          className="glass"
          aria-hidden="true"
          data-over={(pulled ? "point" : over) ?? undefined}
          data-holds={held !== null || isMoving || undefined}
          onPointerDown={takeHold}
          onPointerMove={(event) => {
            if (letGo.current) return;
            setOver(whatIsAt(inFrame(event)));
            setOverFold(foldAt(inFrame(event)));
            seeNear(inFrame(event));
          }}
          onPointerLeave={() => setOverFold(null)}
          // Or the browser takes the focus away again, or scrolls with the middle button.
          onMouseDown={(event) => event.preventDefault()}
        />
        <div
          ref={above}
          className="above"
          style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})` }}
          data-holds={isHolding || isMoving || undefined}
          onPointerDown={(event) => {
            editing?.onCloseMenu();
            if (isOnChart(event.target)) takeHold(event);
          }}
          onFocus={(event) => setTypedIn(knobsAt(event.target))}
          onBlur={(event) => setTypedIn(knobsAt(event.relatedTarget))}
        >
          {cards.map((card) => {
            if (!card.chart) return null;
            const { x, y } = placeOf(card.name);
            const shape = shapes.get(card.name);
            return (
              <ChartCard
                key={card.name}
                card={card}
                x={x}
                y={y}
                {...(shape && { shape })}
                isChosen={card.name === chosen}
                isHeld={card.name === held?.name}
                isClosed={closed.has(card.name)}
              >
                {faces?.get(card.name)}
              </ChartCard>
            );
          })}
          {/* What is held moves away from under them. */}
          {turning && !isHolding && !turnedAt && cards.map((card) =>
            (card.name === typedIn || (card.name === near && !isFar)) && card.isOpen && card.knobs.length > 0 && (
              <KnobsOnTop key={card.name} card={card} at={boxes.get(card.name)!} turn={turning.onTurn} onMore={turning.onMore} />
            ))}
        </div>
      </div>
      <div className="corner">
        {editing && <span className="left">{editing.buttons}</span>}
        {onPlace && (
          <>
            <Button
              isLow
              onClick={() => {
                onTidy();
                // Cards that go somewhere else now are shown too.
                seeAll();
              }}
            >
              {tidyWords}
            </Button>
            <Button isLow isOn={isSnapping} onClick={() => onSnap(!isSnapping)}>Snap: {isSnapping ? "on" : "off"}</Button>
          </>
        )}
        {telling && (telling.isOn || telling.stories.size > 0) && (
          <Button isLow isOn={telling.isOn} hint="Shows how the story of each step begins" onClick={() => telling.onTurn(!telling.isOn)}>
            Stories: {telling.isOn ? "on" : "off"}
          </Button>
        )}
        <Button isLow about="Smaller" onClick={() => zoomBy(1 / ZOOM_PER_KEY)}>−</Button>
        <Button isLow onClick={() => zoomBy(null)}>100%</Button>
        <Button isLow about="Larger" onClick={() => zoomBy(ZOOM_PER_KEY)}>+</Button>
        <Button isLow onClick={seeAll}>See all</Button>
      </div>
      <p className="unseen" role="status">
        {said}
      </p>
      {picked && editing && !isHolding && (
        <CutHere at={toWindow(view, middleOf(picked))} onCut={() => editing.onCut(picked)} />
      )}
      {menu && (
        <OnBoard at={menu.at && toWindow(view, menu.at)} isWide={menu.isWide} onClose={editing!.onCloseMenu}>
          {menu.content}
        </OnBoard>
      )}
    </div>
  );
}

/** The wire from a card to the pointer. */
function Pulling({ start, end }: { start: Point; end: Point }) {
  const bend = bendOf(start, end);
  const way = `M${start.x} ${start.y}C${start.x + bend} ${start.y} ${end.x - bend} ${end.y} ${end.x} ${end.y}`;
  return (
    <svg className="wires pulled" aria-hidden="true">
      <path d={way} />
    </svg>
  );
}

/** So far above a wire its button is, in pixels. */
const ABOVE = 12;

/** The button of a wire that was clicked. The middle of a long wire can be out of sight, and then
 * the button is at the edge that is closest. */
function CutHere({ at, onCut }: { at: Point; onCut: () => void }) {
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const { offsetWidth, offsetHeight, parentElement } = place.current!;
    const { clientWidth, clientHeight } = parentElement!;
    place.current!.style.left = inside(at.x - offsetWidth / 2, offsetWidth, clientWidth);
    // Not over the buttons of the board, or a click meant for them would remove the wire.
    place.current!.style.top = inside(at.y - ABOVE - offsetHeight, offsetHeight, clientHeight - BUTTONS);
  });
  return (
    <div ref={place} className="cut-wire"><Button isLow onClick={onCut}>Remove wire</Button></div>
  );
}

/** Air between a menu and the edge of the board. */
const EDGE = 8;

/** As near to where it is wanted as there is room. */
const inside = (wanted: number, own: number, space: number) =>
  `${Math.max(EDGE, Math.min(wanted, space - own - EDGE))}px`;

type OnBoardProps = { at: Point | null; isWide?: boolean | undefined; onClose: () => void; children: ReactNode };

/** A menu that stands at a point of the board and never outside of what can be seen. */
function OnBoard({ at, isWide, onClose, children }: OnBoardProps) {
  const place = useRef<HTMLDivElement>(null);
  const put = () => {
    const menu = place.current!;
    const { clientWidth, clientHeight } = menu.parentElement!;
    const { x, y } = at ?? { x: 12, y: clientHeight - BUTTONS - 12 - menu.offsetHeight };
    menu.style.left = inside(x, menu.offsetWidth, clientWidth);
    menu.style.top = inside(y, menu.offsetHeight, clientHeight);
  };
  const latest = useRef(put);
  latest.current = put;
  useLayoutEffect(put);
  // What is on it can come a moment later.
  useLayoutEffect(() => {
    const watch = new ResizeObserver(() => latest.current());
    watch.observe(place.current!);
    return () => watch.disconnect();
  }, []);
  return (
    <div
      ref={place}
      className="on-board"
      data-wide={isWide || undefined}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        onClose();
        place.current?.parentElement?.focus({ preventScroll: true });
      }}
    >
      {children}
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

/** Whether a press there is for the card of a chart, and not for something on it that is pressed or
 * read. */
const isOnChart = (target: EventTarget): boolean =>
  target instanceof Element && target.closest(".chart-card") !== null && !target.closest("button, a, input, [popover], .acts, .part-tip");

/** The card whose values these are. */
const knobsAt = (target: EventTarget | null): string | null =>
  (target instanceof Element ? target.closest("[data-knobs]") : null)?.getAttribute("data-knobs") ?? null;

/** The card that was hit, if any. */
function nameAt(target: EventTarget): string | null {
  const card = target instanceof Element ? target.closest("[data-card]") : null;
  return card?.getAttribute("data-card") ?? null;
}

const whereTo = (name: string, { x, y }: Point) =>
  `${name} moved to column ${snap({ x, y }).x / SQUARE}, row ${snap({ x, y }).y / SQUARE}`;
