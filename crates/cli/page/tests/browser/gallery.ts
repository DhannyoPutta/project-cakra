// One card for each ready-made part, with data where the answers are known.

import { crc32, deflateSync } from "node:zlib";

/** What must be shown as it is. As HTML, it would set `window.isHtml` and be an element. */
export const HOSTILE = `<img src="x" onerror="window.isHtml = 1"><from-project>bold</from-project>`;

const COMMENT = `The flat white at the harbour was great, but somebody wrote ${HOSTILE} on my cup. Next time I take a tea.`;

/** A table of the project, as rows of words. */
const table = (names: string, rows: (string | number)[][]) => `${names}\n${rows.map((row) => row.map(quoted).join()).join("\n")}\n`;
const quoted = (cell: string | number) => (typeof cell === "string" ? `"${cell.replaceAll('"', '""')}"` : cell);
const times = <T,>(many: number, one: T): T[] => Array.from({ length: many }, () => one);

export type Example = {
  title: string;
  show: string;
  /** What somebody wrote below the title. */
  note?: string;
  /** The look, as lines below `[card.style]`. */
  style?: string;
  about?: string;
  now?: string;
  /** What the colours are. */
  legend?: string;
  /** All of a card with one large number. */
  says?: string;
  /** All cells of a table, with a line for each row. */
  table?: string;
  /** Where the pointer goes, as a part of how wide and how high the chart is, and what the box says. */
  points?: [across: number, down: number, says: string][];
};

