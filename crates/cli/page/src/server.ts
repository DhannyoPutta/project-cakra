// Talks to `cakrawala board`. Everything needs the key, which comes with the address, after
// the `#`, so that it gets into no log.

import type { Place as CardPlace } from "./canvas/layout.ts";
import type { Change } from "./change.ts";
import { cleanPage } from "./clean.ts";
import type { Arrangement } from "./panel/areas.ts";
import type { questionOf } from "./panel/sift.ts";
import type { Rows } from "./panel/Table.tsx";
import type { Figure, Point, Said as Told } from "./parts/chart/figure.ts";
import type { Grade, RunNow, State } from "./state.ts";
import type { Row } from "./tabs/row.ts";
import { Ears } from "./terminal/ears.ts";
import type { PartKind } from "./views/making.ts";
import type { Card, Show, Shows } from "./views/views.ts";
import type { Looks } from "./wear.ts";
import type { Said, Size, Spot } from "./terminal/shell.ts";

const key = new URLSearchParams(location.hash.slice(1)).get("key") ?? "";

/** What only our server knows. When it is over, another program can get its address. */
let proof: string | null = null;
let isStranger = false;

/** An answer that is a no, with a sentence for the user. */
export class Refusal extends Error {
  readonly error: string;

  constructor(error: string, message: string) {
    super(message);
    this.error = error;
  }
}

async function ask(path: string, options: RequestInit = {}): Promise<Response> {
  const answer = isStranger ? null : await fetch(path, {
    ...options, headers: { ...options.headers, "Cakrawala-Key": key },
  });
  const shown = answer?.headers.get("Cakrawala-Proof") ?? null;
  if (answer?.ok) proof ??= shown;
  if (!answer || shown !== proof) {
    isStranger = true;
    throw new Refusal("stranger", "This board has ended. Start `cakrawala board` again, and use the new address");
  }
  if (answer.ok) return answer;
  const no = await answer.json().catch(() => ({}));
  throw new Refusal(no.error ?? "trouble", no.message ?? `the board answered ${answer.status}`);
}

/** With `keepalive`, it also arrives if the page goes away. */
async function post<T>(path: string, body: object, signal?: AbortSignal, keepalive = false): Promise<T> {
  const headers = { "Content-Type": "application/json" };
  return (await ask(path, { method: "POST", headers, body: JSON.stringify(body), signal, keepalive })).json();
}

/** Remembers where the areas are, for all projects. */
export const keepArrangement = (arrangement: Arrangement) => post("/api/areas", arrangement);

/** Remembers what changed of how the board looks, for all projects. Also if the page closes now. */
export function keepLooks(now: Looks, before: Looks) {
  const theme = now.theme !== before.theme && { theme: now.theme };
  const canvas = Object.entries(now.canvas).filter(([side, one]) => one !== before.canvas[side as keyof Looks["canvas"]]);
  return post("/api/look", { ...theme, ...Object.fromEntries(canvas) }, undefined, true);
}

/** A project that was open before. Only the server knows which folder `id` stands for. */
export type Known = { id: string; name: string; folder: string };

export const fetchKnown = async (): Promise<Known[]> => (await ask("/api/known")).json();
/** Every part that can be on a card, the same for all projects. */
export const fetchParts = async (): Promise<PartKind[]> => (await ask("/api/parts")).json();
export const openKnown = (id: string) => post<{ at: number }>("/api/open", { id });
export const closeTab = (at: number) => post("/api/close", { at });

/** One part of a step, such as its rows. */
export type Part = "rows" | "drawn" | "text" | "style" | "code" | "story" | "section" | "log" | "why";

/** The code of a step. `run` is how a program is started. Without a `version` it cannot be
 * changed here, and `why` says the reason. */
export type Read = {
  run: string | null;
  file: string | null;
  text: string | null;
  version: string | null;
  why: string | null;
};

/** `other` is a version that the user decided against. */
export type NewCode = { text: string; before: string; other: string | null };

/** Nothing was written if there is something else in the file `now`. */
export type Written =
  | { version: string; now: null }
  | { version: null; now: { text: string; version: string } };

type About = Record<string, string | number>;

/** How heavy it is to read all of a table. The grade is not there if nobody knows. */
export type Asks = { words: string; grade: Grade | null; work: string | null };

/** `knows` is whether the user knows how heavy it is. If not, the answer can be only that. */
type OfTable = { result: string; knows: boolean };

/** Each with how often it is there. No list if there are too many. */
export type Values = [string | null, number][] | null;

