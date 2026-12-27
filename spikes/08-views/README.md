# OpenUI and json-render on the same screen
Written on 27 December 2026, before anything ran.

The screen, from the café with real results: a heading, two single values, a line chart of cups by day, a table of 5 rows, one sentence. All five parts are our own components.

A library passes if:
1. Our components work unchanged in both, and do not import the library.
2. An unknown component, a wrong property, HTML in a text and a `javascript:` address do nothing worse than show a message. No code from the file runs.
3. It works under the rules of our page: no `eval`, no inline script or style element, nothing from the network. No request leaves the page.
4. It adds at most 60 kB to the page, compressed.
5. A person can read and change the file by hand, and git shows a change of one property as one line.
6. A mistake names its line or place.

Compared with a third way: our own small reader for a TOML or JSON file, without a package.
Not tested: how well an AI writes either format. That needs a paid model and the owner's yes.

## Result
Run on 27 December 2026 in Chrome and Firefox on Linux: json-render 0.24.0, OpenUI (`react-lang`) 1.4.2.

| | Our own reader | json-render | OpenUI |
|---|---|---|---|
| 1. Our components unchanged | yes | yes | yes |
| 2. Wrong and hostile files | no harm | no harm | no harm |
| 3. Rules of our page, no requests | yes | yes | yes |
| 4. At most 60 kB more, compressed | **0.7 kB** | 115 kB, **missed** | 129 kB, **missed** |
| 5. Can be read, one property is one line | yes, 29 lines | yes, 64 lines | **missed**: `Line("daily", "date", "cups", "blue")` has no names, and a part is one line |
| 6. A mistake names its place | the line | the part and the property | the part and the property |

- With a result that does not exist, both libraries still show the other parts. The trial of our own reader showed nothing at all, so ours needs a fence around each part.
- json-render also passes on a wrong property and only reports it.
- When it is installed, OpenUI sends its maker a report without a name, unless that is turned off (its own README says so). From the page nothing is sent. It was installed here without its scripts.
- Not tested: how well an AI writes either format, Safari, and views that change while they are read.
- The libraries were built from the files here with esbuild. `parts.tsx` has made-up numbers.
