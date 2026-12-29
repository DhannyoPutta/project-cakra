// A card as one SVG file that needs nothing of this page: the same lines, colours and words, at the
// same places. Everything in it is made as an element or a text, so words of a project stay words.

const SVG = "http://www.w3.org/2000/svg";
/** What of the style of a shape makes how it looks. */
const LOOKS = [
  "fill", "fill-opacity", "stroke", "stroke-width", "stroke-opacity", "stroke-dasharray", "stroke-linecap", "stroke-linejoin", "opacity",
  "paint-order", "font-family", "font-size", "font-weight", "font-variant-numeric", "text-anchor", "rx", "stop-color", "stop-opacity",
];
/** Only there while somebody does something. */
const PASSING = ".part-tip, .part-over, .part-all, .part-menu, .more";
/** A colour that nobody sees. */
const CLEAR = /^rgba\(.*, 0\)$/;
/** Around everything, in pixels. */
const EDGE = 16;

type Spot = { left: number; top: number };

export function drawingOf(card: HTMLElement): { svg: string; width: number; height: number } {
  const { left, top, width, height } = card.getBoundingClientRect();
  const from = { left, top };
  const svg = make("svg", { width, height, viewBox: `0 0 ${width} ${height}` });
  svg.append(make("rect", { width, height, fill: getComputedStyle(card).backgroundColor }));
  const last = { bottom: 0 };
  for (const child of card.childNodes) add(svg, child, from, last);
  // The cards beside it can be higher, and the room for that is not needed here.
  const own = Math.ceil(Math.min(height, last.bottom + EDGE));
  svg.setAttribute("height", String(own));
  svg.setAttribute("viewBox", `0 0 ${width} ${own}`);
  return { svg: new XMLSerializer().serializeToString(svg), width, height: own };
}

function make(name: string, about: Record<string, string | number>): SVGElement {
  const one = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(about)) one.setAttribute(key, String(typeof value === "number" ? Math.round(value * 100) / 100 : value));
  return one;
}

function add(to: SVGElement, node: Node, from: Spot, last: { bottom: number }): void {
  if (node instanceof Text) return addWords(to, node, from, last);
  if (!(node instanceof Element) || node.matches(PASSING)) return;
  const style = getComputedStyle(node);
  if (style.display === "none" || style.visibility === "hidden") return;
  if (style.opacity !== "1") to.append((to = make("g", { opacity: style.opacity })));
  const { left, top, width, height, bottom } = node.getBoundingClientRect();
  const box = { x: left - from.left, y: top - from.top, width, height };
  if (node instanceof SVGSVGElement) {
    last.bottom = Math.max(last.bottom, bottom - from.top);
    const place = make("g", { transform: `translate(${box.x} ${box.y})` });
    for (const child of node.childNodes) place.append(...shapeOf(child));
    return to.append(place);
  }
  const picture = pixelsOf(node);
  if (picture) {
    last.bottom = Math.max(last.bottom, bottom - from.top);
    return to.append(make("image", { ...box, href: picture }));
  }
  const fill = style.backgroundImage.startsWith("linear-gradient(") ? gradient(to, style.backgroundImage) : style.backgroundColor;
  const [below, beside] = [style.borderBottomWidth, style.borderLeftWidth].map((wide) => parseFloat(wide) || 0) as [number, number];
  // Marked words have a box in each line that they are in.
  for (const { left, top, width, height } of node.getClientRects()) {
    const [x, y] = [left - from.left, top - from.top];
    const rx = Math.min(parseFloat(style.borderTopLeftRadius) || 0, width / 2, height / 2);
    if (width > 0 && height > 0 && !CLEAR.test(fill)) to.append(make("rect", { x, y, width, height, rx, fill }));
    if (below > 0 && beside > 0) {
      const [wide, high] = [width - below, height - below];
      to.append(make("rect", { x: x + below / 2, y: y + below / 2, width: wide, height: high, rx, fill: "none", stroke: style.borderBottomColor, "stroke-width": below }));
    } else if (below > 0) {
      to.append(make("rect", { x, y: y + height - below, width, height: below, fill: style.borderBottomColor }));
    }
  }
  const isScrolled = [style.overflowX, style.overflowY].some((way) => way === "auto" || way === "scroll");
  if (!isScrolled) {
    for (const child of node.childNodes) add(to, child, from, last);
    return;
  }
  // What one would have to scroll to is not in the picture.
  const seen = { x: box.x + node.clientLeft, y: box.y + node.clientTop, width: node.clientWidth, height: node.clientHeight };
  const inside = { bottom: 0 };
  const place = windowIn(to, seen);
  for (const child of node.childNodes) add(place, child, from, inside);
  last.bottom = Math.max(last.bottom, Math.min(inside.bottom, seen.y + seen.height));
}

