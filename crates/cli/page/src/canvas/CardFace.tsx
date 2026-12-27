// One card. It is drawn again only if it moves or its content changes.
//
// Browsers sort everything that is clipped, moved or scaled by itself, in every frame. With
// 200 cards that took longer than all the rest. So a card clips only what is too long, its
// connection points are one drawing without a scale, and only a held card has a transform.

import { memo } from "../react.ts";
import { theme } from "../theme.ts";
import { Clock } from "./Clock.tsx";
import { hasRoom, heightOf, heightOfLook, isLong, sizeOf, type Card, type Port } from "./cards.ts";

type Props = {
  card: Card;
  x: number;
  y: number;
  isChosen: boolean;
  isHeld: boolean;
  /** Whether the wire that is pulled cannot end here, or would end here now. */
  isClosed: boolean;
  isTarget: boolean;
};

/** Half the side of the square of an icon. */
const HALF = 7;

export const CardFace = memo(function CardFace({ card, x, y, isChosen, isHeld, isClosed, isTarget }: Props) {
  drawn.cards += 1;
  const { width, height } = sizeOf(card);
  const { name, kind, grade, growth, work, inputs, results, look, foot, mark } = card;
  const cut = (line: keyof typeof isLong, text: string, more = 0) =>
    isLong[line](text.length + more, width) ? "cut" : "";
  const ports = [
    ...inputs.map((port) => ({ port, side: "in", at: 0 })),
    ...results.map((port) => ({ port, side: "out", at: width })),
  ];
  return (
    <button
      type="button"
      className="card"
      data-card={name}
      data-held={isHeld || undefined}
      data-closed={isClosed || undefined}
      data-target={isTarget || undefined}
      data-failed={foot.tone === "extreme" || undefined}
      aria-pressed={isChosen}
      style={
        isHeld
          ? { width, height, transform: `translate(${x}px, ${y}px)` }
          : { width, height, left: x, top: y }
      }
    >
      {mark && <span className="mark tone-note"><span className="cut">{mark}</span></span>}
      <span className="head">
        <span className={`name ${cut("head", name, grade ? grade.word.length + 2 : 0)}`}>
          {name}
        </span>
        {grade && <span className={`grade tone-${grade.tone}`}>{grade.word}</span>}
      </span>
      <span className="kind">
        <span className={cut("kind", kind, growth ? growth.length + 2 : 0)}>{kind}</span>
        {growth && <span className="growth">{growth}</span>}
      </span>
      {ports.map(({ port, side }, index) => (
        <span key={side + port.name} className={`port ${side}`} style={{ top: heightOf(index) }}>
          <span className={cut("point", port.name)}>{port.name}</span>
        </span>
      ))}
      <svg className="points" aria-hidden="true">
        {ports.map(({ port, side, at }, index) => (
          <Point key={side + port.name} port={port} x={at} y={heightOf(index)} />
        ))}
      </svg>
      {look && "value" in look && (
        <span
          className={`look ${cut("head", look.value, look.value.length)}`}
          data-old={look.isOld || undefined}
        >
          {look.value}
        </span>
      )}
      {look && "picture" in look && (
        <span
          className="look picture"
          data-old={look.isOld || undefined}
          style={{ height: heightOfLook(look) - 6 }}
        >
          {look.picture !== null && <img src={look.picture} alt="" draggable={false} />}
        </span>
      )}
      <span className="foot">
        <span className={cut("kind", foot.text, 2)}>
          {foot.mark && <span className={`tone-${foot.tone}`}>{foot.mark} </span>}
          <span className={foot.mark || !foot.tone ? "" : `tone-${foot.tone}`}>
            {foot.seconds === undefined ? (
              foot.text
            ) : (
              <Clock seconds={foot.seconds} text={foot.text} />
            )}
          </span>
        </span>
        {work && hasRoom(card) && (
          <span className={work.isGuess ? "tone-note" : ""}>{work.text}</span>
        )}
      </span>
    </button>
  );
});

function Point({ port, x, y }: { port: Port; x: number; y: number }) {
  const { solid, line } = theme.icons[port.shape];
  const start = `M${x - HALF} ${y - HALF}`;
  return (
    <g>
      <path className="solid" d={start + solid} />
      {line && <path className="line" d={start + line} />}
    </g>
  );
}

/** How often something was drawn, for the tests. */
export const drawn = { cards: 0, wires: 0 };
