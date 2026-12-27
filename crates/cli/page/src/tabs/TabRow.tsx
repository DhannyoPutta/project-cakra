// The row on top: a tab for each project that is open, and the + for one that was open before.

import "./tabs.css";
import { useEffect, useLayoutEffect, useRef, useState, type Pressed } from "../react.ts";
import { closeTab, fetchKnown, openKnown, type Known } from "../server.ts";
import { Sign } from "../Sign.tsx";
import { titleOf } from "../state.ts";
import { theme } from "../theme.ts";
import type { Moving } from "./moving.tsx";
import { markOf, type Tab } from "./row.ts";

type Props = {
  tabs: Tab[];
  /** What tells those with the same title apart, also from the ones in the other row. */
  ends: ReadonlyMap<number, string>;
  at: number;
  /** The first or the second, if two projects show. */
  column: number;
  onChoose: (at: number) => void;
  /** Somebody does something here, so the next project opens here too. */
  onUse: () => void;
  /** Not said here, because this row goes away with its last project. */
  onSay: (said: string | null) => void;
  moving: Moving;
};

export const tabId = (at: number) => `tab-${at}`;
export const bodyId = (at: number) => `project-${at}`;

export function TabRow({ tabs, ends, at, column, onChoose, onUse, onSay, moving }: Props) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector(`[aria-selected="true"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [at]);

  const goOn = (event: Pressed) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (by === undefined || !(event.target as Element).matches("[role=tab]")) return;
    event.preventDefault();
    const place = tabs.findIndex((tab) => tab.at === at);
    const next = tabs[(place + by + tabs.length) % tabs.length]!;
    onChoose(next.at);
    document.getElementById(tabId(next.at))!.focus();
  };
  const close = (tab: Tab) => {
    closeTab(tab.at).then(
      () => onSay(tab.is === "running" ? `${titleOf(tab)} is still running. Press + to open it again.` : null),
      (error: Error) => onSay(error.message),
    );
  };
  return (
    <nav className="tabrow" aria-label="Open projects" style={{ gridColumn: column }} onFocusCapture={onUse} onPointerDownCapture={onUse}>
      <div ref={list} className="projects" role="tablist" onKeyDown={goOn}>
        {tabs.map((tab) => {
          const mark = markOf(tab);
          const isOn = tab.at === at;
          return (
            <div key={tab.at} className="project-tab" role="presentation" data-on={isOn || undefined} title={tab.folder}>
              <button
                type="button"
                role="tab"
                id={tabId(tab.at)}
                aria-selected={isOn}
                aria-controls={bodyId(tab.at)}
                tabIndex={isOn ? 0 : -1}
                onClick={() => onChoose(tab.at)}
                onPointerDown={(event) => moving.take(event, tab)}
                onContextMenu={(event) => moving.openMenu(event, tab)}
              >
                <span className="project-name">{titleOf(tab)}</span>
                {ends.has(tab.at) && <span className="tab-folder code">{ends.get(tab.at)}</span>}
                {mark && <small className={`tone-${mark.tone}`}>{mark.word}</small>}
              </button>
              <Sign words={["Close", titleOf(tab), ends.get(tab.at)].filter(Boolean).join(" ")} shape={theme.signs.close} onClick={() => close(tab)} />
            </div>
          );
        })}
      </div>
      <Adder onSay={onSay} />
    </nav>
  );
}

function Adder({ onSay }: { onSay: (said: string) => void }) {
  const [known, setKnown] = useState<Known[] | null>(null);
  const place = useRef<HTMLDivElement>(null);
  const isOpen = known !== null;
  const close = () => {
    setKnown(null);
    place.current!.querySelector("button")!.focus();
  };
  useLayoutEffect(() => {
    if (!isOpen) return;
    const menu = place.current!.querySelector<HTMLElement>(".menu")!;
    // It begins under the +, unless that is too far to the right.
    const over = menu.getBoundingClientRect().right - place.current!.parentElement!.getBoundingClientRect().right;
    if (over > 0) menu.style.left = `${-over}px`;
    menu.focus();
    const click = (event: PointerEvent) => {
      if (!place.current!.contains(event.target as Node)) setKnown(null);
    };
    window.addEventListener("pointerdown", click);
    return () => window.removeEventListener("pointerdown", click);
  }, [isOpen]);
  const fail = (error: Error) => {
    setKnown(null);
    onSay(error.message);
  };
  return (
    <div
      ref={place}
      className="adder"
      onKeyDown={(event) => {
        if (event.key === "Escape" && isOpen) close();
      }}
      onBlur={(event) => {
        if (isOpen && !event.currentTarget.contains(event.relatedTarget)) setKnown(null);
      }}
    >
      <Sign
        words="Open another project"
        shape={theme.signs.add}
        isOpen={isOpen}
        onClick={() => (isOpen ? close() : fetchKnown().then(setKnown, fail))}
      />
      {known && (
        <div className="menu" role="group" aria-label="Projects you opened before" tabIndex={-1}>
          <h2>Projects you opened before</h2>
          {known.map(({ id, name, folder }) => (
            <button
              key={id}
              type="button"
              onClick={() => {
                close();
                openKnown(id).catch(fail);
              }}
            >
              {name}
              <span className="soft code small">{folder}</span>
            </button>
          ))}
          {known.length === 0 && <p className="soft">None besides those that are open.</p>}
          <p className="soft small">
            For any other folder, type <span className="code">cakrawala board FOLDER</span> in a
            terminal. It opens here as a tab.
          </p>
        </div>
      )}
    </div>
  );
}
