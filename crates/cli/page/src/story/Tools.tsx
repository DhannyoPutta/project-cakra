// The buttons above a story. Whoever knows the signs of Markdown needs none of them.

import type { Drawn } from "../code/codemirror.ts";
import { Popup } from "../Popup.tsx";
import { useRef, useState, type ReactNode } from "../react.ts";
import type { State, Step } from "../state.ts";
import { sourceOf, sourcesFor, valueOf } from "../views/views.ts";
import * as write from "./write.ts";

type Props = {
  state: State;
  onChange: (how: Parameters<Drawn["change"]>[0]) => void;
  onChart: () => void;
  onPictures: (files: File[]) => void;
};

const KINDS = "image/png,image/jpeg,image/gif,image/webp";

export function Tools({ state, onChange, onChart, onPictures }: Props) {
  const files = useRef<HTMLInputElement>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; opener: HTMLElement } | null>(null);
  const button = (words: ReactNode, title: string, act: () => void) => (
    <button type="button" title={title} aria-label={typeof words === "string" ? undefined : title} onClick={act}>{words}</button>
  );
  return (
    // The text keeps the cursor, so that one sees what a click is about.
    <div className="tools" role="toolbar" aria-label="Write" onMouseDown={(event) => menu ?? event.preventDefault()}>
      {button("Heading", "A heading. Another click makes it smaller", () => onChange(write.heading))}
      {button(<b>B</b>, "Bold (Ctrl-B)", () => onChange(write.bold))}
      {button(<i>I</i>, "Italic (Ctrl-I)", () => onChange(write.italic))}
      {button("List", "Dots in front of the lines", () => onChange(write.list))}
      {button("Link", "A link (Ctrl-K)", () => onChange(write.link))}
      {button("Equation", "An equation, written as in LaTeX", () => onChange(write.equation))}
      <button
        type="button"
        title="The newest value of a result"
        aria-expanded={menu !== null}
        onClick={({ currentTarget: opener }) => {
          const { offsetLeft: x, offsetTop, offsetHeight } = opener;
          setMenu(menu ? null : { x, y: offsetTop + offsetHeight + 4, opener });
        }}
      >
        Value
      </button>
      {button("Chart", "A chart, a table or a picture of your results", onChart)}
      {button("Picture", "A picture from this computer. You can also paste one", () => files.current!.click())}
      <input
        ref={files}
        type="file"
        accept={KINDS}
        multiple
        hidden
        onChange={({ target }) => {
          const all = [...(target.files ?? [])];
          // The same one can be chosen again.
          target.value = "";
          if (all.length > 0) onPictures(all);
        }}
      />
      {menu && (
        <Popup title="Which value?" {...menu} onClose={() => setMenu(null)}>
          <Values
            steps={state.steps ?? []}
            onPick={(name) => {
              setMenu(null);
              onChange(write.value(name));
            }}
          />
        </Popup>
      )}
    </div>
  );
}

function Values({ steps, onPick }: { steps: Step[]; onPick: (name: string) => void }) {
  const all = sourcesFor("value", steps).flatMap((name) => {
    const found = valueOf(sourceOf(name, steps)!);
    // A table is only one if it has a single value.
    if (typeof found === "object" && "why" in found) return [];
    return [{ name, value: found === "soon" ? "no result yet" : (found.value ?? "empty") }];
  });
  if (all.length === 0) return <p className="soft">No step gives a single value.</p>;
  return (
    <ul className="values">
      {all.map(({ name, value }) => (
        <li key={name}>
          <button type="button" onClick={() => onPick(name)}>
            <span className="code">{name}</span> <span className="soft">{value}</span>
          </button>
        </li>
      ))}
    </ul>
  );
}
