// Talks to `cakrawala board`. Everything needs the key, which comes with the address, after
// the `#`, so that it gets into no log.

import type { Place as CardPlace } from "./canvas/layout.ts";
import type { Change } from "./change.ts";
import { cleanPage } from "./clean.ts";
import type { Place } from "./panel/dock.ts";
import type { RunNow, State } from "./state.ts";
import type { Row } from "./tabs/row.ts";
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

async function post<T>(path: string, body: object): Promise<T> {
  const headers = { "Content-Type": "application/json" };
  return (await ask(path, { method: "POST", headers, body: JSON.stringify(body) })).json();
}

/** Remembers where the panel is, for all projects. */
export const keepPanel = (place: Place) => post("/api/panel", place);

/** A project that was open before. Only the server knows which folder `id` stands for. */
export type Known = { id: string; name: string; folder: string };

export const fetchKnown = async (): Promise<Known[]> => (await ask("/api/known")).json();
export const openKnown = (id: string) => post<{ at: number }>("/api/open", { id });
export const closeTab = (at: number) => post("/api/close", { at });

/** One part of a step, such as its rows. */
export type Part = "rows" | "text" | "code" | "section" | "log" | "why";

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

export type Server = {
  /** Asks for something to be done. */
  post<T>(path: string, body: object): Promise<T>;
  read<T>(step: string, part: Part, about: About, signal: AbortSignal): Promise<T>;
  saveCode(step: string, code: NewCode): Promise<Written>;
  change(change: Change, place: CardPlace | null): Promise<void>;
  /** The files of the project that can be data. */
  dataFiles(): Promise<string[]>;
  /** A result as a file that the page can show. */
  fetchFile(step: string, result: string, signal: AbortSignal): Promise<Blob>;
  /** An address that shows a page once, in a frame without any rights. */
  openPage(step: string, result: string, signal: AbortSignal): Promise<string>;
  /** Starts the shell of the project, or goes on with the one that is there. */
  openShell(size: Size): Promise<{ shell: number }>;
  /** What the shell says from there on, until the signal. */
  hearShell(from: Spot | null, signal: AbortSignal): AsyncGenerator<Said>;
};

/** What can be asked about the project of one tab. */
export function serverAt(at: number): Server {
  const start = `/api/at/${at}`;
  const pathOf = (step: string, part: string, about: About) => {
    const query = new URLSearchParams(Object.entries(about).map(([k, v]) => [k, String(v)]));
    return `${start}/steps/${encodeURIComponent(step)}/${part}?${query}`;
  };
  const fileOf = (step: string, result: string, signal: AbortSignal) =>
    ask(pathOf(step, "file", { result }), { signal });
  return {
    post: (path, body) => post(start + path, body),
    read: async (step, part, about, signal) => (await ask(pathOf(step, part, about), { signal })).json(),
    saveCode: (step, code) => post(`${start}/steps/${encodeURIComponent(step)}/code`, code),
    change: async (change, place) => void (await post(`${start}/change`, { change, place })),
    dataFiles: async () => (await ask(`${start}/data`)).json(),
    fetchFile: async (step, result, signal) => (await fileOf(step, result, signal)).blob(),
    openPage: async (step, result, signal) => {
      const page = await (await fileOf(step, result, signal)).text();
      const headers = { "Content-Type": "text/plain; charset=utf-8" };
      const answer = await ask("/api/page", { method: "POST", headers, body: cleanPage(page), signal });
      return (await answer.json()).path;
    },
    openShell: (size) => post(`${start}/terminal`, size),
    hearShell: async function* (from, signal) {
      const query = from ? `?shell=${from.shell}&from=${from.from}` : "";
      const answer = await ask(`${start}/terminal${query}`, { signal });
      for await (const { data } of events(answer.body!)) yield JSON.parse(data);
    },
  };
}

/** `run` is only what changes while a run goes on. */
export type News = { row: Row } | { state: State } | { run: RunNow } | { lost: string };

/** How long to wait before trying again, in milliseconds. */
const AGAIN = 1000;

/** Tells about every change until the signal, and keeps trying if the server is gone. All
 * about the project `at`, and of the others only what the row of tabs shows. A browser has
 * room for few such streams, so there is one for all of them. */
export async function follow(
  at: number | null,
  hear: (news: News) => void,
  signal: AbortSignal,
): Promise<void> {
  while (!signal.aborted) {
    try {
      const answer = await ask(at === null ? "/api/changes" : `/api/changes?at=${at}`, { signal });
      for await (const { name, data } of events(answer.body!)) {
        if (name === "tabs") hear({ row: JSON.parse(data) });
        if (name === "state") hear({ state: JSON.parse(data) });
        if (name === "run") hear({ run: JSON.parse(data) });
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
