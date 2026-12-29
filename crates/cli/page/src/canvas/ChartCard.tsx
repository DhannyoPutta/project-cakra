// The card of a chart: its frame, its connection point and its place. What is on it comes from
// whoever uses the canvas.

import { memo, type ReactNode } from "../react.ts";
import { Point } from "./CardFace.tsx";
import { CHART_POINT, sizeOf, type Card, type Shape } from "./cards.ts";

type Props = {
  card: Card;
  x: number;
  y: number;
  /** What the wire to it carries. */
  shape?: Shape;
  isChosen: boolean;
  isHeld: boolean;
  /** A wire that is pulled cannot end here. */
  isClosed: boolean;
  children: ReactNode;
};

export const ChartCard = memo(function ChartCard({ card, x, y, shape, isChosen, isHeld, isClosed, children }: Props) {
  const { width, height } = sizeOf(card);
  return (
    <div
      className="chart-card"
      data-card={card.name}
      role="group"
      aria-label={`Chart ${card.kind}${isChosen ? ", chosen" : ""}`}
      tabIndex={0}
      data-chosen={isChosen || undefined}
      data-held={isHeld || undefined}
      data-closed={isClosed || undefined}
      style={isHeld ? { width, height, transform: `translate(${x}px, ${y}px)` } : { width, height, left: x, top: y }}
    >
      {children}
      {shape && (
        <svg className="points" aria-hidden="true"><Point port={{ shape }} x={0} y={CHART_POINT} /></svg>
      )}
    </div>
  );
});
