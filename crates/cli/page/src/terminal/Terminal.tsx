// The terminal in the panel: the shell of the project, in its folder. The shell belongs to
// the server and goes on when nobody looks. What it said stays here for as long as the page.

import "./terminal.css";
import { useServer } from "../at.ts";
import { useEffect, useRef, useState } from "../react.ts";
import type { Server } from "../server.ts";
import { bytesOf, Typist, type Size, type Spot } from "./shell.ts";
import { draw, type Screen } from "./xterm.ts";

/** What stays while the panel shows something else. */
type Kept = {
  screen: Screen;
  /** How much of the shell is on the screen. */
  spot: Spot | null;
  /** Whether the next one that starts was started from here. */
  isMine: boolean;
  isOver: boolean;
  typed: (text: string) => void;
  leave: () => void;
};

export type Terminal = ReturnType<typeof useTerminal>;

/** One for each project. */
export function useTerminal(isOn: boolean) {
  const [isOpen, setOpen] = useState(false);
  const kept = useRef<Kept | null>(null);
  useEffect(
    () => () => {
      kept.current?.screen.end();
      kept.current = null;
    },
    [],
  );
  return { isOn, isOpen, setOpen, kept };
}

export function TerminalBody({ terminal, onLeave }: { terminal: Terminal; onLeave: () => void }) {
  if (terminal.isOn) return <Shell terminal={terminal} onLeave={onLeave} />;
  return (
    <p className="soft off">
      The terminal is switched off, because it can do anything on this computer that you can. To
      have it here, end the board and start it with{" "}
      <span className="code">cakrawala board --terminal</span>.
    </p>
  );
}

function Shell({ terminal, onLeave }: { terminal: Terminal; onLeave: () => void }) {
  const server = useServer();
  const place = useRef<HTMLDivElement>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const leave = useRef(onLeave);
  leave.current = onLeave;
  useEffect(() => {
    const kept = (terminal.kept.current ??= make());
    kept.leave = () => leave.current();
    return connect(kept, place.current!, server, setProblem);
  }, [terminal.kept, server]);
  return (
    <>
      {problem && <p className="tone-note" role="alert">{problem}</p>}
      <div ref={place} className="room-of-screen" />
    </>
  );
}

function make(): Kept {
  const kept: Kept = {
    screen: draw({ type: (text) => kept.typed(text), leave: () => kept.leave() }),
    spot: null,
    isMine: false,
    isOver: false,
    typed: () => {},
    leave: () => {},
  };
  return kept;
}

/** How long to wait before trying again, in milliseconds. */
const AGAIN = 1000;
/** The size changes all the time while the edge is dragged. */
const QUIET = 80;

/** Shows the shell in this place until the end that it gives back. */
function connect(
  kept: Kept,
  place: HTMLElement,
  server: Server,
  setProblem: (problem: string | null) => void,
): () => void {
  const { screen } = kept;
  const fail = (error: Error) => setProblem(error.message);
  const typist = new Typist((text) => server.post("/terminal/keys", { text }), fail);
  let stop: AbortController | null = null;

  const open = async (size: Size) => {
    kept.isMine = (await server.openShell(size)).is_new;
    kept.isOver = false;
  };
  const hear = async (signal: AbortSignal) => {
    while (!signal.aborted) {
      try {
        const size = screen.fit();
        if (kept.spot === null) await open(size);
        // If it has ended in the meantime, that is said below.
        else server.post("/terminal/size", size).catch(() => {});
        setProblem(null);
        for await (const said of server.hearShell(kept.spot, signal)) {
          const { shell, from, text, is_start, is_over } = said;
          // At once, or it would come twice after a quick change of tabs.
          kept.spot = { shell, from };
          const isPast = is_start && !kept.isMine;
          kept.isMine = false;
          await screen.write(bytesOf(text), is_start, isPast);
          if (is_over && !kept.isOver) screen.say("The shell has ended. Press Enter to start a new one.");
          kept.isOver = is_over;
        }
      } catch (error) {
        if (signal.aborted) return;
        fail(error as Error);
      }
      await new Promise((done) => setTimeout(done, AGAIN));
    }
  };

  kept.typed = (text) => {
    if (!kept.isOver) return void typist.type(text);
    // The stream goes on with the new one.
    if (text === "\r") open(screen.fit()).catch(fail);
  };

  place.append(screen.place);
  screen.attach();
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Without a size, it is in a tab that does not show. A browser has only a few lines to the
  // server, so it takes one only when somebody looks.
  const observer = new ResizeObserver(([entry]) => {
    const { width, height } = entry!.contentRect;
    clearTimeout(timer);
    if (width === 0 || height === 0) {
      stop?.abort();
      stop = null;
    } else if (stop === null) {
      stop = new AbortController();
      void hear(stop.signal);
    } else {
      timer = setTimeout(() => {
        const size = screen.fit();
        if (!kept.isOver) server.post("/terminal/size", size).catch(() => {});
      }, QUIET);
    }
  });
  observer.observe(place);
  // Whoever goes through the tabs with the arrow keys is not taken away from them.
  if (!document.activeElement?.matches(":focus-visible")) screen.focus();
  return () => {
    observer.disconnect();
    clearTimeout(timer);
    stop?.abort();
    kept.typed = () => {};
    screen.detach();
  };
}
