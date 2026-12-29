// A text with marked words, and images beside each other or with marked places and lines. The words and the
// images of a project are only shown: a text is never read as HTML, and an image is only a picture.

import "./marked.css";
import { useMemo, useState, type CSSProperties, type ReactNode } from "../../react.ts";
import { useFile } from "../../load.ts";
import { cssOf, inkOn, softOf } from "./colours.ts";
import type { Finish, Image, Images as Shown, MarkedText, Measured, Series } from "./figure.ts";
import { inOrder, keysOfImages, keysOfText, tagOf, tellImages, tellText } from "./marked.ts";
import { measuresOf } from "./measures.ts";
import { Pointing } from "./Pointing.tsx";
import { keyOf } from "./sheet.ts";
import { useWidth } from "./useWidth.ts";
import { valueWords } from "./words.ts";

/** In pixels. The same as for a long text. */
const HIGHEST = 420;

/** Gives one image of a result. `what` changes whenever it can be another one. */
export type AskImage = { what: string; load: (of: string, file: string | null, signal: AbortSignal) => Promise<Blob> };

export const Text = ({ text, title }: { text: MarkedText; title: string }) => (
  <WithNames series={text.kind === "" ? [] : text.series} legend={text.legend}>
    <Pointing of={text} words={`Text: ${title}`} keys={() => keysOfText(text)} tell={(key) => tellText(text, key)}>
      <p className="part-words">
        {text.pieces.map(({ text: words, mark }, i) => {
          if (!mark) return words;
          const { colour } = text.series[mark.series]!;
          return <mark key={i} data-at={keyOf(i)} style={{ background: softOf(colour), borderColor: cssOf(colour) }}>{words}</mark>;
        })}
      </p>
    </Pointing>
  </WithNames>
);

export function Images({ images: all, title, ask }: { images: Shown; title: string; ask: AskImage }) {
  // Marks need all the room there is.
  const isGrid = all.images.length > 1 || all.series.length === 0;
  return (
    <WithNames series={all.kind === "" ? [] : all.series} legend={all.legend} isLines={all.measure !== undefined}>
      <Pointing of={all} words={`${isGrid ? "Images" : "Image"}: ${title}`} keys={() => keysOfImages(all)} tell={(key) => tellImages(all, key)}>
        {isGrid ? (
          <ul className="part-grid">
            {all.images.map((one, i) => (
              <li key={i} data-at={keyOf(i)}>
                <Loaded of={all.of} image={one} ask={ask} />
                <p><span>{one.name}</span>{one.said.map(({ value }, j) => <span key={j} className="soft">{valueWords(value)}</span>)}</p>
              </li>
            ))}
          </ul>
        ) : all.images[0]!.lines ? <Measures all={all} image={all.images[0]!} lines={all.images[0]!.lines} ask={ask} /> : <Alone all={all} image={all.images[0]!} ask={ask} />}
      </Pointing>
    </WithNames>
  );
}

function Alone({ all, image, ask }: { all: Shown; image: Image; ask: AskImage }) {
  // Before the image is there, nobody knows how many pixels it has.
  const [size, setSize] = useState<{ wide: number; high: number } | null>(null);
  const whole = all.unit === "shares" ? { wide: 1, high: 1 } : size;
  return (
    <div className="part-alone" style={size ? { maxWidth: (HIGHEST * size.wide) / size.high } : undefined}>
      <Loaded of={all.of} image={image} ask={ask} onSize={(wide, high) => setSize({ wide, high })} />
      {size && whole && inOrder(image).map(({ place, at }) => {
        const { name, colour } = all.series[place.series]!;
        const share = (part: number, of: number) => `${(Math.max(0, Math.min(of, part)) / of) * 100}%`;
        const style: CSSProperties = {
          left: share(place.left, whole.wide), top: share(place.top, whole.high),
          right: share(whole.wide - place.right, whole.wide), bottom: share(whole.high - place.bottom, whole.high),
          borderColor: cssOf(colour),
        };
        // Its name has no room above it there.
        const isHigh = (place.top / whole.high) * size.high < size.high * 0.12;
        return (
          <span key={at} className="part-place" data-at={keyOf(0, at)} style={style}>
            {all.kind !== "" && <b data-inside={isHigh} title={name} style={{ background: cssOf(colour), color: inkOn(colour) }}>{tagOf(place, all.series)}</b>}
          </span>
        );
      })}
    </div>
  );
}

