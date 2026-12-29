// The card of a chart: its frame, its connection point and its place. What is on it comes from
// whoever uses the canvas.

import { memo, type CSSProperties, type ReactNode } from "../react.ts";
import { Point } from "./CardFace.tsx";
import { theme } from "../theme.ts";
import { CHART_POINT, simpleOf, sizeOf, type Card, type Shape } from "./cards.ts";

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
  const { name: size, isLong } = simpleOf(card, theme.simple);
  const place = isHeld ? { transform: `translate(${x}px, ${y}px)` } : { left: x, top: y };
  const letters = { "--name": `${size}px`, "--word": `${theme.simple.word}px` } as CSSProperties;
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
      data-title={card.kind}
      data-long={isLong || undefined}
      style={{ width, height, ...place, ...letters }}
    >
      {children}
      {shape && (
        <svg className="points" aria-hidden="true"><Point port={{ shape }} x={0} y={CHART_POINT} /></svg>
      )}
    </div>
  );
});