export type Server = {
  /** Asks for something to be done. */
  post<T>(path: string, body: object): Promise<T>;
  /** Asks for something about the project. */
  get<T>(path: string, about?: About, signal?: AbortSignal): Promise<T>;
  /** The same for the project as it was in an earlier run. Only the results and the code of
   * its steps can be asked for there. */
  asOf(run: number): Server;
  read<T>(step: string, part: Part, about: About, signal: AbortSignal): Promise<T>;
  /** The rows of a table in another order, or only some of them. */
  sifted(
    step: string,
    about: OfTable & { from: number; most?: number; sift: ReturnType<typeof questionOf> },
    signal: AbortSignal,
  ): Promise<Rows | { asks: Asks }>;
  /** What a ready-made part of a card shows. */
  figure(show: Show, signal: AbortSignal): Promise<Figure>;
  /** What else the row of one of its points has. */
  rowOf(show: Show, at: Point, signal: AbortSignal): Promise<Told[]>;
  /** Which values a column has. */
  values(step: string, about: OfTable & { column: string }, signal: AbortSignal): Promise<{ values: Values } | { asks: Asks }>;
  saveCode(step: string, code: NewCode): Promise<Written>;
  saveStory(step: string, story: NewCode): Promise<Written>;
  /** What is on the cards with these texts. */
  readCards(texts: string[], signal: AbortSignal): Promise<Card[]>;
  /** The text of a card that shows something else then. */
  writeCard(text: string, shows: Shows): Promise<string>;
  /** Saves a picture for the story of a step, and gives where it is. */
  savePicture(step: string, picture: Blob): Promise<string>;
  /** One that is in `stories/pictures/`. */
  fetchPicture(name: string, signal: AbortSignal): Promise<Blob>;
  /** Gives the number with which it can be taken back, if it was a delete. */
  change(change: Change, place: CardPlace | null): Promise<number | null>;
  /** Brings back what the last delete took away. */
  undo(id: number): Promise<void>;
  /** The files of the project that can be data. */
  dataFiles(): Promise<string[]>;
  /** A result as a file that the page can show. It needs no name if there is only one. */
  fetchFile(step: string, result: string | null, signal: AbortSignal): Promise<Blob>;
  /** An image of a folder, or a result that is one and needs no name. */
  fetchImage(step: string, result: string | null, name: string | null, signal: AbortSignal): Promise<Blob>;
  /** An address that shows a page once, in a frame without any rights. */
  openPage(step: string, result: string, signal: AbortSignal): Promise<string>;
  /** Some rows of the table that a try gave last. */
  readTried(id: number, about: { from: number; most: number }, signal: AbortSignal): Promise<Rows>;
  /** A picture of it, counted from 1. */
  fetchTried(id: number, number: number, signal: AbortSignal): Promise<Blob>;
  /** Starts the shell of the project, or goes on with the one that is there. */
  openShell(size: Size): Promise<{ shell: number }>;
  /** Tells what the shell says from there on, until the signal or until the line ends. */
  hearShell(from: Spot | null, hear: (said: Said) => Promise<void>, signal: AbortSignal): Promise<void>;
};

const queryOf = (about: About) => {
  const query = new URLSearchParams(Object.entries(about).map(([k, v]) => [k, String(v)]));
  return query.size === 0 ? "" : `?${query}`;
};

/** What can be asked about the project of one tab. `past` is the number of an earlier run. */
export function serverAt(at: number, past?: number): Server {
  const start = `/api/at/${at}`;
  const pathOf = (step: string, part: string, about: About) =>
    `${start}/steps/${encodeURIComponent(step)}/${part}${queryOf(past === undefined ? about : { ...about, past })}`;
  const fileOf = (step: string, result: string | null, signal: AbortSignal) =>
    ask(pathOf(step, "file", result === null ? {} : { result }), { signal });
  return {
    post: (path, body) => post(start + path, body),
    get: async (path, about = {}, signal) => (await ask(start + path + queryOf(about), { signal })).json(),
    asOf: (run) => serverAt(at, run),
    read: async (step, part, about, signal) => (await ask(pathOf(step, part, about), { signal })).json(),
    sifted: (step, about, signal) => post(`${start}/steps/${encodeURIComponent(step)}/rows`, { ...about, past }, signal),
    values: (step, about, signal) => post(`${start}/steps/${encodeURIComponent(step)}/values`, { ...about, past }, signal),
    figure: (show, signal) => post(`${start}/figure`, { show, past }, signal),
    rowOf: (show, at, signal) => post(`${start}/figure/row`, { show, at, past }, signal),
    saveCode: (step, code) => post(`${start}/steps/${encodeURIComponent(step)}/code`, code),
    saveStory: (step, story) => post(`${start}/steps/${encodeURIComponent(step)}/story`, story),
    readCards: async (texts, signal) => {
      const body = JSON.stringify({ texts, past: past ?? null });
      const headers = { "Content-Type": "application/json" };
      return (await (await ask(`${start}/stories/cards`, { method: "POST", headers, body, signal })).json()).cards;
    },
    writeCard: async (text, shows) => (await post<{ text: string }>(`${start}/stories/card`, { text, shows })).text,
    savePicture: async (step, picture) => {
      const path = `${start}/steps/${encodeURIComponent(step)}/story/pictures`;
      const headers = { "Content-Type": "application/octet-stream" };
      return (await (await ask(path, { method: "POST", headers, body: picture })).json()).path;
    },
    fetchPicture: async (name, signal) =>
      (await ask(`${start}/stories/pictures/${encodeURIComponent(name)}`, { signal })).blob(),
    change: async (change, place) => (await post<{ undo: number | null }>(`${start}/change`, { change, place })).undo,
    undo: async (id) => void (await post(`${start}/undo`, { id })),
    dataFiles: async () => (await ask(`${start}/data`)).json(),
    fetchFile: async (step, result, signal) => (await fileOf(step, result, signal)).blob(),
    fetchImage: async (step, result, name, signal) => {
      const query = new URLSearchParams(Object.entries({ result, name, past }).flatMap(([key, value]) => (value == null ? [] : [[key, String(value)]])));
      return (await ask(`${start}/steps/${encodeURIComponent(step)}/image?${query}`, { signal })).blob();
    },
    openPage: async (step, result, signal) => {
      const page = await (await fileOf(step, result, signal)).text();
      const headers = { "Content-Type": "text/plain; charset=utf-8" };
      const answer = await ask("/api/page", { method: "POST", headers, body: cleanPage(page), signal });
      return (await answer.json()).path;
    },
    readTried: async (id, { from, most }, signal) =>
      (await ask(`${start}/tries/${id}/rows?from=${from}&most=${most}`, { signal })).json(),
    fetchTried: async (id, number, signal) =>
      (await ask(`${start}/tries/${id}/picture?number=${number}`, { signal })).blob(),
    openShell: (size) => post(`${start}/terminal`, size),
    hearShell: (spot, hear, signal) => ears.hear({ at, spot }, hear, signal),
  };
}

