// The wires between the cards. Each is drawn again only if one of its ends moves. Those of a
// card that is held have a layer of their own, so that the browser paints only them.

import { memo } from "../react.ts";
import { drawn } from "./CardFace.tsx";
import { inputPoint, resultPoint, wayOf, type Card, type Wire } from "./cards.ts";
import type { Point } from "./grid.ts";

type Props = {
  wires: readonly Wire[];
  cards: ReadonlyMap<string, Card>;
  placeOf: (name: string) => Point;
  chosen: string | null;
  held: string | null;
};

export function Wires({ wires, cards, placeOf, chosen, held }: Props) {
  const draw = ({ from, result, to, input }: Wire) => {
    const [start, end] = [cards.get(from), cards.get(to)];
    if (!start || !end) return [];
    const way = wayOf(
      resultPoint(start, placeOf(from), result),
      inputPoint(end, placeOf(to), input),
    );
    const key = JSON.stringify([from, result, to, input]);
    return [<Way key={key} way={way} isOn={from === chosen || to === chosen} />];
  };
  const moves = ({ from, to }: Wire) => held !== null && (from === held || to === held);
  return (
    <>
      <svg className="wires" aria-hidden="true">
        {wires.filter((wire) => !moves(wire)).flatMap(draw)}
      </svg>
      <svg className="wires held" aria-hidden="true">
        {wires.filter(moves).flatMap(draw)}
      </svg>
    </>
  );
}

const Way = memo(function Way({ way, isOn }: { way: string; isOn: boolean }) {
  drawn.wires += 1;
  return <path d={way} data-on={isOn || undefined} />;
});
