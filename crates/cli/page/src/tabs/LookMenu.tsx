// How the board looks, for all projects: the theme, and what is behind the cards. Each choice shows
// at once.

import { Lines } from "../parts/Choice.tsx";
import { Popup } from "../parts/Popup.tsx";
import { Sign } from "../parts/Button.tsx";
import { Swatches } from "../parts/Swatches.tsx";
import { useEffect, useRef, useState } from "../react.ts";
import { keepLooks } from "../server.ts";
import { theme } from "../theme.ts";
import { sideOf, themes, useLooks, wear, type Looks } from "../wear.ts";

/** A picker gives many colours on the way to the one that somebody wants. */
const PAUSE = 300;

const THEMES = [["dark", "Dark"], ["light", "Light"], ["computer", "Same as this computer"]] as const;

export function LookMenu({ onSay }: { onSay: (said: string) => void }) {
  const [isOpen, setOpen] = useState(false);
  const opener = useRef<HTMLButtonElement>(null);
  const looks = useLooks();
  const latest = useRef(onSay);
  latest.current = onSay;
  const kept = useRef(looks);
  useEffect(() => {
    if (looks === kept.current) return;
    const later = setTimeout(() => {
      kept.current = looks;
      keepLooks(looks).catch((error: Error) => latest.current(error.message));
    }, PAUSE);
    return () => clearTimeout(later);
  }, [looks]);

  const change = (part: Partial<Looks>) => wear({ ...looks, ...part });
  const side = sideOf(looks);
  const canvases = Object.entries(themes[side].canvases).map(([name, { back }]) => [name, back] as const);
  const { offsetLeft = 0, offsetTop = 0, offsetHeight = 0 } = opener.current ?? {};
  return (
    <div className="look-menu">
      <Sign ref={opener} words="How the board looks" sign={theme.signs.looks} isOpen={isOpen} onClick={() => setOpen(!isOpen)} />
      {isOpen && (
        <Popup title="Theme" x={offsetLeft} y={offsetTop + offsetHeight + 4} opener={opener.current!} onClose={() => setOpen(false)}>
          <Lines words="Theme" all={THEMES} value={looks.theme} onPick={(theme) => change({ theme })} />
          <hr />
          <h2>Background of the canvas</h2>
          <Swatches
            words="Background of the canvas"
            all={canvases}
            value={looks.canvas[side]}
            onPick={(canvas) => change({ canvas: { ...looks.canvas, [side]: canvas } })}
          />
        </Popup>
      )}
    </div>
  );
}
