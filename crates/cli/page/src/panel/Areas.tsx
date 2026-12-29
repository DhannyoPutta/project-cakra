// The cards and the tabs of a step share the room. Each tab can be dragged next to an area or
// into its row, the lines between the areas can be dragged too, and all areas can be hidden.
// Everything also works with the keyboard, the moving through a small menu.

import "./areas.css";
import {
  atOnce, useEffect, useLayoutEffect, useRef, useState, type Clicked, type Pointed, type Pressed, type ReactNode,
} from "../react.ts";
import { UNSTEADY, useHold } from "../hold.ts";
import { keepArrangement } from "../server.ts";
import { Sign } from "../parts/Button.tsx";
import { theme } from "../theme.ts";
import {
  evened, GAP, goalAt, laid, leastOf, moved, named, resized, ROW, tabsOf, TABS, usual, whole,
  type Arrangement, type Box, type Edge, type Goal, type Laid, type Named, type Size, type Tab,
} from "./areas.ts";
import { MoveMenu } from "./MoveMenu.tsx";

/** What an area needs for its row. */
export type Bar = {
  tabs: Tab[];
  /** Whether there is no other one. */
  isAlone: boolean;
  isHidden: boolean;
  /** For the row itself, which is taken to move all of its tabs. */
  onPointerDown: (event: Pointed) => void;
  onClick: (event: Clicked) => void;
  /** For each tab. */
  onTakeTab: (event: Pointed, tab: Tab) => void;
  onMenu: (event: Clicked, tab: Tab) => void;
  /** At the end of the row. `open` is the tab that shows, which the menu is about. */
  buttons: (open: Tab) => ReactNode;
};

export type Arranging = ReturnType<typeof useArrangement>;

type Props = {
  /** The same in all projects. */
  arranging: Arranging;
  cards: ReactNode;
  /** It has to be seen, also if the areas are hidden. */
  question: ReactNode | null;
  /** Which one of these tabs shows. */
  openOf: (tabs: Tab[]) => Tab;
  area: (bar: Bar) => ReactNode;
  /** After a tab went somewhere else. */
  onMoved: (tab: Tab) => void;
};

const PER_KEY = 20;

/** Less is only a part of what the board needs. */
const LOWEST = 420;

type Held = { words: string; x: number; y: number; goal: ReturnType<typeof goalAt> };
type Menu = { tab: Tab; tabs: Tab[]; x: number; y: number; opener: HTMLElement };

const isText = (what: EventTarget | null) =>
  what instanceof HTMLElement && (what.isContentEditable || what.matches("input, textarea, select"));
const isButton = (event: { target: EventTarget }) => (event.target as Element).closest("button") !== null;
const styleOf = ({ x, y, width, height }: Box) => ({ left: x, top: y, width, height });

