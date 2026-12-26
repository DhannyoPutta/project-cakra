// Takes out of a page what could reach the network. It is a result, so a stranger can have
// written it, also with data in the address of something to load. The frame that shows it has
// no scripts and may load nothing, but browsers still follow hints such as `preconnect`,
// which no policy stops. So only elements stay that show something by themselves.

const HTML = `html head body title style
  p div span a br hr wbr h1 h2 h3 h4 h5 h6 header footer main nav section article aside address
  hgroup blockquote pre code kbd samp var b strong i em u s small sub sup mark abbr cite q dfn
  time data del ins bdi bdo ruby rt rp ul ol li dl dt dd figure figcaption img details summary
  table caption colgroup col thead tbody tfoot tr th td label meter progress`;

const DRAWING = `svg g defs symbol use path rect circle ellipse line polyline polygon text tspan
  textpath title desc clippath mask pattern marker lineargradient radialgradient stop filter
  fegaussianblur feoffset feblend fecolormatrix fecomposite feflood femerge femergenode
  switch style a`;

const setOf = (names: string) => new Set(names.split(/\s+/));
const KNOWN = new Map([
  ["http://www.w3.org/1999/xhtml", setOf(HTML)],
  ["http://www.w3.org/2000/svg", setOf(DRAWING)],
]);

/** All of these can hold an address, some of them several. */
const ADDRESSES = setOf(`action archive attributionsrc background cite classid codebase data formaction
  href imagesrcset longdesc manifest ping poster profile src srcdoc srcset usemap`);

/** An attribute can have almost any name, also one like the start of an element. */
const NAME = /^[a-z][a-z0-9:._-]*$/i;

/** A browser that reads ahead could take this for the start of an element, wherever it is. */
const START = /<(?=[a-z/!?])/gi;

/** The parts of styles in which an escape stands for the sign: texts and comments. Outside of
    them, older pages have the signs of a comment in HTML around their styles. */
const IN_STYLES = /"(?:\\[^]|[^"\\\n])*"|'(?:\\[^]|[^'\\\n])*'|\/\*[^]*?\*\/|<!--|-->|<(?=[a-z/!?])/gi;

/** Means the same, and nobody can take a part of it for an element. */
function cleanStyles(text: string): string {
  return text.replace(IN_STYLES, (part) => {
    if (part === "<") return "< ";
    return part === "<!--" || part === "-->" ? "" : part.replaceAll("<", "\\3c ");
  });
}

/** What is written can be read in another way than it was meant, so it is cleaned until it stays. */
export function cleanPage(text: string): string {
  for (let tries = 0; tries < 5; tries += 1) {
    const clean = cleanOnce(text);
    if (clean === text) return clean;
    text = clean;
  }
  throw new Error("This page is written in a way that cannot be shown safely");
}

function cleanOnce(text: string): string {
  // Nothing in such a document is loaded.
  const page = new DOMParser().parseFromString(text, "text/html");
  cleanIn(page.documentElement);
  return `<!doctype html>\n${page.documentElement.outerHTML}`;
}

function cleanIn(element: Element): void {
  for (const node of [...element.childNodes]) {
    if (node instanceof Element && KNOWN.get(node.namespaceURI ?? "")?.has(node.localName.toLowerCase())) {
      cleanIn(node);
    } else if (!(node instanceof Text)) {
      node.remove();
    }
  }
  const kind = element.localName.toLowerCase();
  if (kind === "style") element.textContent = cleanStyles(element.textContent ?? "");
  // Each reading drops one empty line there.
  if (kind === "pre" && element.firstChild instanceof Text) {
    element.firstChild.data = element.firstChild.data.replace(/^\n+/, "");
  }
  for (const attribute of [...element.attributes]) {
    const { name, value } = attribute;
    const what = attribute.localName.toLowerCase();
    const isPicture = kind === "img" && what === "src" && value.startsWith("data:image/");
    const isHere = isPicture || (what === "href" && value.startsWith("#"));
    if (!NAME.test(name) || what.startsWith("on") || (ADDRESSES.has(what) && !isHere)) {
      element.removeAttributeNode(attribute);
    } else if (isPicture) {
      attribute.value = value.replaceAll("<", "%3C");
    } else {
      attribute.value = what === "style" ? cleanStyles(value) : value.replace(START, "< ");
    }
  }
}
