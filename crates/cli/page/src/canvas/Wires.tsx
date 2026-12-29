// The wires between the cards. Each is drawn again only if one of its ends moves. Those of a
// card that is held have a layer of their own, so that the browser paints only them.

import { memo } from "../react.ts";
import { theme } from "../theme.ts";
import { drawn } from "./CardFace.tsx";
import { endsOf, isCalm, middleOf, wayOf, type Card, type Wire } from "./cards.ts";
import { pointsOf, type Detour } from "./detour.ts";
import type { Point } from "./grid.ts";
import type { Lane } from "./lanes.ts";

type Props = {
  wires: readonly Wire[];
  cards: ReadonlyMap<string, Card>;
  placeOf: (name: string) => Point;
  /** The wires that go around other cards. One that is being moved goes straight. */
  detours: ReadonlyMap<Wire, Detour>;
  /** Those of the wires that have others beside them. */
  lanes: ReadonlyMap<Wire, Lane>;
  chosen: string | null;
  /** The one that was clicked. */
  picked: Wire | null;
  held: string | null;
};

export function Wires({ wires, cards, placeOf, detours, lanes, chosen, picked, held }: Props) {
  const moves = ({ from, to }: Wire) => held !== null && (from === held || to === held);
  const points = (wire: Wire) => {
    const ends = endsOf(wire, cards, placeOf);
    return ends && pointsOf(...ends, moves(wire) ? null : (detours.get(wire) ?? null), lanes.get(wire));
  };
  const way = (wire: Wire) => {
    const found = points(wire);
    if (!found) return [];
    const isOn = wire.from === chosen || wire.to === chosen;
    return [<Way key={keyOf(wire)} way={wayOf(found, theme.arrow)} isOn={isOn} isPicked={wire === picked} isCalm={isCalm(wire, chosen, picked)} />];
  };
  const word = (wire: Wire) => {
    const found = wire.label !== null && points(wire);
    if (!found) return [];
    const { x, y } = middleOf(found);
    return [<Word key={`word ${keyOf(wire)}`} x={x} y={y - ABOVE} text={wire.label!} isCalm={isCalm(wire, chosen, picked)} />];
  };
  // The words come last, so that no wire is drawn over them.
  const draw = (wires: Wire[]) => [...wires.flatMap(way), ...wires.flatMap(word)];
  return (
    <>
      <svg className="wires" aria-hidden="true">
        {draw(wires.filter((wire) => !moves(wire)))}
      </svg>
      <svg className="wires held" aria-hidden="true">
        {draw(wires.filter(moves))}
      </svg>
    </>
  );
}

/** How far the word is above the arrow. */
const ABOVE = 11;

const keyOf = (wire: Wire) =>
  JSON.stringify([wire.from, wire.result, wire.to, wire.input, wire.label]);

const Way = memo(function Way({ way, isOn, isPicked, isCalm }: { way: string; isOn: boolean; isPicked: boolean; isCalm: boolean }) {
  drawn.wires += 1;
  return <path d={way} data-on={isOn || undefined} data-picked={isPicked || undefined} data-calm={isCalm || undefined} />;
});

const Word = memo(function Word({ x, y, text, isCalm }: { x: number; y: number; text: string; isCalm: boolean }) {
  return (
    <text x={x} y={y} data-calm={isCalm || undefined}>
      {text}
    </text>
  );
});
