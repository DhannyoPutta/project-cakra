// The row on top: a tab for each project that is open, and the + for one that was open before.

import "./tabs.css";
import { Sign } from "../parts/Button.tsx";
import { Item } from "../parts/Menu.tsx";
import { Popup } from "../parts/Popup.tsx";
import { Tab as OneTab, Tabs } from "../parts/Tabs.tsx";
import { useEffect, useRef, useState } from "../react.ts";
import { fetchKnown, openKnown, type Known } from "../server.ts";
import { titleOf } from "../state.ts";
import { theme } from "../theme.ts";
import { LookMenu } from "./LookMenu.tsx";
import type { Moving } from "./moving.tsx";
import { markOf, type Tab } from "./row.ts";

type Props = {
  tabs: Tab[];
  /** What tells those with the same title apart, also from the ones in the other row. */
  ends: ReadonlyMap<number, string>;
  at: number;
  /** The first or the second, if two projects show. */
  column: number;
  /** Whether it is the one at the right end. */
  isLast: boolean;
  onChoose: (at: number) => void;
  onClose: (tab: Tab) => void;
  /** Somebody does something here, so the next project opens here too. */
  onUse: () => void;
  /** Not said here, because this row goes away with its last project. */
  onSay: (said: string | null) => void;
  moving: Moving;
};

export const tabId = (at: number) => `tab-${at}`;
export const bodyId = (at: number) => `project-${at}`;

export function TabRow({ tabs, ends, at, column, isLast, onChoose, onClose, onUse, onSay, moving }: Props) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector(`[aria-selected="true"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [at]);

  return (
    <nav className="tabrow" aria-label="Open projects" style={{ gridColumn: column }} onFocusCapture={onUse} onPointerDownCapture={onUse}>
      <Tabs ref={list} isTop at={tabs.findIndex((tab) => tab.at === at)} count={tabs.length} onGo={(next) => onChoose(tabs[next]!.at)}>
        {tabs.map((tab) => {
          const mark = markOf(tab);
          const isOn = tab.at === at;
          return (
            <div key={tab.at} className="project-tab" role="presentation" data-on={isOn || undefined} title={tab.folder}>
              <OneTab
                id={tabId(tab.at)}
                shows={bodyId(tab.at)}
                isOn={isOn}
                onClick={() => onChoose(tab.at)}
                onPointerDown={(event) => moving.take(event, tab)}
                onContextMenu={(event) => moving.openMenu(event, tab)}
              >
                <span className="project-name">{titleOf(tab)}</span>
                {ends.has(tab.at) && <span className="tab-folder code">{ends.get(tab.at)}</span>}
                {mark && <small className={`tone-${mark.tone}`}>{mark.word}</small>}
              </OneTab>
              <Sign isLow words={["Close", titleOf(tab), ends.get(tab.at)].filter(Boolean).join(" ")} sign={theme.signs.close} onClick={() => onClose(tab)} />
            </div>
          );
        })}
      </Tabs>
      <Adder onSay={onSay} />
      {isLast && <LookMenu onSay={onSay} />}
    </nav>
  );
}

function Adder({ onSay }: { onSay: (said: string) => void }) {
  const [known, setKnown] = useState<Known[] | null>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const isOpen = known !== null;
  const close = () => setKnown(null);
  const fail = (error: Error) => {
    close();
    onSay(error.message);
  };
  const { offsetLeft = 0, offsetTop = 0, offsetHeight = 0 } = opener.current ?? {};
  return (
    <div className="adder">
      <Sign
        ref={opener}
        words="Open another project"
        sign={theme.signs.add}
        isOpen={isOpen}
        onClick={() => (isOpen ? close() : fetchKnown().then(setKnown, fail))}
      />
      {known && (
        <Popup title="Projects you opened before" x={offsetLeft} y={offsetTop + offsetHeight + 4} opener={opener.current!} onClose={close}>
          {known.map(({ id, name, folder }) => (
            <Item
              key={id}
              below={folder}
              onClick={() => {
                close();
                opener.current!.focus();
                openKnown(id).catch(fail);
              }}
            >
              {name}
            </Item>
          ))}
          {known.length === 0 && <p className="soft">None besides those that are open.</p>}
          <p className="soft">
            For any other folder, type <span className="code">cakrawala board FOLDER</span> in a
            terminal. It opens here as a tab.
          </p>
        </Popup>
      )}
    </div>
  );
}
