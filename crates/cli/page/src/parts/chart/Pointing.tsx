// Something where some places say more: when the pointer comes to one, or an arrow key goes there,
// a box beside it says so.

import { useLayoutEffect, useMemo, useRef, useState, type Pointed, type Pressed, type ReactNode } from "../../react.ts";
import { Tip } from "./Answering.tsx";
import type { Box, Told } from "./plot.ts";
import type { Key } from "./sheet.ts";

type Props = {
  /** Another one makes what was chosen before wrong. */
  of: object;
  /** What a screen reader says of all of it. */
  words: string;
  /** Every place, in the order of the arrow keys. Its element has it as `data-at`. */
  keys: () => Key[];
  tell: (key: Key) => Told | null;
  children: ReactNode;
};

export function Pointing({ of, words, keys: keysOf, tell, children }: Props) {
  const place = useRef<HTMLDivElement>(null);
  const [chosen, setChosen] = useState<{ key: Key; box: Box; wide: number } | null>(null);
  const forget = () => setChosen(null);
  useLayoutEffect(() => forget, [of]);
  const choose = (key: Key | undefined, isKeyboard: boolean) => {
    if (key === chosen?.key) return;
    const own = key && place.current!.querySelector(`[data-at="${key}"]`);
    if (!own) return forget();
    // Never while a pointer is there, because all would move away under it.
    if (isKeyboard) own.scrollIntoView({ block: "nearest", inline: "nearest" });
    const [all, { left, top, width, height }] = [place.current!.getBoundingClientRect(), own.getBoundingClientRect()];
    setChosen({ key, wide: all.width, box: { x: left - all.left, y: top - all.top, wide: width, high: height } });
  };
  const look = ({ target }: Pointed<HTMLDivElement>) => choose((target as Element).closest<HTMLElement>("[data-at]")?.dataset.at, false);
  const goOn = (event: Pressed) => {
    if (event.key === "Escape" && chosen) return forget();
    const keys = keysOf();
    const at = chosen ? keys.indexOf(chosen.key) : null;
    const last = keys.length - 1;
    const next = { ArrowLeft: (at ?? last + 1) - 1, ArrowRight: (at ?? -1) + 1, Home: 0, End: last }[event.key];
    if (next === undefined || last < 0) return;
    event.preventDefault();
    choose(keys[Math.max(0, Math.min(last, next))], true);
  };
  const told = useMemo(() => chosen && tell(chosen.key), [of, chosen]);
  return (
    <div ref={place} className="part-pointing" onPointerMove={look} onPointerDown={look} onPointerLeave={forget}>
      <div className="part-scroll" role="group" aria-label={words} tabIndex={0} onKeyDown={goOn} onBlur={forget} onScroll={forget}>
        {children}
      </div>
      <p className="unseen" role="status">{told && [told.head, ...told.rows.map(({ name, words }) => `${name} ${words}`)].join(", ")}</p>
      {chosen && told && (
        <>
          <span className="part-chosen" style={{ left: chosen.box.x, top: chosen.box.y, width: chosen.box.wide, height: chosen.box.high }} />
          <Tip told={told} at={{ x: chosen.box.x + chosen.box.wide / 2, y: chosen.box.y }} width={chosen.wide} />
        </>
      )}
    </div>
  );
}
