// Styles that a package makes while the page runs.

/** The page may only use its own styles, so the browser ignores the ones that a package adds
 * to `place`. This puts the same text where a script may put it. */
export function mirror(place: HTMLElement) {
  // These are the page's own.
  const own = new Set(place.querySelectorAll("style"));
  const known = new Map<HTMLStyleElement, { sheet: CSSStyleSheet; text: string }>();
  const drop = (gone: CSSStyleSheet) => {
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((sheet) => sheet !== gone);
  };
  const look = () => {
    const now = new Set([...place.querySelectorAll("style")].filter((one) => !own.has(one)));
    for (const [element, { sheet }] of known) {
      if (now.has(element)) continue;
      drop(sheet);
      known.delete(element);
    }
    for (const element of now) {
      let one = known.get(element);
      if (!one) {
        one = { sheet: new CSSStyleSheet(), text: "" };
        known.set(element, one);
        document.adoptedStyleSheets = [...document.adoptedStyleSheets, one.sheet];
      }
      const text = element.textContent;
      if (one.text === text) continue;
      one.text = text;
      one.sheet.replaceSync(text);
    }
  };
  const observer = new MutationObserver(look);
  observer.observe(place, { childList: true, subtree: true, characterData: true });
  return {
    end() {
      observer.disconnect();
      for (const { sheet } of known.values()) drop(sheet);
    },
  };
}
