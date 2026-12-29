// One of a few colours, each a small square, or an own one from the picker of the browser.

import "./swatches.css";
import { useId } from "../react.ts";

type Props = {
  /** What gets the colour. */
  words: string;
  /** The name of each and its colour. */
  all: readonly (readonly [string, string])[];
  /** One of the names, or an own colour as `#rrggbb`. */
  value: string;
  onPick: (value: string) => void;
};

export function Swatches({ words, all, value, onPick }: Props) {
  const group = useId();
  const chosen = all.find(([name]) => name === value);
  const [, first] = all[0]!;
  return (
    <div className="part-swatches" role="group" aria-label={words}>
      <span>
        {all.map(([name, colour]) => (
          <label key={name} title={name} style={{ background: colour }}>
            <input type="radio" name={group} aria-label={name} checked={name === value} onChange={() => onPick(name)} />
          </label>
        ))}
        <label title="Own colour" data-own={!chosen || undefined} style={chosen ? undefined : { backgroundColor: value }}>
          {/* It begins with the colour that shows now. */}
          <input type="color" aria-label="Own colour" value={chosen?.[1] ?? (value || first)} onChange={(event) => onPick(event.target.value)} />
        </label>
      </span>
      <small>{chosen ? value : `Own colour, ${value}`}</small>
    </div>
  );
}
