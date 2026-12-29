// One of many: a field that opens a list. The keyboard works as in the lists of the browser, but
// the open list looks like the rest of the page.

import "./list.css";
import { useId, useLayoutEffect, useRef, useState, type Pressed } from "../react.ts";
import { theme } from "../theme.ts";
import { useAway } from "./away.ts";
import { Shape } from "./Button.tsx";
import { lineWith, nextLine, putBeside, TOGETHER } from "./pick.ts";

export type Choice = {
  value: string;
  /** Without them, the value itself shows. */
  words?: string;
  /** Shows it in front of the words. Any colour of the theme. */
  colour?: string;
  /** It only says something, and cannot be chosen. */
  isOff?: boolean;
};

type Props = {
  /** What is chosen here. */
  words: string;
  value: string;
  all: readonly Choice[];
  onPick: (value: string) => void;
  /** Stands there while nothing of the list is chosen. */
  hint?: string;
  /** `text` looks like a button among words, for one that adds something. `bare` is only the words
   * and the sign, for one that stands in something with an edge already. */
  kind?: "field" | "text" | "bare";
  /** Names or pieces of code. */
  isCode?: boolean;
  isLow?: boolean;
  isOff?: boolean;
  /** Only for where it stands and how wide it is. */
  className?: string;
};

export function List({ words, value, all, onPick, hint, kind = "field", isCode, isLow, isOff, className = "" }: Props) {
  const id = useId();
  const opener = useRef<HTMLButtonElement>(null);
  /** The line under the pointer or the keys, while it is open. */
  const [at, setAt] = useState<number | null>(null);
  const typed = useRef({ letters: "", when: 0 });
  const chosen = all.findIndex((one) => one.value === value && !one.isOff);
  const isOpen = at !== null;
  const open = () => {
    if (isOff || all.length === 0) return;
    // Not every click brings the keyboard along, and without it nothing would close the list.
    opener.current!.focus();
    setAt(Math.max(0, chosen));
  };
  const close = () => setAt(null);
  const take = (line: number) => {
    const one = all[line];
    if (one?.isOff) return;
    close();
    if (one && one.value !== value) onPick(one.value);
  };
  /** What fits to the letters so far, from the line that is chosen now. */
  const jump = (letter: string, now: number) => {
    const { letters, when } = typed.current;
    typed.current = { letters: now - when < TOGETHER ? letters + letter : letter, when: now };
    const line = lineWith(typed.current.letters, all.map(wordsOf), at ?? chosen);
    if (line !== null) isOpen ? setAt(line) : take(line);
  };
  const press = (event: Pressed) => {
    if (event.ctrlKey || event.metaKey || (event.altKey && !event.key.startsWith("Arrow"))) return;
    const { key } = event;
    const isTyping = key === " " && event.timeStamp - typed.current.when < TOGETHER;
    if (isOpen) {
      const next = nextLine(key, at, all.length);
      if (next !== null) setAt(next);
      else if (key === "Enter" || (key === " " && !isTyping)) take(at);
      else if (key === "Escape") {
        close();
        // It closes the list, and not also what the list stands in.
        event.stopPropagation();
      } else if (key === "Tab") return close();
      else if (key.length === 1) jump(key, event.timeStamp);
      else return;
    } else if (["ArrowDown", "ArrowUp", "Enter"].includes(key) || (key === " " && !isTyping)) open();
    else if (key.length === 1) jump(key, event.timeStamp);
    else return;
    event.preventDefault();
  };
  const shown = all[chosen];
  return (
    <>
      <button
        ref={opener}
        type="button"
        className={`part-list ${isCode ? "code" : ""} ${className}`}
        role="combobox"
        aria-label={words}
        aria-haspopup="listbox"
        aria-expanded={isOpen}
        aria-controls={isOpen ? id : undefined}
        aria-activedescendant={isOpen ? `${id}${at}` : undefined}
        aria-disabled={isOff || undefined}
        data-kind={kind}
        data-low={isLow || undefined}
        data-value={value}
        onClick={() => (isOpen ? close() : open())}
        onKeyDown={press}
        onBlur={close}
      >
        {shown?.colour && <i style={{ background: shown.colour }} />}
        <span>{shown ? wordsOf(shown) : (hint ?? value)}</span>
        {kind !== "text" && <Shape of={theme.signs.hide} />}
      </button>
      {isOpen && (
        <Lines id={id} words={words} all={all} at={at} chosen={chosen} isCode={isCode} opener={opener.current!} onPoint={setAt} onTake={take} onClose={close} />
      )}
    </>
  );
}

const wordsOf = ({ value, words }: Choice) => words ?? value;

type LinesProps = {
  id: string;
  words: string;
  all: readonly Choice[];
  at: number;
  chosen: number;
  isCode: boolean | undefined;
  opener: HTMLElement;
  onPoint: (line: number) => void;
  onTake: (line: number) => void;
  onClose: () => void;
};

/** Lies above everything, so that no area cuts it off. */
function Lines({ id, words, all, at, chosen, isCode, opener, onPoint, onTake, onClose }: LinesProps) {
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const list = place.current!;
    list.showPopover();
    const around = opener.getBoundingClientRect();
    list.style.minWidth = `${around.width}px`;
    const { left, top, most } = putBeside(
      around,
      { width: list.offsetWidth, height: list.offsetHeight },
      { width: document.documentElement.clientWidth, height: window.innerHeight },
    );
    Object.assign(list.style, { left: `${left}px`, top: `${top}px`, maxHeight: `${most}px` });
  }, []);
  useLayoutEffect(() => {
    place.current!.children[at]?.scrollIntoView({ block: "nearest" });
  }, [at]);
  // It does not follow what opened it.
  useAway(place, opener, onClose);
  return (
    <div ref={place} id={id} className={`part-lines ${isCode ? "code" : ""}`} popover="manual" role="listbox" aria-label={words}>
      {all.map((one, line) => (
        <div
          key={one.value}
          id={`${id}${line}`}
          role="option"
          aria-selected={line === chosen}
          aria-disabled={one.isOff || undefined}
          data-at={line === at || undefined}
          data-value={one.value}
          title={wordsOf(one)}
          // What opened it keeps the keyboard.
          onPointerDown={(event) => event.preventDefault()}
          onPointerMove={() => line !== at && onPoint(line)}
          onClick={() => onTake(line)}
        >
          {line === chosen ? <Shape of={theme.signs.tick} /> : <span className="part-gap" />}
          {one.colour && <i style={{ background: one.colour }} />}
          <span>{wordsOf(one)}</span>
        </div>
      ))}
    </div>
  );
}
