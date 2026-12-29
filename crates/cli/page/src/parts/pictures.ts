// A small picture of each part, for choosing one. Made by hand, 90 wide and 40 high. It shows the
// kind of chart and no numbers.

/** Paths by how they are drawn: `main` and `other` are filled, `soft` too but weaker. */
export type Small = { main?: string; soft?: string; other?: string; grey?: string; line?: string; otherLine?: string; greyLine?: string };

const box = (x: number, y: number, wide: number, high: number) => `M${x} ${y}h${wide}v${high}h${-wide}z`;
const bars = (x: number, step: number, wide: number, ...highs: number[]) => highs.map((high, i) => box(x + i * step, 40 - high, wide, high)).join("");
const lying = (y: number, step: number, high: number, ...wides: number[]) => wides.map((wide, i) => box(4, y + i * step, wide, high)).join("");
const dot = (x: number, y: number, r = 2) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`;
const dots = (r: number, ...spots: [number, number][]) => spots.map(([x, y]) => dot(x, y, r)).join("");
const line = (...ys: number[]) => ys.map((y, i) => `${i ? "L" : "M"}${4 + (i * 82) / (ys.length - 1)} ${y}`).join("");
const under = (...ys: number[]) => `${line(...ys)}V40H4z`;
/** Rows of cells, each from 0 (nothing) to 3. Gives the strong, the middle and the weak ones. */
const cells = (x: number, y: number, wide: number, high: number, ...rows: string[]) => {
  const of = (level: string) => rows.flatMap((row, i) => [...row].flatMap((one, j) => (one === level ? [box(x + j * wide, y + i * high, wide - 1.5, high - 1.5)] : []))).join("");
  return { main: of("3") + of("2"), soft: of("1"), other: of("4"), grey: of("5") };
};
const hill = (x: number, y: number, wide: number, high: number) => `M${x} ${y}c${wide * 0.3} 0 ${wide * 0.3} ${-high} ${wide * 0.5} ${-high}s${wide * 0.2} ${high} ${wide * 0.5} ${high}`;
const words = (y: number, ...wides: number[]) => wides.map((wide, i) => box(4, y + i * 9, wide, 2.5)).join("");
/** The number 70. */
const SEVENTY = "M22 8H33L25 25M49 16.5a6 8.5 0 1 1-12 0a6 8.5 0 1 1 12 0z";
const rising = "M4 36H14V22H26V14H44V8H62V5H86";

export const PICTURES: Record<string, Small> = {
  number_with_change: { line: SEVENTY, other: "M60 24l6-9l6 9z", grey: box(22, 31, 46, 2.5) },
  number_with_sparkline: { line: "M8 5H18L11 18M31 11a5 6.5 0 1 1-10 0a5 6.5 0 1 1 10 0z" + line(36, 30, 33, 26, 29, 22, 25) },
  progress_bar: { main: box(4, 22, 52, 8), soft: box(56, 22, 30, 8), grey: box(4, 11, 26, 3) },
  key_facts: { grey: words(6, 26, 20, 30, 18), main: box(66, 6, 20, 2.5) + box(72, 15, 14, 2.5) + box(62, 24, 24, 2.5) + box(74, 33, 12, 2.5) },

  bar_chart: { main: bars(6, 28, 9, 28, 20, 34), other: bars(16, 28, 9, 18, 26, 22) },
  horizontal_bar_chart: { main: lying(3, 9, 6, 82, 62, 40, 22) },
  lollipop_chart: { greyLine: "M4 7H76M4 16H58M4 25H44M4 34H26", main: dots(3, [76, 7], [58, 16], [44, 25], [26, 34]) },
  dumbbell_chart: { greyLine: "M20 8H62M30 20H72M14 32H44", grey: dots(3, [20, 8], [30, 20], [14, 32]), main: dots(3, [62, 8], [72, 20], [44, 32]) },
  waterfall_chart: { grey: box(5, 14, 11, 26) + box(74, 9, 11, 31), main: box(22, 6, 11, 8) + box(39, 2, 11, 4), other: box(56, 2, 11, 7) },
  donut_chart: { main: "M45 2a18 18 0 1 1-17 24l8-3a10 10 0 1 0 9-13z", other: "M27 23a18 18 0 0 1 16-21v8a10 10 0 0 0-8 11z" },
  treemap: { main: box(4, 3, 42, 34), soft: box(48, 3, 38, 18) + box(48, 23, 22, 14) + box(72, 23, 14, 14) },
  funnel_chart: { main: box(4, 3, 82, 7) + box(4, 13, 56, 7), soft: box(4, 23, 34, 7) + box(4, 33, 22, 7) },
  table_with_data_bars: { grey: words(5, 16, 12, 18, 14), main: box(28, 4, 58, 5) + box(28, 13, 42, 5) + box(28, 22, 30, 5) + box(28, 31, 16, 5) },
  highlight_table: cells(6, 3, 20, 9, "1123", "1132", "1321", "3211"),
  pivot_table: { grey: words(12, 16, 12, 18) + box(28, 4, 14, 2.5) + box(50, 4, 14, 2.5), soft: box(28, 12, 14, 2.5) + box(50, 12, 14, 2.5) + box(28, 21, 14, 2.5) + box(50, 21, 14, 2.5) + box(28, 30, 14, 2.5) + box(50, 30, 14, 2.5), main: box(72, 12, 14, 2.5) + box(72, 21, 14, 2.5) + box(72, 30, 14, 2.5) },
  column_profile: { grey: words(9, 16) + box(4, 28, 12, 2.5), main: [3, 7, 11, 9, 5, 3, 2].map((high, i) => box(30 + i * 5, 17 - high, 4, high) + box(30 + i * 5, 37 - [9, 11, 6, 3, 2, 2, 1][i]!, 4, [9, 11, 6, 3, 2, 2, 1][i]!)).join(""), soft: box(74, 9, 12, 2.5) + box(74, 28, 12, 2.5) },
  missing_values: { soft: [4, 21, 38, 55, 72].map((x) => box(x, 3, 14, 34)).join(""), other: box(21, 12, 14, 2) + box(55, 20, 14, 5) + box(72, 5, 14, 3) + box(72, 12, 14, 4) + box(72, 22, 14, 3) + box(72, 30, 14, 4) },
  table_diff: { grey: box(4, 4, 82, 6), soft: box(4, 13, 82, 6), other: box(4, 22, 82, 6), main: box(4, 31, 82, 6) },

  line_chart: { line: line(30, 22, 26, 14, 18, 8, 12) },
  area_chart: { soft: under(28, 20, 24, 12, 16, 7, 10), line: line(28, 20, 24, 12, 16, 7, 10) },
  small_multiples: { line: "M4 14l7-5l6 4l7-7M34 8l7 4l6-3l7 5M64 15l7-3l6-6l7 2M4 36l7-2l6-5l7 1M34 30l7 3l6-5l7 6M64 28l7 1l6 5l7 1", greyLine: "M4 18H24M34 18H54M64 18H84M4 39H24M34 39H54M64 39H84" },
  bump_chart: { greyLine: "M4 14C24 14 24 5 45 5S66 14 86 14M4 23C24 23 24 32 45 32S66 23 86 23", otherLine: "M4 5C24 5 24 23 45 23S66 34 86 34", line: "M4 34C24 34 24 14 45 14S66 5 86 5" },
  seasonal_decomposition: { greyLine: "M4 11l7-3l7 5l7-6l7 3l7-5l7 6l7-6l7 3l7-5l7 5l7-6l5 2M12 37v-4M22 37v3M32 37v-3M42 37v2M52 37v-2M72 37v3M80 37v-3", line: "M4 20C30 19 60 16 86 14M4 28q5-6 10 0t10 0t10 0t10 0t10 0t10 0t10 0t10 0", otherLine: "M62 37V31" },
  calendar_heatmap: cells(5, 2, 8, 7.4, "1121312113", "1213111321", "2111321112", "1312113121", "3231232323"),
  gantt_chart: { main: box(4, 4, 32, 6) + box(38, 22, 28, 6), grey: box(24, 13, 26, 6), other: box(66, 31, 20, 6) },
  candlestick_chart: { line: "M12 12V34M38 4V26M64 6V22", main: box(8, 17, 8, 12) + box(34, 9, 8, 12) + box(60, 9, 8, 8), otherLine: "M25 10V30M51 6V28M77 12V32", other: box(21, 14, 8, 10) + box(47, 11, 8, 11) + box(73, 17, 8, 9) },

  spectrogram: cells(5, 2, 8, 7.4, "1111111111", "2222211111", "1111122222", "3333211111", "1111133333"),

  histogram: { main: bars(6, 10, 9, 8, 20, 34, 38, 26, 15, 8, 4) },
  density_plot: { soft: `${hill(4, 38, 56, 34)}z${hill(34, 38, 52, 24)}z`, line: hill(4, 38, 56, 34), otherLine: hill(34, 38, 52, 24) },
  box_plot: { line: "M18 4V38M45 7V36M72 10V34", soft: box(10, 14, 16, 14) + box(37, 16, 16, 12) + box(64, 18, 16, 10), main: box(10, 20, 16, 2) + box(37, 21, 16, 2) + box(64, 22, 16, 2) },
  violin_plot: { soft: [18, 45, 72].map((x, i) => `M${x} ${3 + i * 2}c3 10 9 14 9 20s-5 9-9 13c-4-4-9-7-9-13s6-10 9-20z`).join(""), main: dots(2.5, [18, 24], [45, 25], [72, 27]) },
  silhouette_plot: { main: "M16 3H78V6H74V9H70V12H64V14H16z", other: "M16 17H66V20H58V23H48V26H36V27H16z", soft: "M16 30H56V32H42V34H28V37H16z", greyLine: "M54 2v4M54 9v4M54 16v4M54 23v4M54 30v4" },
  strip_plot: { main: dots(1.6, [15, 12], [20, 17], [12, 21], [17, 23], [23, 24], [14, 28], [19, 31], [42, 8], [47, 14], [40, 18], [45, 20], [50, 21], [43, 26], [48, 30], [69, 15], [74, 20], [67, 24], [72, 26], [77, 27], [70, 32], [75, 35]) },
  ridgeline_plot: { soft: `${hill(6, 18, 60, 15)}z${hill(14, 28, 60, 15)}z${hill(24, 38, 60, 15)}z`, line: hill(6, 18, 60, 15) + hill(14, 28, 60, 15) + hill(24, 38, 60, 15) },
  q_q_plot: { soft: "M8 30L70 4L84 2V14L70 12L8 38z", greyLine: "M8 34L84 7", main: dots(1.9, [10, 35], [17, 31], [24, 28], [31, 26], [38, 23], [45, 21], [52, 18], [59, 15], [66, 11], [73, 7], [80, 3]) },
  ecdf_plot: { line: "M4 37H14C30 37 34 6 60 4H86", greyLine: "M4 9H46V38" },

  scatter_plot: { main: dots(2, [10, 32], [18, 27], [24, 31], [30, 22], [37, 25], [44, 17], [50, 21], [57, 13], [64, 16], [71, 8], [79, 11]), otherLine: "M6 34L84 7" },
  bubble_chart: { soft: dots(9, [24, 24]) + dots(6, [47, 13]) + dots(7, [66, 27]) + dots(3, [80, 9]) },
  hexbin_plot: { ...hexagons("0011200", "0123210", "1233210", "0121000") },
  quiver_plot: { line: [10, 26, 42, 58, 74].map((x, i) => [8, 20, 32].map((y, j) => arrow(x, y, 9 - i * 2 + j * 2, (i - 2) * 3)).join("")).join("") },
  heatmap: cells(5, 3, 11.5, 8.8, "1123211", "1233321", "1123321", "1112111"),
  contour_plot: { soft: "M4 24C10 8 34 2 56 5S88 16 84 28S50 40 26 38S0 34 4 24z", main: "M24 23C28 13 42 10 56 13S74 22 66 28S20 34 24 23z", greyLine: "M4 24C10 8 34 2 56 5S88 16 84 28S50 40 26 38S0 34 4 24zM14 24C18 11 38 6 56 9S82 20 76 28S10 38 14 24zM24 23C28 13 42 10 56 13S74 22 66 28S20 34 24 23z", grey: dots(2.4, [48, 21]) },
  correlation_matrix: cells(10, 2, 18, 9.2, "3   ", "23  ", "413 ", "1413"),
  pair_plot: { main: bars(6, 5, 4, 0) + [3, 8, 5].map((high, i) => box(5 + i * 6, 18 - high, 5, high)).join("") + [5, 10, 4].map((high, i) => box(62 + i * 6, 38 - high, 5, high)).join("") + dots(1.5, [60, 14], [65, 10], [71, 11], [77, 6], [36, 12], [42, 8], [48, 10], [8, 34], [13, 30], [19, 27], [37, 35], [43, 30], [49, 31]), greyLine: "M29 2V38M57 2V38M2 20H86" },
  parallel_coordinates: { greyLine: "M5 2V38M31 2V38M58 2V38M85 2V38", line: "M5 9L31 6L58 28L85 12M5 14L31 11L58 32L85 17", otherLine: "M5 32L31 26L58 8L85 33M5 27L31 31L58 13L85 28" },
  dendrogram: { line: "M86 5H66V12H86M66 8.5H40V19H86", otherLine: "M86 27H58V35H86", greyLine: "M40 14H8V31H58" },

  confusion_matrix: cells(16, 3, 20, 11.6, "344", "431", "143"),
  roc_curve: { line: rising, greyLine: "M4 36L86 5" },
  precision_recall_curve: { line: "M4 5H30V8H46V12H60V18H74V28H86", greyLine: "M4 26H86" },
  calibration_curve: { line: "M8 35L24 31L40 22L56 15L72 9L82 5", main: dots(2.2, [8, 35], [24, 31], [40, 22], [56, 15], [72, 9], [82, 5]), greyLine: "M4 37L86 4" },
  shap_beeswarm_plot: { greyLine: "M45 2V38", main: dots(2.4, [68, 6], [73, 9], [75, 5], [80, 7], [24, 20], [29, 18], [30, 23], [35, 21], [52, 33], [56, 31]), other: dots(1.6, [12, 7], [16, 5], [18, 9], [23, 7], [58, 19], [62, 22], [65, 18], [36, 33], [39, 35], [40, 31]) },
  learning_curve: { line: "M4 5C14 24 26 27 44 27S70 26 86 23", greyLine: "M4 8C14 30 30 35 86 37" },
  feature_importance: { main: lying(3, 9, 6, 70, 50, 32, 16), greyLine: "M66 6H82M46 15H60M28 24H42M14 33H26" },
  actual_vs_predicted: { greyLine: "M6 37L84 4", main: dots(1.9, [14, 35], [20, 29], [28, 30], [34, 23], [42, 24], [49, 17], [56, 18], [63, 11], [71, 12], [78, 5]) },
  residual_plot: { greyLine: "M4 20H86", main: dots(1.9, [10, 14], [17, 24], [24, 18], [31, 29], [38, 12], [45, 21], [52, 26], [59, 16], [66, 23], [73, 10], [80, 25]) },
  model_comparison: { main: box(4, 3, 76, 5) + box(4, 16, 62, 5) + box(4, 29, 70, 5), grey: box(4, 9, 64, 4) + box(4, 22, 66, 4) + box(4, 35, 54, 4) },
  optimization_history: { line: "M4 34H16V22H34V13H58V7H86", grey: dots(1.8, [10, 34], [16, 22], [23, 28], [34, 13], [41, 20], [48, 17], [58, 7], [66, 14], [74, 11], [82, 18]) },

  decision_tree: { greyLine: "M45 9L24 17M45 9L66 17M24 24L13 32M24 24L35 32M66 24L55 32M66 24L77 32", grey: box(30, 2, 30, 7) + box(12, 17, 24, 7) + box(54, 17, 24, 7), main: box(4, 32, 18, 7) + box(26, 32, 18, 7), other: box(47, 32, 17, 7) + box(68, 32, 18, 7) },

  error_bar_plot: { line: "M16 14V32M36 10V26M56 6V20M76 11V31", main: dots(3, [16, 23], [36, 18], [56, 13], [76, 21]) },
  forest_plot: { greyLine: "M36 2V38", line: "M30 6H66M24 15H54M40 24H74", main: box(45, 3.5, 5, 5) + box(37, 12.5, 5, 5) + box(55, 21.5, 5, 5), grey: "M38 34l9-4l9 4l-9 4z" },
  kaplan_meier_curve: { line: "M4 4H16V8H30V12H48V17H68V22H86", otherLine: "M4 4H12V12H26V19H40V26H60V31H86" },
  sankey_diagram: { soft: "M10 4C40 4 50 4 80 4V16C50 16 40 16 10 16zM10 18C40 18 50 24 80 24V36C50 36 40 24 10 24z", main: box(5, 4, 5, 20) + box(80, 4, 5, 12), grey: box(5, 28, 5, 9) + box(80, 22, 5, 15) },
  network_graph: { greyLine: "M14 12L30 26L18 34L14 12L38 8L30 26M30 26L58 18L74 8L80 26L58 18L66 34L80 26", main: dots(4, [30, 26]) + dots(3, [14, 12], [18, 34], [38, 8]), other: box(54, 14, 8, 8) + box(71, 5, 6, 6) + box(77, 23, 6, 6) + box(63, 31, 6, 6) },
  annotated_text: { grey: box(4, 6, 18, 2.5) + box(46, 6, 40, 2.5) + box(4, 19, 40, 2.5) + box(4, 32, 26, 2.5) + box(64, 32, 14, 2.5), soft: box(25, 2, 18, 10) + box(33, 28, 28, 10), other: box(48, 15, 30, 10) },
  image_measurements: { grey: box(4, 2, 82, 36), line: "M12 14L34 10M11 10L13 18M33 6L35 14M58 10L76 14M57 14L59 6M75 18L77 10M54 33H80M54 30V36M80 30V36", otherLine: "M14 32L46 21M13 28L16 36M45 17L48 25" },
  annotated_image: { grey: box(4, 2, 82, 36), line: "M14 12h26v20h-26z", otherLine: "M50 8h26v24h-26z" },
  image_grid: { grey: [4, 26, 48, 70].map((x) => box(x, 3, 18, 15) + box(x, 22, 18, 15)).join("") },
};

/** From left to right by `right`, and down by `down`. */
function arrow(x: number, y: number, right: number, down: number): string {
  const long = Math.hypot(right, down) || 1;
  const [a, b] = [(right / long) * 3.5, (down / long) * 3.5];
  const two = (one: number) => one.toFixed(1);
  return `M${two(x - right / 2)} ${two(y - down / 2)}l${two(right)} ${two(down)}m${two(-a - b * 0.7)} ${two(-b + a * 0.7)}l${two(a + b * 0.7)} ${two(b - a * 0.7)}l${two(-a + b * 0.7)} ${two(-b - a * 0.7)}`;
}

function hexagons(...rows: string[]): Small {
  const one = (x: number, y: number) => `M${x} ${y - 5}l4.5 2.6v5.2l-4.5 2.6l-4.5-2.6v-5.2z`;
  const of = (levels: string) => rows.flatMap((row, i) => [...row].flatMap((level, j) => (levels.includes(level) ? [one(14 + j * 10 + (i % 2) * 5, 7 + i * 8.7)] : []))).join("");
  return { main: of("23"), soft: of("1") };
}
