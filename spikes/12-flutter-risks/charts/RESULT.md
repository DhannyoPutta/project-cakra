# Marks 7 and 8: a view of ours, and a chart with 100,000 points

31 December 2026, Windows 11 with an RTX 4060 and a screen of 180 Hz, Flutter 3.50.4. No package besides Flutter: the charts are our own Dart. The code is throwaway.

| Mark | Result |
| --- | --- |
| 7. A view from its file | **Pass** on Windows: every word, number, line and bar is the same |
| 8. The right point is named | **Pass** on Windows: 400 of 400 random places |
| 8. Moves and zooms at most 2 ms later than an empty window, the chart of this trial | **Fail**: it held in 3 of 5 runs, and in 2 it was up to 3.1 ms later |
| 8. The same with the chart that is in the app | **Pass** in 5 of 5 runs: at most 1.9 ms later |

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

### How fast it moves and zooms

Five runs on Windows on 31 December 2026 from 04:52 to 04:55, all of them counted. No game was open, which was checked before and during each run. Time between two frames in milliseconds, 95 of 100 are at most this. The screen shows a new one every 5.6 ms.

| Run | Empty window | Chart at rest | Move | Zoom | Zoom, very near | Point | At rest again | At most 2 ms later |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 6.7 | 6.8 | 7.0 | 7.0 | 6.7 | 6.8 | 6.8 | yes |
| 2 | 7.0 | 6.5 | 7.2 | 7.4 | 7.0 | 6.8 | 7.8 | yes |
| 3 | 7.0 | 10.2 | 9.6 | 9.1 | 10.1 | 9.6 | 9.8 | **no** |
| 4 | 7.1 | 8.0 | 9.8 | 9.3 | 10.2 | 9.5 | 8.6 | **no** |
| 5 | 6.6 | 6.9 | 6.5 | 6.6 | 6.4 | 8.2 | 6.4 | yes |

- The mark says nothing about how many runs have to hold, so all of them do. **It failed.** In runs 1, 2 and 5 the chart was at most 0.4 ms later than the empty window when it moved or zoomed. In runs 3 and 4 it was 2.1 to 3.1 ms later.
- No frame while it moved or zoomed took more than 16.3 ms. One took 43.6 ms, in run 1, while the pointer went over the points.
- The work of our own code was at most 2.2 ms for 95 of 100 frames. Flutter's painting step took 5.4 to 9.5 ms, against 0.2 to 0.3 ms in the empty window. It took about as long with the chart at rest, so moving adds little. Some of that step may be waiting for the graphics card, which was not looked at.
- Why two runs were slower is not known. Chrome, Spotify and others were open, and Linux on the same computer was building another program when run 5 had ended. When that began was not noted. The graphics card ran at its lowest speed before runs 4 and 5, one slow and one good. It was not looked at before the others.
- The window was outside of the screen, so that it disturbed nobody, and the empty window was measured there too. The mouse was simulated.

### The same with the chart of the app

The trial above paints all points again in each frame. The app (`app/lib/parts/chart/painting.dart`) paints them once into an image and then shows only that. `app/tool/speed.dart` measures the app's own `FigureView` on a card 620 wide, which is the widest one in the Views, and moves and zooms the card as the canvas does. The chart itself does not move: one chooses a part of it with a drag, and two presses show all again. That is in the table too.

Each movement was measured together with an empty window, once with the window first and once with the chart first in turn. Windows, 31 December 2026, 05:00 to 05:09. In milliseconds, 95 of 100 frames are at most this: empty window → chart.

100,000 points, made up:

| Run | Began | First | Rest | Move | Zoom | Pointer | A part, and all again | Slowest there |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 05:00 | empty | 6.8 → 7.0 | 6.8 → 6.6 | 6.6 → 7.2 | 6.5 → 7.4 | 6.9 → 7.1 | 107.6 |
| 2 | 05:02 | chart | 7.9 → 7.6 | 7.5 → 8.2 | 7.0 → 8.9 | 7.0 → 7.6 | 7.5 → 8.5 | 132.8 |
| 3 | 05:04 | empty | 6.6 → 7.0 | 7.5 → 7.2 | 7.3 → 7.6 | 7.0 → 7.6 | 7.3 → 8.1 | 132.1 |
| 4 | 05:05 | chart | 7.0 → 6.9 | 6.7 → 7.0 | 7.0 → 7.4 | 7.0 → 7.0 | 6.9 → 7.1 | 113.8 |
| 5 | 05:07 | empty | 7.0 → 7.9 | 7.2 → 7.4 | 7.2 → 7.7 | 7.3 → 8.3 | 7.1 → 8.6 | 142.0 |

20,000 points, the most that the core gives:

| Run | Began | First | Rest | Move | Zoom | Pointer | A part, and all again | Slowest there |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 05:01 | empty | 7.0 → 7.0 | 7.0 → 7.0 | 7.0 → 7.1 | 7.0 → 7.2 | 6.6 → 7.0 | 24.8 |
| 2 | 05:03 | chart | 7.0 → 7.8 | 7.0 → 7.0 | 7.0 → 6.9 | 6.7 → 7.2 | 6.8 → 7.1 | 26.7 |
| 3 | 05:04 | empty | 7.7 → 7.7 | 7.0 → 7.0 | 7.0 → 6.9 | 7.0 → 7.2 | 7.0 → 7.1 | 25.7 |
| 4 | 05:06 | chart | 6.6 → 6.6 | 7.0 → 6.9 | 6.8 → 7.0 | 7.0 → 7.1 | 6.8 → 7.1 | 31.1 |
| 5 | 05:08 | empty | 6.9 → 7.0 | 8.2 → 7.8 | 7.6 → 8.8 | 7.7 → 9.0 | 7.3 → 8.0 | 33.3 |

- **It passed in all runs, with both sizes.** The largest difference was 1.9 ms, for the zoom in run 2 with 100,000 points. Seven of the ten runs were never more than 1.0 ms later.
- Painting took at most 1.6 ms for 95 of 100 frames with 100,000 points, and 2.5 ms with 20,000. In the trial it was 5.4 to 9.5 ms.
- **Choosing a part stops the window for a moment**: one frame of 108 to 142 ms with 100,000 points, and of 25 to 33 ms with 20,000. All points get new places then. The mark does not see this, because it is 6 frames of about 350.
- The computer was not quite quiet: Orca, a sound mixer, Chrome, and builds by others on Windows and in Linux used up to about half a core each. The load of Linux was below 4 before each run. No game was open.
- This chart is smaller than that of the trial (about 560 × 160 instead of 1,384 × 876), so the two are not the same test. A card in a story can be wider than 620, which was not measured.
- The window was outside of the screen, and the mouse was simulated. A canvas at 200% shows the image of the points enlarged, so they are less sharp there, as on the page.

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
