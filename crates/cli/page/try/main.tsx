// A page only for trying and testing the canvas, with made-up cards. `?cards=200` says how
// many, `&knobs` gives them values to change, and with `&charts` every third is a chart. It is not
// part of Cakrawala.

import "../src/page.css";
import "./try.css";
import { Canvas } from "../src/canvas/Canvas.tsx";
import { roomFor } from "../src/canvas/room.ts";
import { drawn } from "../src/canvas/CardFace.tsx";
import type { Figure as Shown } from "../src/parts/chart/figure.ts";
import { Figure } from "../src/parts/chart/Figure.tsx";
import "../src/views/views.css";
import { show, useState } from "../src/react.ts";
import { begin, readLooks } from "../src/wear.ts";
import { madeUp } from "./made-up.ts";

const asked = new URLSearchParams(location.search);
const flow = opened(madeUp(Number(asked.get("cards") ?? 6), asked.has("knobs"), asked.has("charts")));
const nothing = () => {};
const faces = new Map(flow.cards.filter(({ chart }) => chart).map(({ name }, i) => [name, <Face key={name} name={name} at={i} />]));

/** Three kinds that draw much and little. */
function Face({ name, at }: { name: string; at: number }) {
  const points = Array.from({ length: 120 }, (_, i): [number, number] => [i, 50 + 40 * Math.sin((i + 7 * at) / 9) + ((i * 37 + at) % 11)]);
  const axis = { is: "number" as const, name: "x", from: null, to: null, is_whole: false };
  const mark = at % 3 === 0 ? { is: "line" as const, series: 0, points } : at % 3 === 1 ? { is: "bars" as const, series: 0, points: points.slice(0, 40) } : { is: "dots" as const, series: 0, points };
  const chart: Shown = { is: "chart", about: "made up", across: axis, up: axis, series: [{ name: "a", colour: "blue" }], marks: [mark], now: [], left_out: [] };
  return (
    <div className="views"><section className="view-card"><div className="title-line"><h3>{name}</h3></div><Figure figure={chart} title={name} hasNote={false} isSmall /></section></div>
  );
}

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
      faces={faces}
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

begin(readLooks(Object.fromEntries(new URLSearchParams(location.search))));
show(<Try />, document.getElementById("board")!);
Object.assign(window, { drawn });