export const EXAMPLES: Example[] = [
  {
    title: "Number with change",
    show: `{ part = "number_with_change", from = "weeks", across = "week", of = "cups" }`,
    says: "108 cups, 12 January 2026▲ 8% more than 5 January 2026",
  },
  {
    title: "Number with a small line",
    show: `{ part = "number_with_sparkline", from = "sales", across = "day", of = "cups", take = "sum" }`,
    says: "12 cups, 3 January 2026",
    points: [[0.5, 0.5, "2 January 2026cups20"]],
  },
  {
    title: "Progress",
    show: `{ part = "progress_bar", from = "sales", of = "cups", goal = 84 }`,
    says: "50% of 84 cups",
    points: [[0.2, 0.5, "cupsReached42 of 84Share of goal50%"]],
  },
  {
    title: "Bars beside each other",
    show: `{ part = "bar_chart", from = "sales", across = "day", by = "drink", of = "cups" }`,
    about: "cups by day and drink",
    now: `3 JanuaryCoffee 9${HOSTILE} 3`,
    points: [[0.05, 0.5, `1 January 2026Coffee6${HOSTILE}4`]],
  },
  {
    title: "Shares",
    show: `{ part = "bar_chart", from = "sales", across = "day", by = "drink", of = "cups", groups = "shares" }`,
    about: "cups by day and drink",
    now: `3 JanuaryCoffee 9 of 12 (75%)${HOSTILE} 3 of 12 (25%)`,
    points: [[0.05, 0.2, `${HOSTILE}, 1 January 2026cups4 of 10Share of 1 January40%`], [0.05, 0.75, "Coffee, 1 January 2026cups6 of 10Share of 1 January60%"]],
  },
  {
    title: "Stacked",
    show: `{ part = "bar_chart", from = "sales", across = "day", by = "drink", of = "cups", groups = "stacked" }`,
    about: "cups by day and drink",
    now: `3 JanuaryCoffee 9${HOSTILE} 3All 12`,
    // Above all of them, the nearest one counts.
    points: [[0.05, 0.1, `${HOSTILE}, 1 January 2026cups4 of 10Share of 1 January40%`], [0.05, 0.8, "Coffee, 1 January 2026cups6 of 10Share of 1 January60%"]],
  },
  {
    title: "Averages",
    show: `{ part = "bar_chart", from = "visits", by = "guests", of = "minutes", take = "average" }`,
    note: "Rain keeps people away, but not on Saturdays, when they come early and stay for longer than usual.",
    now: "3average minutes 6.17Rows 3",
    points: [[0.05, 0.5, "1average minutes0.75Rows4"]],
  },
  {
    title: "Ranking",
    show: `{ part = "horizontal_bar_chart", from = "sales", by = "drink", of = "cups" }`,
    about: "cups by drink",
    now: "Coffeecups 27 of 42 (64.3%)",
    points: [[0.5, 0.75, `${HOSTILE}cups15 of 42Share of all35.7%`]],
  },
  {
    title: "Line with an event",
    show: `{ part = "line_chart", from = "sales", across = "day", of = "cups", take = "sum", with = "events", event = "what" }`,
    about: "cups",
    now: "3 Januarycups 12",
    points: [
      [0.05, 0.5, "1 January 2026cups10"],
      [0.45, 0.5, `2 January 2026cups20Event${HOSTILE}`],
    ],
  },
  {
    title: "Box plot",
    show: `{ part = "box_plot", from = "visits", of = "minutes", by = "guests" }`,
    about: "minutes by guests, the box holds the middle half",
    now: "3Median 5.5Middle half 5.25 to 6.75",
    points: [[0.05, 0.5, "1Median0.75Middle half0.375 to 1.13Rows4"]],
  },
  {
    title: "Points with a trend",
    show: `{ part = "scatter_plot", from = "visits", across = "minutes", of = "guests", trend = true }`,
    about: "guests by minutes, 10 points",
    now: "guests for each 1 more minutes 0.321",
    points: [[0.86, 0.32, "minutes 8guests3"]],
  },
  {
    // The drink is not in the chart. It comes when the pointer rests, and stays a text.
    title: "What else a point has",
    show: `{ part = "scatter_plot", from = "sales", across = "day", of = "cups" }`,
    about: "cups by day, 6 points",
    points: [[0.869, 0.704, `3 January 2026cups3drink${HOSTILE}`], [0.439, 0.222, "2 January 2026cups12drinkCoffee"]],
  },
  {
    title: "Bubbles",
    show: `{ part = "bubble_chart", from = "sales", across = "day", of = "cups", size = "cups", name = "drink" }`,
    about: "cups by day, larger for more cups",
    now: "Coffeeday 2 January 2026cups 12cups 12",
    points: [[0.44, 0.222, "Coffeeday2 January 2026cups12cups12"], [0.819, 0.704, `${HOSTILE}day3 January 2026cups3cups3`]],
  },
  {
    title: "Very many points",
    show: `{ part = "hexbin_plot", from = "visits", across = "minutes", of = "guests" }`,
    about: "guests by minutes, 10 rows, a stronger colour for more",
    now: "Mostminutes 8guests 3Rows 1",
    points: [[0.853, 0.095, "minutes 8guests3Rows1 of 10Share of all10%"]],
  },
  {
    title: "Heatmap",
    show: `{ part = "heatmap", from = "sales", across = "day", by = "drink", of = "cups" }`,
    about: "cups by drink and day",
    now: "Most Coffee, 2026-01-02cups 12",
    points: [[0.97, 0.5, `${HOSTILE}, 2026-01-03cups3`]],
  },
  {
    title: "Dots",
    show: `{ part = "lollipop_chart", from = "sales", by = "drink", of = "cups" }`,
    about: "cups by drink",
    now: "Coffeecups 27 of 42 (64.3%)",
    points: [[0.5, 0.75, `${HOSTILE}cups15 of 42Share of all35.7%`]],
  },
  {
    title: "Before and after",
    show: `{ part = "dumbbell_chart", from = "shops", by = "shop", before = "old_menu", after = "new_menu" }`,
    about: "old_menu and new_menu by shop",
    legend: "BeforeAfter",
    now: "Centre 20 to 30More 10In percent 50%",
    points: [[0.5, 0.15, "CentreBefore20After30More10In percent50%"], [0.5, 0.5, `${HOSTILE}Before25After18Less7In percent28%`]],
  },
  {
    title: "Waterfall",
    show: `{ part = "waterfall_chart", from = "money", by = "what", of = "amount", whole = "is_whole" }`,
    about: "amount by what",
    legend: "MoreLessWhole",
    now: "Endamount 110More than Start 10In percent 10%",
    points: [[0.3, 0.5, "CoffeeMore40Comes to140"], [0.55, 0.5, `${HOSTILE}Less30Comes to110`], [0.8, 0.5, "Endamount110"]],
  },
  {
    title: "Waterfall of changes",
    show: `{ part = "waterfall_chart", from = "changes", by = "what", of = "amount" }`,
    now: "All togetheramount 25",
    points: [[0.75, 0.5, "All togetheramount25"]],
  },
  {
    title: "Donut",
    show: `{ part = "donut_chart", from = "sales", by = "drink", of = "cups" }`,
    about: "cups by drink",
    now: "Coffeecups 27 of 42 (64.3%)",
    points: [[0.8, 0.4, "Coffeecups27 of 42Share of all64.3%"], [0.8, 0.6, `${HOSTILE}cups15 of 42Share of all35.7%`]],
  },
  {
    title: "Treemap",
    show: `{ part = "treemap", from = "sales", by = "drink", of = "cups" }`,
    about: "cups by drink",
    now: "Coffeecups 27 of 42 (64.3%)",
    points: [[0.2, 0.5, "Coffeecups27 of 42Share of all64.3%"], [0.9, 0.5, `${HOSTILE}cups15 of 42Share of all35.7%`]],
  },
  {
    title: "Funnel",
    show: `{ part = "funnel_chart", from = "path", by = "step", of = "people" }`,
    about: "people by step",
    now: "Paidpeople 90 of 200 (45%)",
    points: [
      [0.2, 0.15, "Camepeople200"],
      [0.2, 0.5, `${HOSTILE}people120 of 200Share of Came60%`],
      [0.2, 0.85, `Paidpeople90 of 120Share of ${HOSTILE}75%people90 of 200Share of Came45%`],
    ],
  },
  {
    title: "Facts",
    show: `{ part = "key_facts", from = "best" }`,
    table: ["cups|42", `drink|${HOSTILE}`, "rain|empty"].join("\n"),
  },
  {
    title: "Table with bars",
    show: `{ part = "table_with_data_bars", from = "sales", by = "drink", of = "cups" }`,
    about: "cups by drink",
    now: "Coffeecups 27 of 42 (64.3%)",
    table: ["drink||cups", "Coffee||27", `${HOSTILE}||15`].join("\n"),
    points: [[0.98, 0.8, `${HOSTILE}, cupscups15 of 42Share of all35.7%`]],
  },
  {
    title: "Table with colours",
    show: `{ part = "highlight_table", from = "sales", by = "drink", across = "day", of = "cups" }`,
    about: "cups by drink and day",
    now: "Most Coffee, 2026-01-02cups 12",
    table: ["|2026-01-01|2026-01-02|2026-01-03", "Coffee|6|12|9", `${HOSTILE}|4|8|3`].join("\n"),
    points: [[0.95, 0.8, `${HOSTILE}, 2026-01-03cups3`]],
  },
  {
    title: "Pivot table",
    show: `{ part = "pivot_table", from = "sales", by = "drink", across = "day", of = "cups" }`,
    about: "cups by drink and day",
    now: "Allcups 42",
    table: ["|2026-01-01|2026-01-02|2026-01-03|All", "Coffee|6|12|9|27", `${HOSTILE}|4|8|3|15`, "All|10|20|12|42"].join("\n"),
    points: [[0.5, 0.95, "All, 2026-01-01cups10"]],
  },
  {
    title: "Column profile",
    show: `{ part = "column_profile", from = "stock" }`,
    about: "4 rows",
    table: ["Column|Spread|Middle|Empty", `item|3 words, most: ${HOSTILE}||0`, "price||2|1"].join("\n"),
    points: [[0.3, 0.4, `item, SpreadMost frequent${HOSTILE}Rows2 of 4Share of those with a word50%`], [0.25, 0.9, "price 2Rows1 of 3Share of all33.3%"]],
  },
  {
    title: "Missing values",
    show: `{ part = "missing_values", from = "stock" }`,
    about: "each line is a row, from the first to the last",
    legend: "ThereEmpty",
    now: "priceEmpty 1 of 4 (25%)",
    points: [[0.8, 0.3, "price, row 1Empty0 of 1Share of this row0%"], [0.8, 0.8, "price, row 4Empty1 of 1Share of this row100%"]],
  },
  {
    title: "Two results",
    show: `{ part = "table_diff", before = "yesterday", after = "today", by = "drink" }`,
    about: "yesterday and today, matched by drink",
    now: "Different 3 of 4 (75%)Changed 1Gone 1New 1",
    table: ["drink|cups, yesterday|cups, today|", "Coffee|9|12|changed", `${HOSTILE}|3||gone`, "Milk||4|new", "Tea|5|5|same"].join("\n"),
    points: [[0.78, 0.28, "Coffee, cups, todayBefore9After12More3"]],
  },
  {
    title: "Correlations",
    show: `{ part = "correlation_matrix", from = "days" }`,
    about: "from -1, opposite, to 1, the same, 4 rows",
    now: `Strongest${HOSTILE} and cups -1`,
    points: [[0.593, 0.75, `${HOSTILE} and guestsCorrelation-0.308Rows with both4`], [0.4, 0.1, "cups with itselfCorrelation1Rows with both4"]],
  },
  {
    title: "Everything against everything",
    show: `{ part = "pair_plot", from = "days" }`,
    about: "4 rows",
    now: `Strongest${HOSTILE} and cups -1`,
    points: [[0.03, 0.2, "cups 1 to 1.3Rows1 of 4Share of all25%"], [0.359, 0.2, "guests 1cups2"]],
  },
  {
    title: "ROC curve",
    show: `{ part = "roc_curve", from = "scores", truth = "came", score = "score" }`,
    about: "came, found against false alarms",
    legend: "score 0.75Guessing",
    now: "Area under the curvescore 0.75",
    points: [[0.02, 0.5, "scoreScore from0.9Found1 of 2Share of came50%False alarms0 of 2Share of the others0%"]],
  },
  {
    title: "Precision and recall",
    show: `{ part = "precision_recall_curve", from = "scores", truth = "came", score = "score" }`,
    about: "came, how many hits are right against how many are found",
    legend: "score 0.83Guessing",
    now: "Average precisionscore 0.833",
    points: [[0.43, 0.45, "scoreScore from0.8Right1 of 2Share of its hits50%Found1 of 2Share of came50%"]],
  },
  {
    title: "Calibration",
    show: `{ part = "calibration_curve", from = "scores", truth = "came", score = "score", bins = 2 }`,
    about: "came, how often it came true against what was said",
    legend: "scorePerfect",
    now: "Farthest off 50 to 100%Came true 2 of 3 (66.7%)",
    points: [[0.7, 0.4, "scoreSaid50 to 100%On average80%Came true2 of 3Share of these66.7%"]],
  },
  {
    title: "Learning curve",
    show: `{ part = "learning_curve", from = "rounds", across = "round", learned = "old_loss", new = "new_loss" }`,
    about: "new_loss and old_loss by round",
    legend: "New dataData it learned from",
    now: "Best round 3New data 0.4Data it learned from 0.3",
    points: [[0.45, 0.5, "round 3New data0.4Data it learned from0.3"]],
  },
  {
    title: "Feature importance",
    show: `{ part = "feature_importance", from = "weights", by = "feature", of = "weight", low = "low", high = "high" }`,
    about: "weight by feature",
    now: "temperatureweight 0.4From 0.3 to 0.5",
    points: [[0.5, 0.75, `${HOSTILE}weight-0.2From-0.3 to -0.1`]],
  },
  {
    title: "Real against predicted",
    show: `{ part = "actual_vs_predicted", from = "cups", truth = "cups", predicted = "guess" }`,
    about: "guess against cups, 4 rows",
    legend: "guessExactly right",
    now: "Off on average 2R² 0.952",
    points: [[0.278, 0.597, `cups 20guess20shop${HOSTILE}`]],
  },
  {
    title: "Residuals",
    show: `{ part = "residual_plot", from = "cups", truth = "cups", predicted = "guess" }`,
    about: "guess minus cups, too high above the line, 4 rows",
    now: "Too high on average 09 of 10 are within 3.4",
    points: [[0.411, 0.864, "guess 26guess minus cups-4cups30shopHarbour"]],
  },
  {
    title: "Two models compared",
    show: `{ part = "model_comparison", from = "judged", truth = "came", predicted = "new", other = "old" }`,
    about: "came, true is to be found, on the same 5 rows",
    legend: "newold",
    now: "Rightnew 0.8old 0.4Difference 0.4",
    points: [
      [0.5, 0.3, "Precisionnew0.75Right3 of 4Share of its hits75%"],
      [0.5, 0.68, "Recallold0.333Found1 of 3Share of all to be found33.3%"],
      [0.5, 0.8, "F1new0.857"],
    ],
  },
  {
    title: "Tuning runs",
    show: `{ part = "optimization_history", from = "runs", of = "right" }`,
    about: "right of 4 runs, higher is better",
    legend: "One runBest so far",
    now: `Best run 3right 0.8depth 6note ${HOSTILE}`,
    points: [[0.29, 0.86, "run 2One run0.5depth4noteplain"], [0.585, 0.14, `run 3Best so far0.8depth6note${HOSTILE}`]],
  },
  {
    title: "Histogram",
    show: `{ part = "histogram", from = "visits", of = "minutes", bins = 4 }`,
    about: "minutes, 10 rows",
    now: "Median 3Smallest 0Largest 8",
    points: [
      [0.05, 0.2, "minutes 0 to 2Rows4 of 10Share of all40%"],
      [0.8, 0.5, "minutes 6 to 8Rows1 of 10Share of all10%"],
    ],
  },
  {
    title: "Whole numbers",
    show: `{ part = "histogram", from = "visits", of = "guests" }`,
    about: "guests, 10 rows",
    now: "Median 2Smallest 1Largest 3",
    points: [[0.05, 0.5, "guests 1Rows4 of 10Share of all40%"]],
  },
  {
    title: "Confusion matrix",
    show: `{ part = "confusion_matrix", from = "guesses", truth = "drink", predicted = "guess" }`,
    about: "drink against guess, 12 rows",
    now: "Right 9 of 12 (75%)",
    points: [
      [0.98, 0.96, "Tea, and predicted soRows3 of 4Share of row75%"],
      [0.6, 0.96, `Tea, but predicted ${HOSTILE}Rows1 of 4Share of row25%`],
    ],
  },
  {
    title: "Area",
    show: `{ part = "area_chart", from = "sales", across = "day", of = "cups", take = "sum" }`,
    about: "cups",
    now: "3 Januarycups 12",
    points: [[0.05, 0.5, "1 January 2026cups10"]],
  },
  {
    title: "Stacked areas",
    show: `{ part = "area_chart", from = "sales", across = "day", by = "drink", of = "cups" }`,
    about: "cups by drink",
    now: `3 JanuaryCoffee 9${HOSTILE} 3All 12`,
    points: [[0.05, 0.5, `1 January 2026Coffee6${HOSTILE}4All10`]],
  },
  {
    title: "Small charts",
    show: `{ part = "small_multiples", from = "sales", across = "day", by = "drink", of = "cups" }`,
    about: "cups by drink",
    now: `3 JanuaryCoffee 9${HOSTILE} 3`,
    points: [
      [0.02, 0.5, "Coffee1 January 2026cups6"],
      [0.98, 0.5, `${HOSTILE}3 January 2026cups3`],
    ],
  },
  {
    title: "Bump chart",
    show: `{ part = "bump_chart", from = "months", across = "month", by = "drink", of = "cups" }`,
    about: "place of each drink by cups, 1 has the most",
    legend: "Climbed mostFell mostThe rest",
    now: `${HOSTILE} from 3rd to 1stcups 9`,
    points: [
      [0.05, 0.6, `${HOSTILE}JanPlace3 of 3cups1`],
      [0.05, 0.1, "CoffeeJanPlace1 of 3cups9"],
    ],
  },
  {
    title: "Parts of a line",
    show: `{ part = "seasonal_decomposition", from = "each_day", across = "day", of = "cups", period = 7 }`,
    about: "cups, split in three, all at one scale, no trend for the first and the last 3",
    now: "Trend 23 to 37Highest on Sunday 3",
    points: [[0.47, 0.5, "15 January 2026cups30Trend30Each week again0What is left0"], [0.01, 0.9, "5 January 2026cups17Each week again-3"]],
  },
  {
    title: "Groups that fit",
    show: `{ part = "silhouette_plot", from = "found_groups", by = "group" }`,
    about: "how well each row fits its group, by cups",
    now: `Average 0.856Below 0 in ${HOSTILE} 0 of 2 (0%)`,
    points: [
      [0.5, 0.2, `CoffeeThis row0.909Average0.905Rows2Below 00 of 2Share of Coffee0%`],
      [0.5, 0.78, `${HOSTILE}This row0.789Average0.808Rows2Below 00 of 2Share of ${HOSTILE}0%`],
    ],
  },
  {
    title: "Reasons of a model",
    show: `{ part = "shap_beeswarm_plot", from = "reasons", by = "thing", of = "adds", value = "was" }`,
    about: "how much each thing adds to a guess, or takes away",
    now: "heat, low values 4high values -4",
    points: [
      [0.98, 0.22, "heatadds+4was1"],
      [0.76, 0.59, `${HOSTILE}adds+1was5`],
    ],
  },
  {
    title: "Pitches of a sound",
    show: `{ part = "spectrogram", from = "sound", across = "second", of = "level" }`,
    about: "how loud each pitch of level is, in hertz",
    now: "Loudest pitch 20at 0.16and 20at 0.29",
    // The tone is in the middle, between 0 and 40 hertz.
    points: [[0.46, 0.48, "second 0.2Pitch20 hertzQuieter by0 dB"], [0.46, 0.06, "second 0.2Pitch40 hertzQuieter byat least 80 dB"]],
  },
  {
    title: "Map of hills",
    show: `{ part = "contour_plot", from = "tried", across = "heat", by = "seconds", of = "points" }`,
    about: "points by heat and seconds",
    now: "Highest points 8heat 92seconds 28",
    points: [[0.46, 0.48, "heat 92seconds28points8"], [0.02, 0.87, "heat 90seconds26points2"]],
  },
  {
    title: "Calendar",
    show: `{ part = "calendar_heatmap", from = "weeks", across = "week", of = "cups" }`,
    about: "cups by week",
    now: "Most 12 January 2026cups 108",
    points: [
      [0.13, 0.15, "Mon, 5 January 2026cups100"],
      [0.13, 0.4, "Wed, 7 January 2026cupsno rows"],
    ],
  },
  {
    title: "Timeline",
    show: `{ part = "gantt_chart", from = "plan", name = "task", start = "start", end = "end", by = "who" }`,
    about: "task, from start to end by who, 1 row left out, because it ends before it starts",
    now: "Longest Design8 days",
    points: [
      [0.5, 0.2, "DesignWeStart1 January 2026End8 January 2026Length8 days"],
      [0.98, 0.6, `${HOSTILE}${HOSTILE}Start8 January 2026End15 January 2026Length8 days`],
    ],
  },
  {
    title: "Candlestick",
    show: `{ part = "candlestick_chart", from = "beans", across = "day", open = "open", high = "high", low = "low", close = "close" }`,
    about: "prices by day",
    now: "3 JanuaryOpen 8High 9Low 8Close 8",
    points: [
      [0.05, 0.5, "1 January 2026Open10High14Low9Close12"],
      [0.8, 0.5, "3 January 2026Open8High9Low8Close8"],
    ],
  },
  {
    title: "Density",
    show: `{ part = "density_plot", from = "visits", of = "minutes" }`,
    about: "minutes, share of the rows in a range of 1",
    now: "Median 3Middle half 1.13 to 4.75Rows 10",
    points: [[0.3, 0.5, "minutes 4.3Share11.3%Rowsabout 1 of 10"]],
  },
  {
    title: "Violin",
    show: `{ part = "violin_plot", from = "sales", of = "cups", by = "drink" }`,
    about: "cups by drink, wider means more rows",
    now: `${HOSTILE}Median 4Middle half 3.5 to 6`,
    points: [
      [0.05, 0.5, "CoffeeMedian9Middle half7.5 to 10.5Rows3"],
      [0.8, 0.5, `${HOSTILE}Median4Middle half3.5 to 6Rows3`],
    ],
  },
  {
    // The day is not in the chart. It comes when the pointer rests.
    title: "Every point",
    show: `{ part = "strip_plot", from = "sales", of = "cups", by = "drink" }`,
    about: "cups by drink, 6 rows, the line is the median",
    now: `${HOSTILE}Rows 3Median 4`,
    points: [
      [0.26, 0.15, "Coffeecups12day2 January 2026"],
      [0.68, 0.4, `${HOSTILE}cups8day2 January 2026`],
    ],
  },
  {
    title: "Ridges",
    show: `{ part = "ridgeline_plot", from = "sales", of = "cups", by = "drink" }`,
    about: "cups by drink, higher means more rows",
    now: `${HOSTILE}Median 4Middle half 3.5 to 6`,
    points: [
      [0.6, 0.3, "CoffeeMedian9Middle half7.5 to 10.5Rows3"],
      [0.6, 0.6, `${HOSTILE}Median4Middle half3.5 to 6Rows3`],
    ],
  },
  {
    title: "Cumulative share",
    show: `{ part = "ecdf_plot", from = "visits", of = "minutes", share = 90 }`,
    about: "minutes, share of 10 rows up to each number",
    now: "9 of 10 within 5.5",
    points: [
      [0.02, 0.5, "minutes 0Rows up to here1 of 10Share of all10%"],
      [0.86, 0.5, "minutes 8Rows up to here10 of 10Share of all100%"],
    ],
  },
  {
    // Of 3, 4, 6, 8, 9 and 12, the middle half is from 4.5 to 8.75, so the curve is 3.15 wide around 6.63. The drink comes when the pointer rests.
    title: "Q-Q plot",
    show: `{ part = "q_q_plot", from = "sales", of = "cups" }`,
    about: "cups, real numbers up, a normal curve across",
    legend: "One rowNormal curveChance alone",
    now: "Rows 6Largest 12Normal curve 10.98",
    points: [[0.02, 0.7, `One rowcups3Normal curve2.27Chance alone0 to 6.3Rows below it0 of 6Share of all0%day3 January 2026drink${HOSTILE}`]],
  },
  {
    title: "Text with marks",
    show: `{ part = "annotated_text", from = "comments", text = "comment", start = "from", end = "to", by = "kind", score = "sure" }`,
    about: "text 1 of 2, 3 marks",
    legend: `Drink${HOSTILE}Place`,
    points: [[0.2, 0.1, "flat whitekindDrinksure97%"]],
  },
  {
    title: "Image with marks",
    show: `{ part = "annotated_image", images = "photos", from = "found", file = "file", left = "x1", top = "y1", right = "x2", bottom = "y2", by = "label", score = "sure" }`,
    about: "counter.png, image 1 of 2, 2 marks",
    legend: `cup${HOSTILE}`,
    points: [
      [0.3, 0.5, "cupsure97%Size80 × 60 pixels"],
      [0.7, 0.5, `${HOSTILE}sure88%Size80 × 70 pixels`],
    ],
  },
  {
    title: "Images beside each other",
    show: `{ part = "image_grid", images = "photos", from = "labels", file = "file", name = "label", score = "sure" }`,
    about: "2 images",
    points: [[0.1, 0.3, "cupsure97%Filecounter.png"]],
  },
  {
    title: "Error bar plot",
    show: `{ part = "error_bar_plot", from = "tasting", of = "points", by = "drink" }`,
    about: `average points by drink, the line is where the true average is, 95 times of 100, no line for Tea, because it has only one row`,
    now: "TeaAverage 5True average not known from one rowRows 1",
    points: [
      [0.05, 0.5, "CoffeeAverage2Likely from-0.484 to 4.48Rows3"],
      [0.5, 0.5, `${HOSTILE}Average3Likely from3 to 3Rows2`],
    ],
  },
  {
    title: "Forest plot",
    show: `{ part = "forest_plot", from = "menus", by = "shop", of = "more_cups", low = "low", high = "high" }`,
    about: "more_cups by shop, the narrower a range, the more it counts overall",
    now: "Overallmore_cups 2From -1.54 to 5.54",
    points: [
      [0.5, 0.15, "Harbourmore_cups8From3 to 13"],
      [0.5, 0.35, `${HOSTILE}more_cups-4From-9 to 1`],
      [0.5, 0.7, "Overallmore_cups2From-1.54 to 5.54Rows2"],
    ],
  },
  {
    title: "Ratios",
    show: `{ part = "forest_plot", from = "ratios", by = "study", of = "ratio", low = "low", high = "high", compares = "ratio", overall = "Both" }`,
    about: "ratio by study",
    now: "Bothratio 2From 1.41 to 2.83",
    points: [[0.5, 0.05, "Firstratio4From2 to 8"]],
  },
  {
    title: "Kaplan-Meier curve",
    show: `{ part = "kaplan_meier_curve", from = "guests", of = "months", happened = "left", by = "card" }`,
    about: "share where left has not happened yet by card, the band holds the true share 95 times of 100",
    legend: `yes${HOSTILE}`,
    now: `months 8yes 37.5%${HOSTILE} 0%`,
    points: [
      [0.02, 0.5, `months 0yes100%, 100% to 100%, 4 of 4 still watched${HOSTILE}100%, 100% to 100%, 2 of 2 still watched`],
      [0.4, 0.5, `months 4yes75%, 32.6% to 100%, 3 of 4 still watched${HOSTILE}50%, 0% to 100%, 2 of 2 still watched`],
    ],
  },
  {
    title: "Sankey diagram",
    show: `{ part = "sankey_diagram", from = "ways", source = "came_by", target = "did", of = "visitors" }`,
    about: "visitors from came_by to did",
    now: "Walked by to Ordered 60 of 100 (60%)",
    points: [
      [0.01, 0.2, "Walked byvisitors100 of 160Share of all62.5%"],
      [0.25, 0.1, "Walked by to Orderedvisitors60 of 100Share of Walked by60%"],
      [0.5, 0.2, "Orderedvisitors90 of 160Share of all56.3%"],
      [0.8, 0.8, `Only looked to ${HOSTILE}visitors70 of 70Share of Only looked100%`],
    ],
  },
  {
    title: "Where the water goes",
    show: `{ part = "quiver_plot", from = "water", across = "east", of = "north", to_right = "flow_east", to_up = "flow_north" }`,
    about: "flow_east and flow_north, 1 row without a value left out",
    now: "Longest arrow 5east 2north 1",
    points: [[0.44, 0.59, "east 2north1flow_east3flow_north4Length5"]],
  },
  {
    title: "Many numbers of each row",
    show: `{ part = "parallel_coordinates", from = "coffees", by = "country" }`,
    about: "4 rows, each on the scale of its column",
    legend: `Ethiopia${HOSTILE}`,
    now: `Differs most heightEthiopia 1,900${HOSTILE} 1,000`,
    points: [[0.65, 0.368, "Ethiopia, median of 2 rowsheight1,900acidity8body6"], [0.02, 0.21, "Ethiopia, one rowheight2,000acidity8body5"]],
  },
  {
    title: "Which ones are alike",
    show: `{ part = "dendrogram", from = "tastes", by = "bean", groups = 2 }`,
    about: "how much each bean differs, in 2 columns",
    now: "Most alike Sidamo and KenyaApart 0.588",
    points: [[0.47, 0.37, "Sidamo and KenyaApart0.588"], [0.26, 0.14, `3 togetherApart3.41These${HOSTILE}, Sidamo, Kenya`], [0.9, 0.15, `${HOSTILE}First meets others at3.41`]],
  },
  {
    title: "What the model asks",
    show: `{ part = "decision_tree", from = "asked", node = "node", parent = "parent", text = "question", by = "says", of = "guests", score = "sure" }`,
    about: "one question after the other; a wider line has more guests",
    legend: `Comes back${HOSTILE}`,
    now: "Right 86 of 100 (86%)Questions deep 1",
    points: [[0.5, 0.1, `${HOSTILE}guests100Comes back62 of 100Share of this node62%`], [0.25, 0.85, `Comes back${HOSTILE}yesguests60 of 100Share of all60%Comes back54 of 60Share of this node90%`]],
  },
  {
    title: "Who works with whom",
    show: `{ part = "network_graph", from = "shifts", source = "one", target = "other", of = "times", with = "people", name = "person", by = "shop" }`,
    about: "times between one and other by shop",
    legend: `Harbour${HOSTILE}`,
    now: `Most ${HOSTILE}times 9Links 2`,
    points: [[0.5, 0.527, `${HOSTILE}, ${HOSTILE}times9Links2Most with Ana7`], [0.72, 0.527, `${HOSTILE} and Anatimes7`], [0.943, 0.527, `Ana, Harbourtimes7Links1Most with ${HOSTILE}7`]],
  },
  {
    title: "How long things are",
    show: `{ part = "image_measurements", images = "photo", from = "sides", x1 = "x1", y1 = "y1", x2 = "x2", y2 = "y2", scale = 0.5, unit = ${JSON.stringify(HOSTILE.replaceAll('"', "'"))} }`,
    about: "photo, 2 lines, 1 line without a length left out",
    legend: "LongestOthers",
    now: "Longest 50 UNITMedian 35 UNITLines 2".replaceAll("UNIT", HOSTILE.replaceAll('"', "'")),
    points: [[0.3, 0.2, `LongestLength50 ${HOSTILE.replaceAll('"', "'")}Pixels100`]],
  },
  // Wide letters and little room. None of the words may cover another one.
  {
    title: "Wide names in a heatmap",
    show: `{ part = "heatmap", from = "long_days", across = "hall", by = "weekday", of = "metres" }`,
  },
  {
    title: "Wide names in small charts",
    show: `{ part = "small_multiples", from = "long_days", across = "week", by = "hall", of = "metres", take = "sum" }`,
  },
  {
    title: "Wide names beside a ring",
    show: `{ part = "donut_chart", from = "long_days", by = "hall", of = "metres" }`,
  },
  {
    title: "Names above a line",
    show: `{ part = "line_chart", from = "long_days", across = "week", of = "metres", take = "sum" }`,
    style: `up = { name = "metres swum by all swimmers" }
lines = [{ across = 5, name = "a new warm swimming pool" }]
areas = [{ across = [7, 8], name = "winter months without warm water" }]`,
  },
];