/** A group in which nothing outside of the box can be seen. */
function windowIn(to: SVGElement, box: { x: number; y: number; width: number; height: number }): SVGElement {
  const id = `window-${(made += 1)}`;
  const [clip, place] = [make("clipPath", { id }), make("g", { "clip-path": `url(#${id})` })];
  clip.append(make("rect", box));
  to.append(clip, place);
  return place;
}

/** What the page drew point by point, or a picture of the project. */
function pixelsOf(node: Element): string | null {
  if (node instanceof HTMLCanvasElement) return node.toDataURL();
  if (!(node instanceof HTMLImageElement) || node.naturalWidth === 0) return null;
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [node.naturalWidth, node.naturalHeight];
  canvas.getContext("2d")!.drawImage(node, 0, 0);
  return canvas.toDataURL();
}

/** A shape with its look in itself, because the styles of the page do not come along. */
function shapeOf(node: Node): Node[] {
  if (node instanceof Text) return [document.createTextNode(clean(node.data))];
  if (!(node instanceof SVGElement)) return [];
  const style = getComputedStyle(node);
  if (style.display === "none") return [];
  const own = document.createElementNS(SVG, node.localName);
  for (const { name, value } of node.attributes) if (!/^(class|style|data-|aria-)/.test(name)) own.setAttribute(name, value);
  for (const name of LOOKS) {
    const value = style.getPropertyValue(name);
    if (value !== "" && value !== "auto" && value !== "normal") own.style.setProperty(name, value);
  }
  if (node instanceof SVGSVGElement) own.setAttribute("overflow", "hidden");
  own.append(...[...node.childNodes].flatMap(shapeOf));
  return [own];
}

/** Each line of a text where the page has it. */
function addWords(to: SVGElement, node: Text, from: Spot, last: { bottom: number }): void {
  const around = node.parentElement!;
  const style = getComputedStyle(around);
  const range = document.createRange();
  const lines: { words: string; x: number; top: number; bottom: number }[] = [];
  const size = parseFloat(style.fontSize);
  // Words that have no room end in `…`, which is not in the text.
  const isCut = style.textOverflow === "ellipsis" && around.scrollWidth > around.clientWidth;
  const end = isCut ? around.getBoundingClientRect().right - (parseFloat(style.paddingRight) || 0) - size * 0.9 : Infinity;
  let at = 0;
  for (const letter of node.data) {
    range.setStart(node, at);
    range.setEnd(node, (at += letter.length));
    const box = range.getClientRects()[0];
    const line = lines.at(-1);
    if (!box || box.width === 0) {
      // Where a line ends, a space has no room, but two words are still two.
      if (line && /\s/.test(letter) && !/\s$/.test(line.words)) line.words += " ";
      continue;
    }
    if (line && box.right > end) {
      line.words = `${line.words.trimEnd()}…`;
      break;
    }
    if (line && Math.abs(box.top - line.top) <= 2) line.words += letter;
    else lines.push({ words: letter, x: box.left, top: box.top, bottom: box.bottom });
  }
  for (const { words, x, top, bottom } of lines) {
    last.bottom = Math.max(last.bottom, bottom - from.top);
    const text = make("text", {
      x: x - from.left, y: (top + bottom) / 2 - from.top + size * 0.36, fill: style.color,
      "font-family": style.fontFamily, "font-size": size, "font-weight": style.fontWeight, "xml:space": "preserve",
      ...(style.textDecorationLine !== "none" && { "text-decoration": style.textDecorationLine }),
    });
    text.textContent = clean(words);
    to.append(text);
  }
}

/** Without signs that no such file may have. */
const clean = (words: string) => words.replace(/[^\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]/gu, "");

let made = 0;

/** From the left to the right, as the legend of amounts has it. */
function gradient(to: SVGElement, style: string): string {
  const colours = style.match(/rgba?\([^)]*\)|#[0-9a-f]+/gi) ?? [];
  const id = `ramp-${(made += 1)}`;
  const own = make("linearGradient", { id });
  own.append(...colours.map((colour, i) => make("stop", { offset: i / Math.max(1, colours.length - 1), "stop-color": colour })));
  to.append(own);
  return `url(#${id})`;
}