/** At most two projects show. Another one is on its way out. */
const ears = new Ears(async ([one, beside], signal) => {
  const query = new URLSearchParams();
  const add = (start: string, spot: Spot | null) => {
    if (spot === null) return;
    query.set(`${start}shell`, String(spot.shell));
    query.set(`${start}from`, String(spot.from));
  };
  add("", one!.spot);
  if (beside) {
    query.set("beside", String(beside.at));
    add("beside_", beside.spot);
  }
  const answer = await ask(`/api/at/${one!.at}/terminal?${query}`, { signal });
  return (async function* () {
    for await (const { name, data } of events(answer.body!)) {
      yield { at: name === "said" ? one!.at : beside!.at, said: JSON.parse(data) };
    }
  })();
});

/** What changed, of which project. `run` is only what changes while a run goes on. */
export type News =
  | { row: Row }
  | { at: number; state: State }
  | { at: number; run: RunNow }
  | { lost: string };

/** How long to wait before trying again, in milliseconds. */
const AGAIN = 1000;

/** Tells about every change until the signal, and keeps trying if the server is gone. All
 * about the one or two projects that show, and of the others only what the row of tabs shows.
 * A browser has room for few such streams, so there is one for all of them. */
export async function follow(
  [at, beside]: number[],
  hear: (news: News) => void,
  signal: AbortSignal,
): Promise<void> {
  const shown = [at === undefined ? [] : `at=${at}`, beside === undefined ? [] : `beside=${beside}`].flat();
  const path = ["/api/changes", ...(shown.length > 0 ? [shown.join("&")] : [])].join("?");
  while (!signal.aborted) {
    try {
      const answer = await ask(path, { signal });
      for await (const { name, data } of events(answer.body!)) {
        if (name === "tabs") hear({ row: JSON.parse(data) });
        if (name === "state") hear({ at: at!, state: JSON.parse(data) });
        if (name === "run") hear({ at: at!, run: JSON.parse(data) });
        if (name === "state beside") hear({ at: beside!, state: JSON.parse(data) });
        if (name === "run beside") hear({ at: beside!, run: JSON.parse(data) });
      }
      throw new Error("the stream ended");
    } catch (error) {
      if (signal.aborted) return;
      if (error instanceof Refusal) {
        hear({ lost: error.message.endsWith(".") ? error.message : `${error.message}.` });
        // Another try gives the same answer.
        if (error.error === "no_key" || error.error === "stranger") return;
      } else {
        hear({ lost: "`cakrawala board` does not answer. It may have ended; then start it again." });
      }
    }
    await new Promise((done) => setTimeout(done, AGAIN));
  }
}

/** Reads server-sent events. The browser's own reader cannot send the key. */
export async function* events(
  body: ReadableStream<Uint8Array>,
): AsyncGenerator<{ name: string; data: string }> {
  const decoder = new TextDecoder();
  const reader = body.getReader();
  let rest = "";
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return;
      rest += decoder.decode(value, { stream: true });
      const whole = rest.split("\n\n");
      rest = whole.pop()!;
      for (const event of whole) {
        let [name, data] = ["", ""];
        for (const line of event.split("\n")) {
          if (line.startsWith("event: ")) name = line.slice(7);
          if (line.startsWith("data: ")) data += line.slice(6);
        }
        if (name) yield { name, data };
      }
    }
  } finally {
    await reader.cancel().catch(() => {});
  }
}