/** An image with rectangles on it, as the bytes of a PNG file. */
function png(wide: number, high: number, paint: [colour: number[], left: number, top: number, right: number, bottom: number][]): Uint8Array {
  const rows = new Uint8Array(high * (wide * 3 + 1));
  for (let y = 0; y < high; y += 1) {
    for (let x = 0; x < wide; x += 1) {
      const [colour] = paint.findLast(([, left, top, right, bottom]) => x >= left && x < right && y >= top && y < bottom)!;
      rows.set(colour, y * (wide * 3 + 1) + 1 + x * 3);
    }
  }
  const size = (many: number) => [many >>> 24, (many >>> 16) & 255, (many >>> 8) & 255, many & 255];
  const chunk = (name: string, bytes: Iterable<number>) => {
    const own = [...new TextEncoder().encode(name), ...bytes];
    return [...size(own.length - 4), ...own, ...size(crc32(new Uint8Array(own)))];
  };
  return new Uint8Array([
    137, 80, 78, 71, 13, 10, 26, 10,
    ...chunk("IHDR", [...size(wide), ...size(high), 8, 2, 0, 0, 0]), ...chunk("IDAT", deflateSync(rows)), ...chunk("IEND", []),
  ]);
}

const [WALL, TABLE, CUP, CAKE] = [[62, 71, 80], [84, 66, 56], [150, 156, 162], [168, 128, 84]];

