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

/** All of these can hold an address. */
const ADDRESSES = setOf(`action archive attributionsrc background cite classid codebase data formaction
  href imagesrcset longdesc manifest ping poster profile src srcdoc srcset usemap`);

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
  for (const { name, localName, value } of [...element.attributes]) {
    const isHere = value.startsWith("#") || (element.localName === "img" && value.startsWith("data:image/"));
    const isAddress = ADDRESSES.has(localName.toLowerCase());
    if (localName.toLowerCase().startsWith("on") || (isAddress && !isHere)) element.removeAttribute(name);
  }
}
