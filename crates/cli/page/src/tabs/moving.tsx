// A project goes to the other side of the page: its tab is dragged there, or a small menu does
// it.

import { UNSTEADY, useHold } from "../hold.ts";
import { Item } from "../parts/Menu.tsx";
import { Popup } from "../parts/Popup.tsx";
import { useRef, useState, useLayoutEffect, type Clicked, type Pointed, type ReactNode } from "../react.ts";
import { titleOf } from "../state.ts";
import type { Tab } from "./row.ts";
import { waysOf, type Sides, type To } from "./sides.ts";

export type Moving = {
  /** For the tabs of the projects. */
  take: (event: Pointed, tab: Tab) => void;
  openMenu: (event: Clicked, tab: Tab) => void;
  /** What stands above the page meanwhile. */
  shown: ReactNode;
};

type Held = { words: string; x: number; y: number; to: To | null };
type Menu = { tab: Tab; x: number; y: number; opener: HTMLElement };

export function useMoving(
  place: { current: HTMLDivElement | null },
  sides: Sides,
  onMove: (at: number, to: To) => void,
): Moving {
  const [held, setHeld] = useState<Held | null>(null);
  const [menu, setMenu] = useState<Menu | null>(null);
  const ways = menu ? waysOf(sides, menu.tab.at) : [];
  // The project closed, or it is the only one now.
  if (menu && ways.length === 0) setMenu(null);
  const hold = useHold();
  /** Its tab gets the focus when it is there. */
  const next = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (next.current === null) return;
    document.getElementById(`tab-${next.current}`)?.focus();
    next.current = null;
  });
  const pointIn = ({ clientX, clientY }: { clientX: number; clientY: number }) => {
    const { left, top } = place.current!.getBoundingClientRect();
    return { x: clientX - left, y: clientY - top };
  };
  const move = (at: number, to: To) => {
    next.current = at;
    setMenu(null);
    onMove(at, to);
  };
  const take = (event: Pointed, tab: Tab) => {
    const { clientX, clientY } = event;
    const ways = waysOf(sides, tab.at);
    if (ways.length === 0) return;
    let held: Held | null = null;
    hold(event, {
      move: (event) => {
        if (held === null && Math.hypot(event.clientX - clientX, event.clientY - clientY) < UNSTEADY) return;
        const { x, y } = pointIn(event);
        const side = x < place.current!.clientWidth / 2 ? "left" : "right";
        // In its own row it is where it was.
        const row = place.current!.querySelector<HTMLElement>(".tabrow")!.offsetHeight;
        const isRow = ways.length > 1 && y < row;
        held = { words: titleOf(tab), x, y, to: ways.includes(side) && !isRow ? side : null };
        setMenu(null);
        setHeld(held);
      },
      drop: () => held?.to && move(tab.at, held.to),
      end: () => setHeld(null),
    });
  };
  const openMenu = (event: Clicked, tab: Tab) => {
    if (waysOf(sides, tab.at).length === 0) return;
    event.preventDefault();
    const opener = event.currentTarget as HTMLElement;
    // From the keyboard there is no point.
    const { left, bottom } = opener.getBoundingClientRect();
    const at = event.clientX || event.clientY ? event : { clientX: left, clientY: bottom };
    setMenu({ tab, opener, ...pointIn(at) });
  };
  const shown = (
    <>
      {held?.to && <div className="target half" data-to={held.to}>On the {held.to}</div>}
      {held && <div className="in-hand" style={{ left: held.x + 12, top: held.y + 10 }}>{held.words}</div>}
      {menu && (
        <Popup title={titleOf(menu.tab)} x={menu.x} y={menu.y} opener={menu.opener} onClose={() => setMenu(null)}>
          {ways.map((to) => (
            <Item key={to} onClick={() => move(menu.tab.at, to)}>Show on the {to}</Item>
          ))}
        </Popup>
      )}
    </>
  );
  return { take, openMenu, shown };
}
