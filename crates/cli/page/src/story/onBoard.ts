// The layer with the beginnings of the stories on the board: what stands there, and whether
// it shows. Only this window of the browser knows that.

import { useMemo, useState } from "../react.ts";
import type { State, Step } from "../state.ts";
import { sourceOf, valueOf } from "../views/views.ts";
import { beginning } from "./draw.ts";
import { read } from "./read.ts";

/** The value of a result, if it is one and is there. */
export function wordsOf(name: string, steps: Step[]): string | null {
  const source = sourceOf(name, steps);
  const found = source && valueOf(source);
  return found && typeof found === "object" && "value" in found ? found.value : null;
}

/** The first words of each story, by the name of its step. */
export function beginningsOf(stories: State["stories"], steps: Step[]): ReadonlyMap<string, string> {
  const all = steps.flatMap(({ name }): [string, string][] => {
    const text = stories[name]?.text ?? "";
    const words = beginning(text, read(text), (name) => wordsOf(name, steps));
    return words === "" ? [] : [[name, words]];
  });
  return new Map(all);
}

/** Where a new load of the page finds it. */
const KEPT = "stories";

/** Whether the stories show on the board, in every project. */
export function useTelling(): [boolean, (isOn: boolean) => void] {
  const [isOn, setOn] = useState(() => sessionStorage.getItem(KEPT) === "on");
  return useMemo(
    () => [isOn, (isOn) => {
      setOn(isOn);
      sessionStorage.setItem(KEPT, isOn ? "on" : "off");
    }],
    [isOn],
  );
}
