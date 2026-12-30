# Marks 7 and 8: a view of ours, and a chart with 100,000 points

31 December 2026, Windows 11 with an RTX 4060 and a screen of 180 Hz, Flutter 3.50.4. No package besides Flutter: the charts are our own Dart. The code is throwaway.

| Mark | Result |
| --- | --- |
| 7. A view from its file | **Pass** on Windows: every word, number, line and bar is the same |
| 8. The right point is named | **Pass** on Windows: 400 of 400 random places |
| 8. Moves and zooms at most 2 ms later than an empty window | **Not measured yet** |

## Mark 7

A copy of the café has `views/week.toml` in our real format (D43): a title, a value, a chart with two lines, a table and a text, and a second card with a bar chart. The Flutter program starts `cakrawala board` and gets everything through its door. `check/page.ts` opens the page of today in Edge and writes down every word with its place, every line and bar, and what the box beside the pointer says. `check/compare.py` compares that with the same list from Flutter.

- "Next week": 28 words and numbers, 49 texts at the pointer, the grid lines, and lines of 42 and 7 points are the same. The points are at most 0.2 pixels apart.
- "Coffee sells most": 12 words and numbers, 3 texts at the pointer and 3 bars are the same.
- The title is the same.
- With one number changed on purpose, the check reports it.

![Page and Flutter side by side](side-by-side.png)

The picture of the page ends below the table, because its panel is not higher. The lists cover the whole card.

What differs: the words "will be the busiest day" are 4.8 pixels to the side, all others at most 1.8. The cards are 538.5 pixels high, not 540. The number in the line under the chart is a little greyer. The buttons of the page (`···`, `+ Card`, `+ View`) were not built.

## Mark 8

The 100,000 points are made up (`check/points.py`, always the same ones) and come from a CSV file, **not through the door**: the core gives at most 20,000 points of a scatter plot and takes a sample above that. For the mark this makes no difference, for the app it does.

400 random places at random zooms were asked in the app on Windows. `check/places.py` works each one out again from the file alone, by looking at all 100,000 points. At 124 places a point is within 14 pixels, and the app named the right one with the right numbers. At 276 none is, and the app named none. With one name changed and one taken away on purpose, the check reports both.

The mouse was simulated. The grid lines were put behind the dots after this check, which changes no place.

## Should the core give finished shapes?

**Yes, as a second answer beside the figure of today, with names for colours, and not for very large clouds.**

What is there today, in `crates/cli/page/src/parts/chart`, 6,077 lines without styles:

| Part | Lines | Would another launcher write it again? |
| --- | --- | --- |
| From a figure to places, words and what the pointer finds | 4,778 | Yes, all of it |
| Drawing, and the controls around a chart | 907 | Yes, in its own way |
| The form of a figure, as types | 392 | Partly |

So about four of five lines are calculation, the same for every launcher, and `plot.ts` says of itself that it "knows nothing of the page". Here I wrote 330 lines in Dart (`chart.dart`, `words.dart`) for only 4 kinds of marks: lines, areas, bars and dots. The page has about 30, and mine has no styles, no hiding of a line, no zoom into a part and no zones. The drawing itself was 144 lines.

The result of `plot.ts` is already almost the answer that the core would give: shapes, words with places, and what the pointer finds. Moving it means writing about 4,800 lines once in Rust, and not once for each launcher. A mistake in a chart is then also fixed once.

What makes it hard, from the easiest to the hardest:

1. **Colours.** Shapes hold names already (`blue`), but also mixed colours for amounts, and those depend on light or dark. The core has to know the theme, or give a share between two names. Widths and dashes of lines are in the style file of the page and have to come along.
2. **Pictures of lines.** Today they are texts in the form of SVG. Every launcher then needs a small reader for them, or the core gives plain lists of points.
3. **Text widths.** 29 of the files ask how wide words are, to choose margins and ticks and to cut long words. But all of them go through one function of 10 lines, for one font in one size. Either the launcher sends the width of each letter once, or we ship one font with a free licence and the core reads the widths from it. The second is simpler, and gives the same chart on every computer.
4. **Pointing.** A question to the core for each movement of the mouse is possible on the same computer, but gives work and delay for nothing. Better: the core sends the areas and their words, and the launcher looks for the nearest. In `plot.ts` some of these are functions (is it inside, how far is it), which cannot be sent. They have to become shapes.
5. **Size, hidden lines and zoom.** Each new width needs a new answer. While a window is pulled wider, the launcher can stretch the old one for a moment.
6. **Large clouds** stay points. 100,000 dots as shapes with words would be many times the data. The launcher needs its own search for the nearest, here about 40 lines.

The figure of today stays, for launchers that want to draw in their own way. The best first step is one kind of chart, compared with `plot.ts` by the tests that exist, before all are moved.

Two things belong into the core in any case, because every launcher needs them even for its own drawing:

- **Joining the layers of a card** with `draw` (`views/layers.ts`, 78 lines). The core gives the numbers of each layer, and the page makes the one chart.
- **Writing numbers and dates** (`words.dart`, 145 lines). A browser rounds and sets commas by itself. Dart does not, and rounding 1.005 the same way is easy to get wrong.

## What a launcher has to know and is written nowhere

- The values of results come a little later than the first state. One has to ask again until they are there.
- `/figure` wants `{"show": {"part", "settings"}, "past": null}`, `/allow` wants `{"id"}`, `/run` wants `{}`.
- A project can have one board only. If a launcher crashes and leaves its board running, the next start fails with "the board ended".

## Not tested

Linux and a Mac, the light theme, other kinds of charts, the styles of a chart, hiding a line, and a real mouse.
