// The wires between the cards. Each is drawn again only if one of its ends moves. Those of a
// card that is held have a layer of their own, so that the browser paints only them.

import { memo } from "../react.ts";
import { theme } from "../theme.ts";
import { drawn } from "./CardFace.tsx";
import { inputPoint, middleOf, resultPoint, wayOf, type Card, type Wire } from "./cards.ts";
import type { Point } from "./grid.ts";

type Props = {
  wires: readonly Wire[];
  cards: ReadonlyMap<string, Card>;
  placeOf: (name: string) => Point;
  chosen: string | null;
  held: string | null;
};

export function Wires({ wires, cards, placeOf, chosen, held }: Props) {
  const ends = ({ from, result, to, input }: Wire) => {
    const [start, end] = [cards.get(from), cards.get(to)];
    if (!start || !end) return null;
    return [resultPoint(start, placeOf(from), result), inputPoint(end, placeOf(to), input)] as const;
  };
  const way = (wire: Wire) => {
    const found = ends(wire);
    if (!found) return [];
    const isOn = wire.from === chosen || wire.to === chosen;
    return [<Way key={keyOf(wire)} way={wayOf(...found, theme.arrow)} isOn={isOn} />];
  };
  const word = (wire: Wire) => {
    const found = wire.label !== null && ends(wire);
    if (!found) return [];
    const { x, y } = middleOf(...found);
    return [<Word key={`word ${keyOf(wire)}`} x={x} y={y - ABOVE} text={wire.label!} />];
  };
  // The words come last, so that no wire is drawn over them.
  const draw = (wires: Wire[]) => [...wires.flatMap(way), ...wires.flatMap(word)];
  const moves = ({ from, to }: Wire) => held !== null && (from === held || to === held);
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

const Way = memo(function Way({ way, isOn }: { way: string; isOn: boolean }) {
  drawn.wires += 1;
  return <path d={way} data-on={isOn || undefined} />;
});

const Word = memo(function Word({ x, y, text }: { x: number; y: number; text: string }) {
  return (
    <text x={x} y={y}>
      {text}
    </text>
  );
});
