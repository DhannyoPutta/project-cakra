// Talks to `cakrawala board`. Everything needs the key, which comes with the address, after
// the `#`, so that it gets into no log.

import { cleanPage } from "./clean.ts";
import type { RunNow, State } from "./state.ts";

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

/** Asks for something to be done. */
export async function post<T>(path: string, body: object): Promise<T> {
  const headers = { "Content-Type": "application/json" };
  return (await ask(path, { method: "POST", headers, body: JSON.stringify(body) })).json();
}

/** One part of a step, such as its rows. */
export type Part = "rows" | "text" | "code" | "log" | "why";

const pathOf = (step: string, part: string, about: Record<string, string | number>) => {
  const query = new URLSearchParams(Object.entries(about).map(([k, v]) => [k, String(v)]));
  return `/api/steps/${encodeURIComponent(step)}/${part}?${query}`;
};

export async function read<T>(
  step: string,
  part: Part,
  about: Record<string, string | number>,
  signal: AbortSignal,
): Promise<T> {
  return (await ask(pathOf(step, part, about), { signal })).json();
}

/** A result as a file that the page can show. */
export async function fetchFile(step: string, result: string, signal: AbortSignal): Promise<Blob> {
  return (await ask(pathOf(step, "file", { result }), { signal })).blob();
}

/** An address that shows a page once, in a frame without any rights. */
export async function openPage(step: string, result: string, signal: AbortSignal): Promise<string> {
  const page = await (await ask(pathOf(step, "file", { result }), { signal })).text();
  const headers = { "Content-Type": "text/plain; charset=utf-8" };
  const answer = await ask("/api/page", { method: "POST", headers, body: cleanPage(page), signal });
  return (await answer.json()).path;
}

/** `run` is only what changes while a run goes on. */
export type News = { state: State } | { run: RunNow } | { lost: string };

/** How long to wait before trying again, in milliseconds. */
const AGAIN = 1000;

/** Tells about every change until the signal, and keeps trying if the server is gone. */
export async function follow(hear: (news: News) => void, signal: AbortSignal): Promise<void> {
  while (!signal.aborted) {
    try {
      const answer = await ask("/api/changes", { signal });
      for await (const { name, data } of events(answer.body!)) {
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
