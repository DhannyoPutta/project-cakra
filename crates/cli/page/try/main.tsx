// A page only for trying and testing the canvas, with made-up cards. `?cards=200` says how
// many. It is not part of Cakrawala.

import "../src/page.css";
import "./try.css";
import { Canvas } from "../src/canvas/Canvas.tsx";
import { drawn } from "../src/canvas/CardFace.tsx";
import { show, useState } from "../src/react.ts";
import { dress } from "../src/theme.ts";
import { madeUp } from "./made-up.ts";

const cards = Number(new URLSearchParams(location.search).get("cards") ?? 6);
const flow = madeUp(cards);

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
      tidyWords="Tidy up"
      onTidy={() => setPlaces(flow.places)}
    />
  );
}

dress(document.documentElement);
show(<Try />, document.getElementById("board")!);
Object.assign(window, { drawn });