export function Areas({ arranging, cards, question, openOf, area, onMoved }: Props) {
  const room = useRef<HTMLDivElement>(null);
  const size = useSize(room);
  const { arrangement, change } = arranging;
  const { areas } = arrangement;
  const isAsking = question !== null;
  const isHidden = arrangement.is_hidden && !isAsking;
  const [held, setHeld] = useState<Held | null>(null);
  const [menu, setMenu] = useState<Menu | null>(null);
  const hold = useHold();
  /** What gets the focus when the page shows the change. What had it can be gone then. */
  const next = useRef<string | null>(null);
  useLayoutEffect(() => {
    if (next.current === null) return;
    room.current!.querySelector<HTMLElement>(next.current)?.focus();
    next.current = null;
  });
  // Here, because another project that shows can hide them too, and after this it is too late.
  const wasHidden = useRef(isHidden);
  if (wasHidden.current !== isHidden) {
    wasHidden.current = isHidden;
    const { activeElement } = document;
    if (room.current?.contains(activeElement) && activeElement!.closest(".area")) next.current = ".hide";
  }

  const box = { x: 0, y: 0, ...size };
  const now: Laid = isHidden
    ? { leaves: hiddenIn(box), edges: [] }
    : laid(areas, box);
  const pointIn = ({ clientX, clientY }: { clientX: number; clientY: number }) => {
    const { left, top } = room.current!.getBoundingClientRect();
    return { x: clientX - left, y: clientY - top };
  };

  const toggle = () => {
    setMenu(null);
    change((now) => ({ ...now, is_hidden: !now.is_hidden }));
  };
  const latest = useRef({ toggle, isAsking });
  latest.current = { toggle, isAsking };
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const isPlain = !(event.ctrlKey || event.metaKey || event.altKey || event.repeat);
      if (event.key.toLowerCase() !== "p" || !isPlain || isText(event.target)) return;
      // Another project that shows too did it already, for both.
      if (event.defaultPrevented) return;
      // The other projects are there too, but not shown.
      if (room.current!.offsetParent === null) return;
      // What it asks has to be seen. Another project can still hide its own.
      if (latest.current.isAsking) return;
      event.preventDefault();
      latest.current.toggle();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, []);

  const move = (tabs: Tab[], shown: Tab, goal: Goal) => {
    next.current = `[role="tab"][data-tab="${shown}"]`;
    setMenu(null);
    change((now) => ({ ...now, areas: moved(now.areas, tabs, goal) }));
    onMoved(shown);
  };
  const take = (event: Pointed, tabs: Tab[], shown: Tab, words: string) => {
    const { clientX, clientY } = event;
    let held: Held | null = null;
    hold(event, {
      move: (event) => {
        if (held === null && Math.hypot(event.clientX - clientX, event.clientY - clientY) < UNSTEADY) return;
        const at = pointIn(event);
        held = { words, ...at, goal: goalAt(now, tabs, at) };
        setMenu(null);
        setHeld(held);
      },
      drop: () => held?.goal && move(tabs, shown, held.goal.goal),
      end: () => setHeld(null),
    });
  };

  const barOf = (tabs: Tab[], isLast: boolean): Bar => {
    const isAlone = tabs.length === TABS.length;
    const openMenu = (tab: Tab, opener: HTMLElement, at: { clientX: number; clientY: number }) =>
      setMenu({ tab, tabs, opener, ...pointIn(at) });
    // In a room with only the cards and all tabs, there is one other place that is of use.
    const other = areas.is === "split" && areas.way === "row" ? "bottom" : "right";
    return {
      tabs,
      isAlone,
      isHidden,
      onPointerDown: (event) => {
        if (isHidden || isButton(event)) return;
        const shown = event.currentTarget.querySelector<HTMLElement>(`[aria-selected="true"]`);
        take(event, tabs, (shown?.dataset.tab ?? tabs[0]) as Tab, tabs.join(", "));
      },
      onClick: (event) => {
        if (isHidden && !isButton(event)) toggle();
      },
      onTakeTab: (event, tab) => take(event, [tab], tab, tab),
      onMenu: (event, tab) => {
        event.preventDefault();
        const opener = event.currentTarget as HTMLElement;
        // From the keyboard there is no point.
        const { left, bottom } = opener.getBoundingClientRect();
        openMenu(tab, opener, event.clientX || event.clientY ? event : { clientX: left, clientY: bottom });
      },
      buttons: (open) => (
        <span className="signs">
          {!isHidden && (
            <Sign
              isLow
              words={`Move ${open}`}
              sign={theme.signs.more}
              isOpen={menu?.tab === open}
              onClick={(event) => {
                if (menu?.tab === open) return setMenu(null);
                const opener = event.currentTarget;
                const { right, bottom } = opener.getBoundingClientRect();
                openMenu(open, opener, { clientX: right, clientY: bottom });
              }}
            />
          )}
          {!isHidden && isAlone && (
            <Sign
              isLow
              words={`Move to the ${other}`}
              sign={other === "right" ? theme.signs.toRight : theme.signs.toBottom}
              onClick={() => move(tabs, open, { beside: "cards", side: other })}
            />
          )}
          {(isHidden || isLast) && (
            <Sign
              className="hide"
              isLow
              words={isHidden ? "Show (P)" : "Hide (P)"}
              sign={isHidden ? theme.signs.show : theme.signs.hide}
              onClick={toggle}
            />
          )}
        </span>
      ),
    };
  };

  const last = now.leaves.findLast(({ tabs }) => tabs !== null);
  const names = useRef<Named[]>([]);
  if (!isHidden) {
    names.current = named(names.current, now.leaves.flatMap(({ tabs }) => (tabs ? [{ tabs, open: openOf(tabs) }] : [])));
  }
  const nameOf = (tabs: Tab[]) => names.current.find((one) => one.tabs === tabs)!.id;
  // Whoever is asked something should not have to look for it.
  const surface = ({ box }: { box: Box }) => box.width * box.height;
  const asked = isAsking
    ? now.leaves.filter(({ tabs }) => tabs !== null).sort((a, b) => surface(b) - surface(a))[0]
    : undefined;
  return (
    <div
      ref={room}
      className="room"
      data-hidden={isHidden || undefined}
      data-held={held !== null || undefined}
      style={{ minHeight: isHidden ? LOWEST : Math.max(LOWEST, leastOf(areas).height) }}
    >
      {/* All of them next to each other, so that none begins anew when another one moves. */}
      {now.leaves.map((leaf) =>
        leaf.tabs === null ? (
          <div key="cards" className="of-cards" style={styleOf(leaf.box)}>{cards}</div>
        ) : leaf === asked ? (
          <div key="question" className="area" style={styleOf(leaf.box)}>{question}</div>
        ) : (
          <div key={isHidden ? "hidden" : nameOf(leaf.tabs)} className="area" style={styleOf(leaf.box)}>
            {area(barOf(leaf.tabs, leaf === last))}
          </div>
        ),
      )}
      {now.edges.map((edge) => (
        <Line
          key={[...edge.path, "after", edge.after].join(" ")}
          edge={edge}
          onSize={(size) => change((now) => ({ ...now, areas: resized(now.areas, edge, size, box) }))}
          onEven={() => change((now) => ({ ...now, areas: evened(now.areas, edge, box) }))}
          pointIn={pointIn}
        />
      ))}
      {held?.goal && (
        <div className="target" style={styleOf(held.goal.box)}>
          {wordsOf(held.goal.goal)}
        </div>
      )}
      {held && (
        <div className="in-hand" style={{ left: held.x + 12, top: held.y + 10 }}>{held.words}</div>
      )}
      {menu && !isHidden && (
        <MoveMenu
          {...menu}
          others={now.leaves.flatMap(({ tabs }) => (tabs && !tabs.includes(menu.tab) ? [tabs] : []))}
          isUsual={JSON.stringify(shapeOf(areas)) === JSON.stringify(shapeOf(usual()))}
          onMove={(goal) => move([menu.tab], menu.tab, goal)}
          onReset={() => {
            next.current = `[role="tab"][data-tab="${menu.tab}"]`;
            setMenu(null);
            change((now) => ({ ...now, areas: usual() }));
          }}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
}

/** Only which tabs stand where. */
const shapeOf = (part: Arrangement["areas"]): unknown =>
  part.is === "split" ? [part.way, part.parts.map(shapeOf)] : tabsOf(part);

/** Only the row of the step is left. */
const hiddenIn = (box: Box): Laid["leaves"] => [
  { box: { ...box, height: box.height - ROW - GAP }, tabs: null },
  { box: { ...box, y: box.height - ROW, height: ROW }, tabs: [...TABS] },
];

const SIDES = { left: "On the left", right: "On the right", top: "Above", bottom: "Below" };
const wordsOf = (goal: Goal) => ("into" in goal ? `Together with ${goal.into}` : SIDES[goal.side]);

type LineProps = {
  edge: Edge;
  onSize: (size: number) => void;
  onEven: () => void;
  pointIn: (at: { clientX: number; clientY: number }) => { x: number; y: number };
};

/** The line between two parts, which can be moved. */
function Line({ edge, onSize, onEven, pointIn }: LineProps) {
  const { way, size, least, most, box } = edge;
  const hold = useHold();
  const axis = way === "row" ? "x" : "y";
  const take = (event: Pointed) => {
    // As far from the pointer as it was when it was taken.
    const off = pointIn(event)[axis] - box[axis];
    const start = box[axis] - size;
    hold(event, { move: (event) => onSize(pointIn(event)[axis] - off - start) });
  };
  const press = (event: Pressed) => {
    const by = way === "row"
      ? { ArrowLeft: -PER_KEY, ArrowRight: PER_KEY }[event.key]
      : { ArrowUp: -PER_KEY, ArrowDown: PER_KEY }[event.key];
    if (by === undefined) return;
    event.preventDefault();
    onSize(size + by);
  };
  return (
    <div
      className="edge"
      role="separator"
      aria-label="Size of the areas"
      aria-orientation={way === "row" ? "vertical" : "horizontal"}
      aria-valuemin={least}
      aria-valuemax={most}
      aria-valuenow={size}
      tabIndex={0}
      style={styleOf(box)}
      onPointerDown={take}
      onDoubleClick={onEven}
      onKeyDown={press}
    >
      <i />
    </div>
  );
}

/** The room as large as it is now. */
function useSize(room: { current: HTMLDivElement | null }): Size {
  // A guess for the first moment, and for a project that nobody looks at.
  const [size, setSize] = useState<Size>(() => ({ width: innerWidth - 32, height: Math.max(innerHeight - 200, LOWEST) }));
  useLayoutEffect(() => {
    const look = () => {
      const { clientWidth: width, clientHeight: height } = room.current!;
      if (width === 0 || height === 0) return;
      setSize((size) => (size.width === width && size.height === height ? size : { width, height }));
    };
    look();
    // Or everything would be too wide or too small for a moment.
    const observer = new ResizeObserver(() => atOnce(look));
    observer.observe(room.current!);
    return () => observer.disconnect();
  }, [room]);
  return size;
}

/** How long nothing more has to happen before it is kept, in milliseconds. */
const QUIET = 300;

/** It follows the pointer at once, and the server only keeps it for the next time. */
export function useArrangement(first: Arrangement) {
  const [arrangement, change] = useState<Arrangement>(() => ({ ...first, areas: whole(first.areas) }));
  const kept = useRef(arrangement);
  useEffect(() => {
    if (arrangement === kept.current) return;
    const timer = setTimeout(() => {
      kept.current = arrangement;
      // If that fails, the areas are somewhere else the next time, and nothing is lost.
      keepArrangement(arrangement).catch(() => {});
    }, QUIET);
    return () => clearTimeout(timer);
  }, [arrangement]);
  return { arrangement, change };
}
