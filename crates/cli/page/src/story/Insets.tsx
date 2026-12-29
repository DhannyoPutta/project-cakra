// What stands inside of a story and is no text: values, equations, charts and pictures.

import { useServer } from "../at.ts";
import { useFile, useLoad } from "../load.ts";
import { sentence } from "../panel/Panel.tsx";
import { showIn, useLayoutEffect, useRef, useState } from "../react.ts";
import type { State, Step } from "../state.ts";
import { useActs } from "../views/Acts.tsx";
import { ViewCard, Wrong } from "../views/ViewCard.tsx";
import { isThere, savesAs, showsOf, sourceOf, valueOf, type Card } from "../views/views.ts";
import type { Inset } from "./draw.ts";
import { drawEquation } from "./equations.ts";

type OfCard = Extract<Inset, { is: "card" }>;

/** What one can do with a chart in the text. */
export type Acting = {
  onChange: (inset: OfCard, card: Card) => void;
  onDelete: (inset: OfCard) => void;
};

type Props = {
  places: ReadonlyMap<string, HTMLElement>;
  insets: ReadonlyMap<string, Inset>;
  state: State;
  /** Nothing if the story can only be read. */
  acting: Acting | null;
};

export function Insets({ places, insets, state, acting }: Props) {
  const texts = [...insets.values()].flatMap((inset) => (inset.is === "card" ? [inset.text] : []));
  const cards = useCards(texts, state);
  return [...places].map(([key, place]) => {
    const inset = insets.get(key);
    if (!inset) return null;
    const content = () => {
      switch (inset.is) {
        case "value":
          return <Value name={inset.name} steps={state.steps ?? []} />;
        case "equation":
          return <Equation text={inset.text} isBlock={inset.isBlock} />;
        case "picture":
          return <Picture words={inset.words} address={inset.address} />;
        case "card":
          return <OneCard inset={inset} card={cards.get(inset.text) ?? null} state={state} acting={acting} />;
      }
    };
    return showIn(place, content(), key);
  });
}

/** How long nobody has to write before a card is read, in milliseconds. */
const QUIET = 300;

/** What is on the cards, by their texts. */
function useCards(texts: string[], state: State): ReadonlyMap<string, Card> {
  const { readCards } = useServer();
  // A step that gives something else can make a card right or wrong.
  const results = (state.steps ?? []).map(({ name, results }) => [name, results.map(({ name, type }) => [name, type])]);
  const isFirst = useRef(true);
  const { value } = useLoad(JSON.stringify([texts, results]), async (signal) => {
    if (texts.length === 0) return null;
    if (!isFirst.current) await new Promise((done) => setTimeout(done, QUIET));
    if (signal.aborted) return null;
    isFirst.current = false;
    const cards = await readCards(texts, signal);
    return new Map(cards.map((card, i) => [texts[i]!, card]));
  });
  return value ?? NO_CARDS;
}

const NO_CARDS: ReadonlyMap<string, Card> = new Map();

type OneProps = { inset: OfCard; card: Card | null; state: State; acting: Acting | null };

/** While somebody writes, the last card that could be read stays. */
function OneCard({ inset, card, state, acting }: OneProps) {
  const last = useRef(card);
  if (card) last.current = card;
  const shown = last.current;
  const { more, below } = useActs({
    name: shown?.title ? `the card ${shown.title}` : "this card",
    about: inset.text,
    onChange: shown && !shown.mistake ? () => acting?.onChange(inset, shown) : undefined,
    onDelete: () => acting?.onDelete(inset),
    saves: shown && !shown.mistake ? savesAs(shown) : undefined,
  });
  if (!shown) return <div className="views"><section className="view-card" /></div>;
  const { mistake, title } = shown;
  const acts = acting && more;
  return (
    <div className="views">
      <section className={mistake ? "view-card wrong-card" : "view-card"} aria-label={title ?? "Card"} data-text={mistake ? true : undefined}>
        {mistake ? (
          <>
            <div className="title-line"><h3>{title}</h3>{acts}</div>
            <Wrong {...mistake} />
            {acting && <p className="soft">Click here to see its text, and correct it there.</p>}
          </>
        ) : <ViewCard shows={showsOf(shown)} state={state} acts={acts} />}
        {below}
      </section>
    </div>
  );
}

/** The newest value of a result, or why there is none. */
function Value({ name, steps }: { name: string; steps: Step[] }) {
  const none = (words: string, isWrong = false) => (
    <span className={isWrong ? "value tone-extreme" : "value soft"}><span className="code">{name}</span> {words}</span>
  );
  const source = sourceOf(name, steps);
  if (!source) return none("has no step", true);
  const { step, result } = source;
  if (step.kind !== "data" && result !== null && !step.results.some((own) => own.name === result)) return none("is no result", true);
  if (!isThere(source)) return none("has no result yet");
  const found = valueOf(source);
  if (found === "soon") return none("…");
  if ("why" in found) return none(found.why, true);
  return (
    <span className="value" title={`From ${name}`}>
      <b>{found.value ?? "empty"}</b>
      {step.old && <span className="tone-note small"> {step.old === "maybe" ? "may be out of date" : "out of date"}</span>}
    </span>
  );
}

/** If it cannot be drawn, its text and why. */
function Equation({ text, isBlock }: { text: string; isBlock: boolean }) {
  const place = useRef<HTMLSpanElement>(null);
  const [wrong, setWrong] = useState<string | null>(null);
  useLayoutEffect(() => setWrong(drawEquation(place.current!, text, isBlock)), [text, isBlock]);
  return (
    <span className="equation" data-text>
      <span ref={place} />
      {wrong && <><span className="code">{text}</span> <span className="tone-extreme">It cannot be drawn: {wrong}.</span></>}
    </span>
  );
}

const FOLDER = "pictures/";

/** Only those of the project. One from the internet would tell a stranger who opened it. */
function Picture({ words, address }: { words: string; address: string }) {
  if (!address.startsWith(FOLDER)) {
    return (
      <span className="value soft">
        {words || "A picture"} is not shown, because it is not in <span className="code">stories/pictures</span>. Paste it here instead.
      </span>
    );
  }
  return <Own name={address.slice(FOLDER.length)} words={words} />;
}

function Own({ name, words }: { name: string; words: string }) {
  const { fetchPicture } = useServer();
  const { address, problem } = useFile(`picture ${name}`, (signal) => fetchPicture(name, signal));
  if (problem) return <span className="value tone-extreme">{sentence(problem)}</span>;
  return address && <img className="picture" src={address} alt={words} title={words} draggable={false} />;
}
