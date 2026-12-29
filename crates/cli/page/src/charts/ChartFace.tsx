// What is on the card of a chart on the canvas. It draws itself again when its step has run, and
// starts nothing.

import "./charts.css";
import "../views/views.css";
import { useLayoutEffect, useRef } from "../react.ts";
import type { State } from "../state.ts";
import { useActs } from "../views/Acts.tsx";
import { ViewCard, Wrong } from "../views/ViewCard.tsx";
import { savesAs, showsOf, type View } from "../views/views.ts";
import { cardIn, idOf, isWrong } from "./charts.ts";

type Props = {
  chart: View;
  title: string;
  state: State;
  /** Its height is another one now, in pixels. */
  onHeight: (id: string, pixels: number) => void;
  /** Without these, one can only look at it, such as in an earlier run. */
  acts?: { onChange: (chart: View) => void; onDelete: (chart: View) => void; isSending: boolean } | undefined;
};

export function ChartFace({ chart, title, state, onHeight, acts: all }: Props) {
  // Nothing can be done with a file that nobody could read, or whose name is none of a chart.
  const acts = chart.version === "" ? undefined : all;
  const place = useRef<HTMLElement>(null);
  const id = idOf(chart.name);
  useLayoutEffect(() => {
    // Also with the canvas far away, this is its real size.
    const measure = () => onHeight(id, place.current!.offsetHeight);
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(place.current!);
    return () => watch.disconnect();
  }, [id, onHeight]);
  const card = cardIn(chart);
  const wrong = isWrong(card) ? card : null;
  const { more, below } = useActs({
    name: `the chart ${title}`,
    about: `${id} ${chart.version}`,
    onChange: wrong ? undefined : () => acts!.onChange(chart),
    onDelete: () => acts!.onDelete(chart),
    isSending: acts?.isSending ?? false,
    saves: wrong ? undefined : savesAs({ ...showsOf(chart.cards[0]!), title }),
  });
  return (
    <div className="views">
      <section ref={place} className="view-card" aria-label={title}>
        {wrong ? (
          <>
            <div className="title-line"><h3>{title}</h3>{acts && more}</div>
            <Wrong {...wrong} />
          </>
        ) : <ViewCard shows={{ ...chart.cards[0]!, title }} state={state} acts={acts && more} isSmall />}
        {acts && below && <div className="over">{below}</div>}
      </section>
    </div>
  );
}
