// The terminal in the panel: the shell of the project, in its folder. The shell belongs to
// the server and goes on when nobody looks. What it said stays here for as long as the page.

import "./terminal.css";
import { useServer } from "../at.ts";
import { Message } from "../parts/Message.tsx";
import { useEffect, useLayoutEffect, useRef, useState } from "../react.ts";
import type { Server } from "../server.ts";
import { bytesOf, Typist, type Size, type Spot } from "./shell.ts";
import { draw, type Screen } from "./xterm.ts";

/** What stays while the panel shows something else. */
type Kept = {
  screen: Screen;
  /** How much of the shell is on the screen. */
  spot: Spot | null;
  /** The number of the shell that is there. */
  shell: number | null;
  isOver: boolean;
  typed: (text: string) => void;
  leave: () => void;
};

export type Terminal = ReturnType<typeof useTerminal>;

/** One for each project. */
export function useTerminal(isOn: boolean) {
  const kept = useRef<Kept | null>(null);
  // Only when someone opened it, or was in it. What is typed for the board must not end up
  // here.
  const takesFocus = useRef(false);
  useEffect(
    () => () => {
      kept.current?.screen.end();
      kept.current = null;
    },
    [],
  );
  return { isOn, kept, takesFocus };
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
  // It can also be asked for when it is there already.
  useEffect(() => {
    if (!terminal.takesFocus.current) return;
    terminal.takesFocus.current = false;
    // Whoever goes through the tabs with the arrow keys is not taken away from them.
    if (!document.activeElement?.matches(":focus-visible")) terminal.kept.current!.screen.focus();
  });
  useLayoutEffect(() => {
    const here = place.current!;
    // Before it leaves the page, because then the focus is gone.
    return () => {
      terminal.takesFocus.current ||= here.contains(document.activeElement);
    };
  }, [terminal.takesFocus]);
  return (
    <>
      {problem && <Message is="note" role="alert">{problem}</Message>}
      <div ref={place} className="room-of-screen" />
    </>
  );
}

function make(): Kept {
  const kept: Kept = {
    screen: draw({ type: (text) => kept.typed(text), leave: () => kept.leave() }),
    spot: null,
    shell: null,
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
  // Each is for one shell. What waits must not reach the next one.
  const typistFor = (shell: number) => {
    const send = async (text: string) => {
      await server.post("/terminal/keys", { shell, text });
      setProblem(null);
    };
    return { shell, typist: new Typist(send, fail) };
  };
  let typing: ReturnType<typeof typistFor> | null = null;
  const tellSize = (size: Size) => {
    if (kept.isOver || kept.shell === null) return;
    // It is told again after the next change.
    server.post("/terminal/size", { shell: kept.shell, ...size }).catch(() => {});
  };
  let stop: AbortController | null = null;

  const open = async (size: Size) => {
    kept.shell = (await server.openShell(size)).shell;
    kept.isOver = false;
    setProblem(null);
  };
  const hear = async (signal: AbortSignal) => {
    while (!signal.aborted) {
      try {
        const size = screen.fit();
        if (kept.spot === null) await open(size);
        else tellSize(size);
        setProblem(null);
        await server.hearShell(kept.spot, async (said) => {
          const { shell, from, text, is_start, is_past, is_over } = said;
          // At once, or it would come twice after a quick change of tabs.
          kept.spot = { shell, from };
          kept.shell = shell;
          await screen.write(bytesOf(text), is_start, is_past);
          if (is_over && !kept.isOver) screen.say("The shell has ended. Press Enter to start a new one.");
          kept.isOver = is_over;
        }, signal);
      } catch (error) {
        if (signal.aborted) return;
        fail(error as Error);
      }
      await new Promise((done) => setTimeout(done, AGAIN));
    }
  };

  kept.typed = (text) => {
    if (!kept.isOver) {
      if (kept.shell === null) return;
      if (typing?.shell !== kept.shell) typing = typistFor(kept.shell);
      return void typing.typist.type(text);
    }
    // The stream goes on with the new one.
    if (text === "\r") open(screen.fit()).catch(fail);
  };

  place.append(screen.place);
  screen.attach();
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Without a size, it is in a tab that does not show. A browser has only a few lines to the
  // server for all windows together, so it takes one only when somebody looks.
  const look = () => {
    clearTimeout(timer);
    const isSeen = place.clientWidth > 0 && place.clientHeight > 0 && document.visibilityState === "visible";
    if (!isSeen) {
      stop?.abort();
      stop = null;
    } else if (stop === null) {
      stop = new AbortController();
      void hear(stop.signal);
    } else {
      timer = setTimeout(() => tellSize(screen.fit()), QUIET);
    }
  };
  const observer = new ResizeObserver(look);
  observer.observe(place);
  document.addEventListener("visibilitychange", look);
  return () => {
    observer.disconnect();
    document.removeEventListener("visibilitychange", look);
    clearTimeout(timer);
    stop?.abort();
    kept.typed = () => {};
    screen.detach();
  };
}
