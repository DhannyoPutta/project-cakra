// Where one tab can go, for whoever does not drag it.

import { Popup } from "../Popup.tsx";
import { Sign } from "../Sign.tsx";
import { theme } from "../theme.ts";
import type { Goal, Side, Tab } from "./areas.ts";

type Props = {
  tab: Tab;
  /** All that stand in its row. */
  tabs: Tab[];
  /** The rows of the other areas. */
  others: Tab[][];
  x: number;
  y: number;
  opener: HTMLElement;
  /** Whether everything is as it was at first. */
  isUsual: boolean;
  onMove: (goal: Goal) => void;
  onReset: () => void;
  onClose: () => void;
};

const SIDES: { side: Side; words: string; shape: string }[] = [
  { side: "left", words: "On the left", shape: theme.signs.toLeft },
  { side: "right", words: "On the right", shape: theme.signs.toRight },
  { side: "top", words: "Above", shape: theme.signs.toTop },
  { side: "bottom", words: "Below", shape: theme.signs.toBottom },
];

export function MoveMenu({ tab, tabs, others, isUsual, onMove, onReset, ...popup }: Props) {
  const rest = tabs.filter((other) => other !== tab);
  const nextTo = (what: Tab | "cards", words: string) => (
    <div className="next-to" role="group" aria-label={words}>
      <span>{words}</span>
      {SIDES.map(({ side, words, shape }) => (
        <Sign key={side} words={words} shape={shape} onClick={() => onMove({ beside: what, side })} />
      ))}
    </div>
  );
  return (
    <Popup title={`Move ${tab}`} {...popup}>
      {rest.length > 0 && nextTo(rest[0]!, `Next to ${rest.length === 1 ? rest[0] : "this area"}`)}
      {nextTo("cards", "Next to the cards")}
      {others.map((tabs) => (
        <button key={tabs[0]} type="button" onClick={() => onMove({ into: tabs[0]! })}>
          Together with {tabs.join(", ")}
        </button>
      ))}
      {!isUsual && (
        <div className="last">
          <button type="button" onClick={onReset}>
            Put everything back
          </button>
        </div>
      )}
    </Popup>
  );
}
