// One card. It is drawn again only if it moves or its content changes.
//
// Browsers sort everything that is clipped, moved or scaled by itself, in every frame. With
// 200 cards that took longer than all the rest. So a card clips only what is too long, its
// connection points are one drawing without a scale, the signs of its values are another, and
// only a held card has a transform.

import { memo, type CSSProperties } from "../react.ts";
import { theme } from "../theme.ts";
import { Press } from "../parts/Button.tsx";
import { KnobLine } from "../parts/Value.tsx";
import { isChanged, shownOf, type Turn } from "../knobs/knobs.ts";
import { Clock } from "./Clock.tsx";
import {
  changedWords, foldOf, foldWords, HAS_MISTAKE, hasRoom, heightOf, heightOfLook, isLong, isLongKnob, isLongValue, SIGN, signsOf, simpleOf, sizeOf, topOfKnobs, widthOfKnob,
  type Card, type Port,
} from "./cards.ts";
import type { Point as At } from "./grid.ts";

type Props = {
  card: Card;
  x: number;
  y: number;
  isChosen: boolean;
  isHeld: boolean;
  /** Whether the wire that is pulled cannot end here, or would end here now. */
  isClosed: boolean;
  isTarget: boolean;
  /** Whether a click would open its settings, or fold them. */
  isOverFold: boolean;
};

/** Half the side of the square of an icon. */
const HALF = 7;

export const CardFace = memo(function CardFace({ card, x, y, isChosen, isHeld, isClosed, isTarget, isOverFold }: Props) {
  drawn.cards += 1;
  const { width, height } = sizeOf(card);
  const { name, kind, grade, growth, work, inputs, results, look, foot, mark } = card;
  const fold = foldOf(card);
  const simple = simpleOf(card, theme.simple);
  const cut = (line: keyof typeof isLong, text: string, more = 0) =>
    isLong[line](text.length + more, width) ? "cut" : "";
  const ports = [
    ...inputs.map((port) => ({ port, side: "in", at: 0 })),
    ...results.map((port) => ({ port, side: "out", at: width })),
  ];
  return (
    <Press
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
      <span className="head" style={{ "--name": `${simple.name}px`, "--word": `${simple.word}px` } as CSSProperties}>
        <span className={`name ${cut("head", name, grade ? grade.word.length + 2 : 0)}`} data-long={simple.isLong || undefined}>
          {name}
        </span>
        {grade && <span className={`grade tone-${grade.tone}`} data-wrong={card.isWrong}>{grade.word}</span>}
        {/* Only far away, where the last line of the card does not show. */}
        {card.isWrong && <span className="has-mistake" aria-hidden="true">{HAS_MISTAKE}</span>}
      </span>
      {/* All that does not show far away. */}
      <span className="whole">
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
        {fold && (
          <span className="fold" data-over={isOverFold || undefined} style={fold}>
            <span>{foldWords(card.knobs)}</span>
            <span className="fold-changed">{changedWords(card.knobs.filter(isChanged).length)}</span>
          </span>
        )}
        {fold && card.isOpen && (
          <span className="knobs" aria-hidden="true" style={{ top: topOfKnobs(card) }}>
            <Knobs card={card} />
          </span>
        )}
        {card.knobs.length > 0 && (
          <svg className="knob-signs" aria-hidden="true">
            {signsOf(card).map(({ is, isChanged, x, y }) => (
              <path key={`${x} ${y}`} data-is={is} data-changed={isChanged || undefined} d={`M${x} ${y}${SMALLER[is]}`} />
            ))}
          </svg>
        )}
        {look && "value" in look && (
          <span
            className={`look ${isLongValue(look.value, width) ? "cut" : ""}`}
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
      </span>
    </Press>
  );
});

/** The signs as small as they are in a line. A path that is scaled by the browser is one more
 * thing that it sorts. */
const smaller = (sign: string) => sign.replace(/\d*\.?\d+/g, (length) => String((Number(length) * SIGN) / 16));
const SMALLER = {
  less: smaller(theme.signs.less),
  greater: smaller(theme.signs.greater),
  hide: smaller(theme.signs.hide),
  open: smaller(theme.signs.hide),
  folded: smaller(theme.signs.forward),
  tick: smaller(theme.signs.tick),
};

/** What can be changed about a step. Without `turn`, it is only a drawing. */
function Knobs({ card, turn, onMore }: { card: Card; turn?: Turn; onMore?: (name: string) => void }) {
  const { shown, more } = shownOf(card.knobs);
  const words = `${more} more`;
  return (
    <span className="lines">
      {shown.map((knob) => (
        <KnobLine
          key={knob.name}
          knob={knob}
          width={widthOfKnob(knob)}
          isLong={turn ? undefined : isLongKnob(card, knob)}
          turn={turn && ((value) => turn(card.name, knob.name, value))}
        />
      ))}
      {more > 0 && (onMore
        ? <Press className="more" onClick={() => onMore(card.name)}>{words}</Press>
        : <span className="more">{words}</span>)}
    </span>
  );
}

type KnobsOnTopProps = { card: Card; at: At; turn: Turn; onMore: (name: string) => void };

/** The real ones, exactly above those that the card shows. */
export const KnobsOnTop = memo(function KnobsOnTop({ card, at, turn, onMore }: KnobsOnTopProps) {
  return (
    <div
      className="knobs"
      data-knobs={card.name}
      role="group"
      aria-label={`Settings of ${card.name}`}
      style={{ left: at.x, top: at.y + topOfKnobs(card), width: sizeOf(card).width }}
    >
      <Knobs card={card} turn={turn} onMore={onMore} />
    </div>
  );
});

export function Point({ port, x, y }: { port: Pick<Port, "shape">; x: number; y: number }) {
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