export const IMAGES: Record<string, Uint8Array> = {
  "photo.png": png(300, 150, [[WALL, 0, 0, 300, 150], [CUP, 60, 60, 120, 105]]),
  "photos/counter.png": png(300, 150, [[WALL, 0, 0, 300, 150], [TABLE, 0, 110, 300, 150], [CUP, 60, 60, 120, 105], [CAKE, 180, 50, 240, 110]]),
  "photos/more/cake.png": png(120, 100, [[WALL, 0, 0, 120, 100], [CAKE, 30, 30, 90, 80]]),
};

export const CHARTS: Record<string, string> = {
  "cakrawala.toml": `[project]
name = "charts"
format = 1

[nodes.visits]
data = "visits.csv"

[nodes.guesses]
data = "guesses.csv"

[nodes.weeks]
data = "weeks.csv"

[nodes.sales]
data = "sales.csv"

[nodes.events]
data = "events.csv"

[nodes.scores]
data = "scores.csv"

[nodes.cups]
data = "cups.csv"

[nodes.weights]
data = "weights.csv"

[nodes.judged]
data = "judged.csv"

[nodes.long_days]
data = "long_days.csv"

[nodes.days]
data = "days.csv"

[nodes.rounds]
data = "rounds.csv"

[nodes.runs]
data = "runs.csv"

[nodes.plan]
data = "plan.csv"

[nodes.beans]
data = "beans.csv"

[nodes.shops]
data = "shops.csv"

[nodes.money]
data = "money.csv"

[nodes.each_day]
data = "each_day.csv"

[nodes.found_groups]
data = "found_groups.csv"

[nodes.reasons]
data = "reasons.csv"

[nodes.sound]
data = "sound.csv"

[nodes.tried]
data = "tried.csv"

[nodes.months]
data = "months.csv"

[nodes.changes]
data = "changes.csv"

[nodes.path]
data = "path.csv"

[nodes.best]
data = "best.csv"

[nodes.stock]
data = "stock.csv"

[nodes.yesterday]
data = "yesterday.csv"

[nodes.today]
data = "today.csv"

[nodes.comments]
data = "comments.csv"

[nodes.photos]
data = "photos"

[nodes.found]
data = "found.csv"

[nodes.labels]
data = "labels.csv"

[nodes.tasting]
data = "tasting.csv"

[nodes.menus]
data = "menus.csv"

[nodes.ratios]
data = "ratios.csv"

[nodes.guests]
data = "guests.csv"

[nodes.water]
data = "water.csv"

[nodes.coffees]
data = "coffees.csv"

[nodes.asked]
data = "asked.csv"

[nodes.shifts]
data = "shifts.csv"

[nodes.people]
data = "people.csv"

[nodes.photo]
data = "photo.png"

[nodes.sides]
data = "sides.csv"

[nodes.tastes]
data = "tastes.csv"

[nodes.ways]
data = "ways.csv"
`,
  "weeks.csv": table("week,cups", [["2026-01-05", 100], ["2026-01-12", 108]]),
  // Each day has a coffee and something else: 10, 20 and 12 cups.
  "sales.csv": table("day,drink,cups", [
    ["2026-01-01", "Coffee", 6], ["2026-01-01", HOSTILE, 4], ["2026-01-02", "Coffee", 12], ["2026-01-02", HOSTILE, 8],
    ["2026-01-03", "Coffee", 9], ["2026-01-03", HOSTILE, 3],
  ]),
  "events.csv": table("day,what", [["2026-01-02", HOSTILE]]),
  "shops.csv": table("shop,old_menu,new_menu", [["Centre", 20, 30], [HOSTILE, 25, 18]]),
  "money.csv": table("what,amount,is_whole", [["Start", 100, "true"], ["Coffee", 40, "false"], [HOSTILE, -30, "false"], ["End", 110, "true"]]),
  "changes.csv": table("what,amount", [["Coffee", 40], [HOSTILE, -30], ["Tea", 15]]),
  "path.csv": table("step,people", [["Came", 200], [HOSTILE, 120], ["Paid", 90]]),
  "best.csv": table("cups,drink,rain", [[42, HOSTILE, ""]]),
  "stock.csv": table("item,price", [[HOSTILE, 1], [HOSTILE, 2], ["Tea", 3], ["Milk", ""]]).replace('""\n', "\n"),
  "yesterday.csv": table("drink,cups", [["Coffee", 9], [HOSTILE, 3], ["Tea", 5]]),
  "today.csv": table("drink,cups", [["Coffee", 12], ["Milk", 4], ["Tea", 5]]),
  "comments.csv": table("comment,from,to,kind,sure", [
    ...[["The flat white", 4, "Drink", 0.97], [HOSTILE, 0, HOSTILE, 0.91], ["harbour", 0, "Place", 0.88]].map(([words, skip, kind, sure]) => {
      const at = COMMENT.indexOf(String(words));
      return [COMMENT, at + Number(skip), at + String(words).length, kind!, sure!];
    }),
    ["No mark at all", "", "", "", ""],
  ]).replace('"","","",""', ",,,"),
  "found.csv": table("file,x1,y1,x2,y2,label,sure", [
    ["counter.png", 50, 50, 130, 110, "cup", 0.97], ["counter.png", 170, 45, 250, 115, HOSTILE, 0.88], ["more/cake.png", 30, 30, 90, 80, "cup", 0.5],
  ]),
  "labels.csv": table("file,label,sure", [["counter.png", "cup", 0.97], ["more/cake.png", HOSTILE, 0.88]]),
  // Of 1, 2 and 3, the usual error is 1 / √3, and t is 4.303.
  "tasting.csv": table("drink,points", [["Coffee", 1], ["Coffee", 2], ["Coffee", 3], [HOSTILE, 3], [HOSTILE, 3], ["Tea", 5]]),
  // The ranges are as wide as each other, so both count the same: 2 ± 5 / √2.
  "menus.csv": table("shop,more_cups,low,high", [["Harbour", 8, 3, 13], [HOSTILE, -4, -9, 1]]),
  "ratios.csv": table("study,ratio,low,high", [["First", 4, 2, 8], ["Second", 1, 0.5, 2], ["Both", 2, 1.41, 2.83]]),
  "guests.csv": table("months,left,card", [
    [2, "yes", "yes"], [4, "no", "yes"], [6, "yes", "yes"], [8, "no", "yes"], [4, "yes", HOSTILE], [8, "yes", HOSTILE],
  ]),
  "water.csv": table("east,north,flow_east,flow_north", [[0, 0, 1, 0], [2, 1, 3, 4], [4, 3, -2, 0], [4, 0, 0, 0], [1, 3, "", 1]]).replace('""', ""),
  // The medians of the first are 1,900, 8 and 6, and those of the second 1,000, 6 and 8.
  "coffees.csv": table("country,height,acidity,body", [["Ethiopia", 2000, 8, 5], ["Ethiopia", 1800, 8, 7], [HOSTILE, 1000, 5, 9], [HOSTILE, 1000, 7, 7]]),
  // `linkage(zscore(rows), "ward")` of scipy joins the first two at 0.588 and all at 3.41.
  "asked.csv": table("node,parent,question,says,guests,sure", [[0, "", HOSTILE, "Comes back", 100, 0.62], [1, 0, "", "Comes back", 60, 0.9], [2, 0, "", HOSTILE, 40, 0.8]]),
  "shifts.csv": table("one,other,times", [["Ana", HOSTILE, 7], [HOSTILE, "Cai", 2]]),
  "people.csv": table("person,shop", [["Ana", "Harbour"], [HOSTILE, HOSTILE], ["Cai", "Harbour"]]),
  "sides.csv": table("x1,y1,x2,y2", [[40, 30, 140, 30], [60, 100, 60, 60], [5, 5, 5, 5]]),
  "tastes.csv": table("bean,sour,sweet", [["Sidamo", 1, 1], ["Kenya", 1, 2], [HOSTILE, 3, 5]]),
  "ways.csv": table("came_by,did,visitors", [
    ["Walked by", "Ordered", 60], ["Walked by", "Only looked", 40], ["Website", "Ordered", 30], ["Website", "Only looked", 30],
    ["Ordered", "Came back", 60], ["Ordered", HOSTILE, 30], ["Only looked", HOSTILE, 70],
  ]),
  "scores.csv": table("came,score", [["yes", 0.9], ["no", 0.8], ["yes", 0.7], ["no", 0.1]]),
  // Two too many, right, four too few, two too many.
  "cups.csv": table("cups,guess,shop", [[10, 12, "Harbour"], [20, 20, HOSTILE], [30, 26, "Harbour"], [40, 42, "Market"]]),
  // One more each day, and 3 less on a Monday to 3 more on a Sunday.
  "each_day.csv": table("day,cups", times(21, 0).map((_, i) => [`2026-01-${String(5 + i).padStart(2, "0")}`, 20 + i + (i % 7) - 3])),
  // 0 is 1 from the other one of its group, and on average 11 from the others: (11 - 1) / 11.
  "found_groups.csv": table("cups,group", [[0, "Coffee"], [1, "Coffee"], [10, HOSTILE], [12, HOSTILE]]),
  "reasons.csv": table("thing,was,adds", [["heat", 1, 4], ["heat", 2, -4], [HOSTILE, 5, 1]]),
  // 20 times up and down in each second.
  "sound.csv": table("second,level", times(32, 0).map((_, i) => [i / 80, [0, 1, 0, -1][i % 4]!])),
  // Best in the middle, and one less for each step away from it.
  "tried.csv": table("heat,seconds,points", times(25, 0).map((_, i) => [90 + (i % 5), 26 + Math.floor(i / 5), 8 - Math.abs((i % 5) - 2) * 2 - Math.abs(Math.floor(i / 5) - 2)])),
  "months.csv": table("month,drink,cups", [
    ["Jan", "Coffee", 9], ["Jan", "Tea", 7], ["Jan", HOSTILE, 1], ["Feb", "Coffee", 8], ["Feb", "Tea", 7], ["Feb", HOSTILE, 7],
    ["Mar", "Coffee", 2], ["Mar", "Tea", 7], ["Mar", HOSTILE, 9],
  ]),
  "weights.csv": table("feature,weight,low,high", [[HOSTILE, -0.2, -0.3, -0.1], ["temperature", 0.4, 0.3, 0.5]]),
  "judged.csv": table("came,new,old", [["yes", "yes", "yes"], ["yes", "yes", "no"], ["yes", "yes", "no"], ["no", "yes", "no"], ["no", "no", "yes"]]),
  // The correlation of cups and guests is 1.5 / √(5 × 4.75), and the last column is exactly the opposite of cups.
  "days.csv": table(`day,cups,guests,${quoted(HOSTILE)}`, [["Mon", 1, 2, -1], ["Tue", 2, 1, -2], ["Wed", 3, 4, -3], ["Thu", 4, 2, -4]]),
  "long_days.csv": table("week,weekday,hall,metres", [1, 2, 3, 4, 5, 6, 7, 8].flatMap((week) =>
    ["Swimming pool", "Womens gym room", "Warm water basin", "Mammoth hall"].map((hall, i) =>
      [week, ["Monday", "Wednesday", "Friday"][week % 3]!, hall, 1111 * (i + 1) + 777 * week]))),
  "rounds.csv": table("round,old_loss,new_loss", [[1, 0.8, 0.9], [2, 0.5, 0.6], [3, 0.3, 0.4], [4, 0.2, 0.5], [5, 0.1, 0.7]]),
  "runs.csv": table("right,depth,note", [[0.6, 2, "plain"], [0.5, 4, "plain"], [0.8, 6, HOSTILE], [0.7, 8, "plain"]]),
  "plan.csv": table("task,start,end,who", [
    ["Design", "2026-01-01", "2026-01-08", "We"], [HOSTILE, "2026-01-08", "2026-01-15", HOSTILE], ["Paint", "2026-01-20", "2026-01-10", "We"],
  ]),
  "beans.csv": table("day,open,high,low,close", [["2026-01-01", 10, 14, 9, 12], ["2026-01-02", 12, 13, 7, 8], ["2026-01-03", 8, 9, 8, 8]]),
  "visits.csv": table("minutes,guests", [
    [0, 1], [0.5, 1], [1, 1], [1.5, 1], [2.5, 2], [3.5, 2], [4, 2], [5, 3], [5.5, 3], [8, 3],
  ]),
  "guesses.csv": table("drink,guess", [
    ...times(6, [HOSTILE, HOSTILE]), ...times(2, [HOSTILE, "Tea"]), ...times(3, ["Tea", "Tea"]), ["Tea", HOSTILE],
  ]),
  "views/all.toml": EXAMPLES.map(({ title, show, note, style }) => `[[card]]\ntitle = "${title}"\n${note ? `note = "${note}"\n` : ""}show = ${show}\n${style ? `\n[card.style]\n${style}\n` : ""}`).join("\n"),
};
