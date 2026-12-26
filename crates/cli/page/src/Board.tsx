// The whole page: the grade on top, the cards in the middle, and the chosen card below.

import "./board.css";
import { sizeOf, type Card, type Wire } from "./canvas/cards.ts";
import { Canvas } from "./canvas/Canvas.tsx";
import { freePlace, type Box, type Point } from "./canvas/grid.ts";
import { tidy } from "./canvas/tidy.ts";
import { useEffect, useMemo, useRef, useState } from "./react.ts";
import { Panel } from "./panel/Panel.tsx";
import { Question } from "./Question.tsx";
import { RunButton } from "./RunButton.tsx";
import { useRuns, type Runs } from "./runs.ts";
import { fetchFile, follow } from "./server.ts";
import { cardOf, firstOf, runWords, wiresOf, withRun, type State, type Step } from "./state.ts";
import { Summary } from "./Summary.tsx";

export function Board() {
  const [state, setState] = useState<State | null>(null);
  const [lost, setLost] = useState<string | null>(null);
  useEffect(() => {
    const stop = new AbortController();
    void follow((news) => {
      if ("lost" in news) return setLost(news.lost);
      setLost(null);
      if ("state" in news) setState(news.state);
      else setState((state) => state && withRun(state, news.run));
    }, stop.signal);
    return () => stop.abort();
  }, []);

  return (
    <main className="board">
      {lost && (
        <p className="panel tone-note" role="alert">
          {lost}
        </p>
      )}
      {state && <Project state={state} />}
      {!state && !lost && <p className="soft">Looking at the project…</p>}
    </main>
  );
}

function Project({ state }: { state: State }) {
  const runs = useRuns(state);
  return (
    <>
      <Summary state={state}>{state.steps && <RunButton state={state} runs={runs} />}</Summary>
      {state.mistakes && <Mistakes state={state} />}
      {state.steps && <Flow state={state} steps={state.steps} runs={runs} />}
    </>
  );
}

function Mistakes({ state }: { state: State }) {
  return (
    <section className="panel mistakes">
      <h2 className="tone-extreme">The project has mistakes</h2>
      <ul>
        {state.mistakes!.map(({ file, line, message }, index) => (
          <li key={index}>
            <span className="code">{line === null ? file : `${file}:${line}`}</span> {message}
          </li>
        ))}
      </ul>
    </section>
  );
}

function Flow({ state, steps, runs }: { state: State; steps: Step[]; runs: Runs }) {
  const byName = useMemo(() => new Map(steps.map((step) => [step.name, step])), [steps]);
  const pictures = usePictures(steps);
  const same = useSame();
  const cards = same(
    steps.map((step) =>
      cardOf(step, byName, (name, result) => pictures.get(keyOf(name, result)) ?? null),
    ),
  );
  const wires = useMemo(() => wiresOf(state), [state]);
  const [places, setPlace] = usePlaces(cards, wires);
  const [chosen, choose] = useState<string | null>(null);
  const step = byName.get(chosen ?? "") ?? byName.get(firstOf(state) ?? "");
  const words = step && state.run === null ? runWords(state, step.name) : null;
  const runThis = words === null
    ? null
    : { words, isOff: runs.isSending, start: () => runs.start({ step: step!.name }) };
  return (
    <>
      <div className="middle">
        <Canvas
          cards={cards}
          wires={wires}
          places={places}
          onPlace={setPlace}
          chosen={step?.name ?? null}
          onChoose={(name) => {
            // Going somewhere else is no answer, so nothing runs.
            if (runs.open) runs.close();
            choose(name);
          }}
        />
      </div>
      {runs.open ? (
        <Question open={runs.open} runs={runs} />
      ) : (
        step && <Panel key={step.name} step={step} runThis={runThis} />
      )}
    </>
  );
}

/** Keeps every card that did not change, so that only the others are drawn again. */
function useSame() {
  const before = useRef(new Map<string, { text: string; card: Card }>());
  const list = useRef<Card[]>([]);
  return (cards: Card[]): Card[] => {
    const now = new Map(
      cards.map((card) => {
        const text = JSON.stringify(card);
        const old = before.current.get(card.name);
        return [card.name, old?.text === text ? old : { text, card }];
      }),
    );
    before.current = now;
    const next = cards.map(({ name }) => now.get(name)!.card);
    const isSame =
      next.length === list.current.length && next.every((card, i) => card === list.current[i]);
    if (!isSame) list.current = next;
    return list.current;
  };
}

/** Where the cards are. Tidy, until the user moves one. */
function usePlaces(cards: Card[], wires: Wire[]) {
  const [moved, setMoved] = useState<ReadonlyMap<string, Point> | null>(null);
  const tidied = useMemo(() => tidy(cards, wires), [cards, wires]);
  const places = useMemo(() => {
    if (moved === null) return tidied;
    const all = new Map<string, Point>();
    const taken: Box[] = [];
    for (const card of cards) {
      const size = sizeOf(card);
      const known = moved.get(card.name);
      const at: Point = known ?? freePlace({ ...tidied.get(card.name)!, ...size }, taken);
      taken.push({ ...at, ...size });
      all.set(card.name, at);
    }
    return all;
  }, [moved, tidied, cards]);
  const setPlace = (name: string, at: Point) => setMoved(new Map(places).set(name, at));
  return [places, setPlace] as const;
}

const keyOf = (step: string, result: string) => JSON.stringify([step, result]);

/** The pictures that cards show, as addresses. Each is fetched again after a new run. */
function usePictures(steps: Step[]): ReadonlyMap<string, string> {
  const [addresses, setAddresses] = useState<ReadonlyMap<string, string>>(new Map());
  const known = useRef(new Map<string, { version: string; stop: AbortController }>());
  useEffect(() => {
    const wanted = new Map<string, { step: string; result: string; version: string }>();
    for (const { name, looks, standing } of steps) {
      for (const { result, picture } of looks) {
        if (picture === undefined) continue;
        wanted.set(keyOf(name, result), { step: name, result, version: `${standing.ran_at}` });
      }
    }
    const set = (key: string, address: string | null) =>
      setAddresses((before) => {
        const old = before.get(key);
        if (old === undefined && address === null) return before;
        if (old !== undefined) URL.revokeObjectURL(old);
        const now = new Map(before);
        if (address === null) now.delete(key);
        else now.set(key, address);
        return now;
      });
    for (const [key, { stop }] of known.current) {
      if (wanted.has(key)) continue;
      stop.abort();
      known.current.delete(key);
      set(key, null);
    }
    for (const [key, { step, result, version }] of wanted) {
      const before = known.current.get(key);
      if (before?.version === version) continue;
      before?.stop.abort();
      const stop = new AbortController();
      known.current.set(key, { version, stop });
      fetchFile(step, result, stop.signal).then(
        (file) => stop.signal.aborted || set(key, URL.createObjectURL(file)),
        // The panel says what is wrong with it.
        () => stop.signal.aborted || set(key, null),
      );
    }
  }, [steps]);
  return addresses;
}