/** Lines over an image, each with its length. */
function Measures({ all, image, lines, ask }: { all: Shown; image: Image; lines: Measured[]; ask: AskImage }) {
  const [place, width] = useWidth();
  const [size, setSize] = useState<{ wide: number; high: number } | null>(null);
  const { all: drawn, bar } = useMemo(() => (size && width > 0 ? measuresOf(lines, all.measure, width, size) : { all: [], bar: null }), [lines, all.measure, width, size]);
  return (
    <div ref={place} className="part-alone" style={size ? { maxWidth: (HIGHEST * size.wide) / size.high } : undefined}>
      <Loaded of={all.of} image={image} ask={ask} onSize={(wide, high) => setSize({ wide, high })} />
      <svg className="part-measures" aria-hidden="true">
        {/* The longest one last, so that it lies on the others. */}
        {drawn.map(({ line, path }, at) => (
          <g key={at} data-at={keyOf(0, at)}>
            <path className="part-measure-rim" d={path} />
            <path className="part-measure" d={path} style={{ stroke: cssOf(all.series[line.series]!.colour) }} />
          </g>
        )).reverse()}
        {drawn.map(({ line, tag }, at) => tag && (
          <g key={at} data-at={keyOf(0, at)}>
            <rect className="part-measure-tag" x={tag.box.x} y={tag.box.y} width={tag.box.wide} height={tag.box.high} style={{ fill: cssOf(all.series[line.series]!.colour) }} />
            <text x={tag.box.x + tag.box.wide / 2} y={tag.box.y + tag.box.high / 2 + 4.5} textAnchor="middle" data-strong="true" style={{ fill: inkOn(all.series[line.series]!.colour) }}>{tag.words}</text>
          </g>
        ))}
        {bar && (
          <>
            <rect className="part-measure-bar" x={bar.box.x} y={bar.box.y} width={bar.box.wide} height={bar.box.high} />
            <text x={bar.box.x + bar.box.wide / 2} y={bar.box.y + 16} textAnchor="middle">{bar.words}</text>
            <line x1={bar.from} x2={bar.to} y1={bar.y} y2={bar.y} />
          </>
        )}
      </svg>
    </div>
  );
}

type LoadedProps = { of: string; image: Image; ask: AskImage; onSize?: (wide: number, high: number) => void };

function Loaded({ of, image: { file, name }, ask, onSize }: LoadedProps) {
  /** The address that was no image. The next one can be good again. */
  const [odd, setOdd] = useState<string | null>(null);
  const { address, problem } = useFile(JSON.stringify([of, file, ask.what]), (signal) => ask.load(of, file, signal));
  if (problem || (address && address === odd)) return <span className="part-no-image soft">{problem ?? "This is no image that the browser can show"}</span>;
  if (!address) return <span className="part-no-image" />;
  return (
    <img
      src={address}
      alt={name}
      draggable={false}
      onError={() => setOdd(address)}
      onLoad={({ currentTarget: { naturalWidth, naturalHeight } }) => onSize?.(naturalWidth, naturalHeight)}
    />
  );
}

/** What each colour is. */
function WithNames({ series, legend = "top", isLines = false, children }: { series: Series[]; legend?: Finish["legend"]; isLines?: boolean; children: ReactNode }) {
  return (
    <div className="part-with-legend" data-legend={legend}>
      {legend !== "none" && series.length > 0 && (
        <ul className="part-legend">
          {series.map(({ name, colour }, i) => <li key={i}><span><i data-is={isLines ? "line" : undefined} style={{ background: cssOf(colour) }} />{name}</span></li>)}
        </ul>
      )}
      <div className="part-chart">{children}</div>
    </div>
  );
}
