// A page only for trying and testing the canvas, with made-up cards. `?cards=200` says how
// many, and `&knobs` gives them values to change. It is not part of Cakrawala.

import "../src/page.css";
import "./try.css";
import { Canvas } from "../src/canvas/Canvas.tsx";
import { roomFor } from "../src/canvas/room.ts";
import { drawn } from "../src/canvas/CardFace.tsx";
import { show, useState } from "../src/react.ts";
import { dress } from "../src/theme.ts";
import { madeUp } from "./made-up.ts";

const asked = new URLSearchParams(location.search);
const flow = opened(madeUp(Number(asked.get("cards") ?? 6), asked.has("knobs")));
const nothing = () => {};

/** With `&open`, each card shows its values. */
function opened(flow: ReturnType<typeof madeUp>): ReturnType<typeof madeUp> {
  if (!asked.has("open")) return flow;
  const cards = flow.cards.map((card) => ({ ...card, isOpen: card.knobs.length > 0 }));
  return { ...flow, cards, places: new Map(roomFor(cards, flow.places)) };
}

function Try() {
  const [places, setPlaces] = useState(flow.places);
  const [chosen, choose] = useState<string | null>(null);
  const [isSnapping, setSnapping] = useState(true);
  return (
    <Canvas
      cards={flow.cards}
      wires={flow.wires}
      places={places}
      onPlace={(name, at) => setPlaces((places) => new Map(places).set(name, at))}
      chosen={chosen}
      onChoose={choose}
      isSnapping={isSnapping}
      onSnap={setSnapping}
      turning={asked.has("knobs") ? { onTurn: nothing, onMore: nothing } : undefined}
      tidyWords="Tidy up"
      onTidy={() => setPlaces(flow.places)}
    />
  );
}

dress(document.documentElement);
show(<Try />, document.getElementById("board")!);
Object.assign(window, { drawn });
