// What a chart shows, in the numbers of the data. The engine counts it
// (`crates/engine/src/parts/figure.rs`), and `views/layers.dart` makes one from the layers of a card.
//
// The types only give names to the fields of the JSON. A changed copy is a map with other fields.

import '../../core/door.dart';

const hues = ['blue', 'orange', 'teal', 'purple', 'grey'];

/// A colour of the theme by its name, or one with six digits that a person chose.
typedef Paint = String;

/// Where it is from left to right, and its value.
typedef Point = (double at, double? value);

double _double(Object? number) => (number as num).toDouble();
double? _maybe(Object? number) => (number as num?)?.toDouble();

List<double> numbersIn(Object? list) => [for (final one in list as List) _double(one)];
List<double?> gapsIn(Object? list) => [for (final one in list as List) _maybe(one)];
List<Said> saidIn(Object? list) => [for (final one in (list as List?) ?? const []) Said(one as Json)];
List<Item> itemsIn(Object? list) => [for (final one in (list as List?) ?? const []) Item(one as Json)];
List<Point> pointsIn(Object? list) => [for (final one in list as List) (_double((one as List)[0]), _maybe(one[1]))];

/// `value` is a number, a text or one of these: `{rows}` for how many rows, which no format for the
/// values changes, `{count, all, of, is_amount}` for so many out of so many and of which whole that
/// is, such as `row`, `{percent}`, `{from, to}`, or `{time, is_day}` in milliseconds since 1970. The
/// app writes numbers, because the user can say how.
extension type const Said(Json json) {
  Said.of(String name, Object? value) : this({'name': name, 'value': value});
  String get name => json['name'];
  Object get value => json['value'];
}

/// `is` says what it is: `number`, where nothing for an end stands for as far as the marks go,
/// `time` in milliseconds since 1970, or `words` with one place for each. Marks count them from 0.
extension type const Scaled(Json json) {
  String get is_ => json['is'];
  String? get name => json['name'];

  /// Whether its name stands beside it, because somebody gave it one.
  bool get isNamed => json['is_named'] == true;
  List<double>? get ticks => json['ticks'] == null ? null : numbersIn(json['ticks']);
  String? get format => json['format'];

  /// Each step is ten times as large as the one before.
  bool get isLog => json['is_log'] == true;
  double? get from => _maybe(json['from']);
  double? get to => _maybe(json['to']);
  bool get isWhole => json['is_whole'] == true;
  bool get isDay => json['is_day'] == true;
  List<String> get words => (json['words'] as List).cast();

  bool get isWords => is_ == 'words';
  bool get isNumber => is_ == 'number';
}

/// One thing of a mark: a bar, a bin, a cell, a box, a slice and so on. `Mark` says which of these
/// each kind has.
extension type const Item(Json json) {
  /// Its row, which is a word of the axis that goes up. With several, those go down.
  int get up => _double(json['up']).toInt();

  /// Its place from left to right. A point can stand a little beside its word.
  double get at => _double(json['at']);
  double get value => _double(json['value']);
  double get from => _double(json['from']);
  double get to => _double(json['to']);
  int get series => (json['series'] as num).toInt();
  String get name => json['name'];

  /// How strong its colour is, from 0 to 1.
  double get strength => _double(json['strength']);

  /// What the box beside it says.
  List<Said> get said => saidIn(json['said']);
  Paint get colour => json['colour'];
  double number(String name) => _double(json[name]);
  double? maybe(String name) => _maybe(json[name]);
  bool flag(String name) => json[name] == true;
}

/// What the weakest and the strongest colour stand for. Where the colours change from what is below
/// it to what is above it there is a `middle`, such as 0.
extension type const Ramp(Json json) {
  double get from => _double(json['from']);
  double get to => _double(json['to']);
  double? get middle => _maybe(json['middle']);
  String get name => json['name'] ?? '';
}

/// What is drawn, in the numbers of the data. `is` says which:
///
/// - `line`: `points`. `rows` says of how many rows each is made, and `said` what each says if it is
///   more than its value. `is_dashed`. `is_filled` goes down to nothing, and several can stand on
///   each other like bars. With `is_steps` each value holds until the next place, and with
///   `is_falling` the steps come down from 100%. `is_guide` only helps to read the others, and does
///   not answer the pointer.
/// - `bars`: `points`, `rows`.
/// - `dots`: `points`, `names`, `said`, and `homes` where the engine has them, if somebody moved them.
/// - `area`: the lower and the upper edge as `points` of three numbers, `is_steps`, `is_guide`.
/// - `bins`: bars without room between them, each for a range: `bins` of from, to, value and said.
/// - `boxes`: `boxes` of at, low, from, middle, to, high, far and `curve`, which is how wide a violin is
///   at which number. The `style` is `box`, `violin`, `candle`, `middle` for only the median of
///   points that are drawn themselves, or `range` for a dot on a line from the lowest to the highest.
/// - `lengths`: lying bars, one in each row, as `lengths` of up, value and said. Those of several series
///   stand below each other in it. `drops` are the same with a dot at the end of a thin line, and
///   `stages` follow each other: the first thing that each says is its share of the one before.
/// - `reaches`: from where to where the end of the bar in this row could be.
/// - `moves`: `before` and `after` in each row, with two series.
/// - `falls`: bars that begin where the one before ends.
/// - `slices`: a ring, with `all` of `name` in its middle.
/// - `tiles`: boxes as large as their amount, `is_rest` for the last one.
/// - `bands`: rows of a table that follow each other, and how many are `empty` in each column.
/// - `estimates`: value, from, to, `is_overall`. If `is_ratio`, nothing differs at 1 and not at 0.
/// - `streams`: `places` of up, stage, value and colour, and `streams` between them.
/// - `ranks`: a line for each group through its places, the first one on top.
/// - `fit`: how well the rows of one group fit it, from -1 to 1, the best one first.
/// - `swarms`: points in each row, beside each other where they would lie on each other.
/// - `field`: colours on a grid without room between them, column by column from the lowest row on.
/// - `hills`: a map with lines of the same height, `values` row by row from the lowest on.
/// - `cells`: each has a column `across` and a row `up`, and a `tone` that is `main` or `wrong`.
/// - `pairs`: small charts of each column against each other one, with bars where one meets itself.
/// - `bubbles`: at, value, size and name. `size` is the name of what is larger for more.
/// - `arrows`: where something goes from a place, and how much: `right` and `up`.
/// - `joins`: two `branches` that meet, and how far apart they are.
/// - `tree`: `nodes` with a `parent` before them. `of` is what the amounts count.
/// - `links`: `knots`, and `links` between them.
/// - `threads`: rows of a group as lines over upright scales, one for each word below.
/// - `hexagons`: the middle of each and how many `rows` are in it. `wide` is from one to the next, and
///   `high` from one to the next but one above it.
/// - `days`: one cell for each day. Without a value there was no row, which is not the same as 0.
/// - `spans`: lying bars from one time to another. `today` is a line in them.
/// - `ridges`: curves below each other.
/// - `corner`: to a place, and down from there.
/// - `rule`: a line through the chart. `is_event`, `is_own` for one that somebody drew.
/// - `zone`: a shaded range through the whole chart. Without an end, it goes on.
/// - `note`: a text at a place.
extension type const Mark(Json json) {
  String get is_ => json['is'];
  bool get hasSeries => json['series'] != null;
  int get series => (json['series'] as num).toInt();
  List<Point> get points => pointsIn(json['points']);
  List<List<Said>>? get said => json['said'] == null ? null : [for (final one in json['said'] as List) saidIn(one)];

  /// Those with a list of things in them have it under this name.
  List<Item> items(String name) => itemsIn(json[name]);
  bool flag(String name) => json[name] == true;
  double number(String name) => _double(json[name]);
  double get at => number('at');
  double get up => number('up');
  double? get from => _maybe(json['from']);
  double? get to => _maybe(json['to']);
  String get name => json['name'] ?? '';
  Paint? get colour => json['colour'];
  bool get isUpright => flag('is_upright');
  bool get isGuide => flag('is_guide');
  bool get isSteps => flag('is_steps');
  String get style => json['style'] ?? 'box';
  Ramp? get ramp => json['ramp'] == null ? null : Ramp(json['ramp'] as Json);
}

extension type const Series(Json json) {
  String get name => json['name'];
  Paint get colour => json['colour'];

  /// What stands beside the name, such as how good a model is.
  String? get note => json['note'];

  /// `dot`, `ring`, `square`, `triangle` or `cross`.
  String? get sign => json['sign'];
  bool get isDashed => json['is_dashed'] == true;
}

/// Colours for amounts. With `middle`, what is far below it has the colour `below`.
extension type const Amounts(Json json) {
  Paint? get colour => json['colour'];
  Paint? get below => json['below'];
  double? get middle => _maybe(json['middle']);
  double? get from => _maybe(json['from']);
  double? get to => _maybe(json['to']);
}

/// What somebody wants of the chart as a whole (`look.dart`).
extension type const Finish(Json json) {
  double? get height => _maybe(json['height']);
  bool get hasGrid => json['grid'] != false;

  /// `top`, `right`, `bottom` or `none`.
  String get legend => json['legend'] ?? 'top';
  bool get hasValues => json['values'] == true;
  double? get thick => _maybe(json['thick']);
  double? get opacity => _maybe(json['opacity']);
  String? get format => json['format'];

  /// The colours of single words on the axis, by their place.
  Map<int, Paint>? get tints => json['tints'] as Map<int, Paint>?;
  Amounts? get amounts => json['amounts'] == null ? null : Amounts(json['amounts'] as Json);
}

extension type const Chart(Json json) {
  Scaled get across => Scaled(json['across'] as Json);
  Scaled get up => Scaled(json['up'] as Json);
  List<Series> get series => [for (final one in json['series'] as List) Series(one as Json)];
  List<Mark> get marks => [for (final one in json['marks'] as List) Mark(one as Json)];
  Chart withMarks(List<Mark> marks) => Chart({...json, 'marks': [for (final one in marks) one.json]});

  /// How bars at the same place stand to each other: `beside`, `stacked` or `shares`.
  String get bars => json['bars'] ?? 'beside';

  /// Whether the pointer means all at its `place`, or only the `nearest` mark.
  String? get answers => json['answers'];

  /// Each series has a small chart of its own, all with the same axes.
  bool get isSplit => json['is_split'] == true;

  /// Each line has a row of its own below the one before, and all bars together have the last one.
  /// All rows have the same scale.
  bool get isBelow => json['is_below'] == true;

  /// The numbers that go `up` are percentages, and are written so, or those on `both` axes.
  String? get percent => json['percent'];

  /// What the bars measure, if each series is a group.
  String? get what => json['what'];
  Finish get finish => Finish((json['finish'] as Json?) ?? const {});
}

/// What is in a table. `is` is `value` with its `weight`, which is `plain`, `strong` or `soft`, `empty` for
/// a row without a value, `none` where nothing could have one, `bar` from one part of the width to
/// another one, `bins` for a small histogram, or `amount` with a stronger colour for more.
extension type const SheetCell(Json json) {
  String get is_ => json['is'];
  Object get value => json['value'];
  double get number => _double(json['value']);
  String get weight => json['weight'];
  double get from => _double(json['from']);
  double get to => _double(json['to']);
  double get strength => _double(json['strength']);
  Scaled get across => Scaled(json['across'] as Json);
  List<Item> get bins => itemsIn(json['bins']);

  /// What the pointer says, if that is more than what stands there.
  List<Said>? get said => json['said'] == null ? null : saidIn(json['said']);
}

extension type const Head(Json json) {
  String get name => json['name'];
  bool get isNumber => json['is_number'] == true;
  bool get isAll => json['is_all'] == true;
}

extension type const SheetRow(Json json) {
  String get name => json['name'];

  /// `plain`, `all`, `changed`, `gone` or `new`.
  String get kind => json['kind'];
  List<SheetCell> get cells => [for (final one in json['cells'] as List) SheetCell(one as Json)];
}

/// A table to read. Its first column says what each row is, and is not in the cells.
extension type const Sheet(Json json) {
  List<Head> get heads => [for (final one in json['heads'] as List) Head(one as Json)];
  List<SheetRow> get rows => [for (final one in json['rows'] as List) SheetRow(one as Json)];
  String? get format => json['format'];
  Amounts? get amounts => json['amounts'] == null ? null : Amounts(json['amounts'] as Json);
}

/// One large number, and what it is held against.
extension type const Large(Json json) {
  Object get value => json['value'];

  /// `by` so much, `is_more`, `on` such a day.
  Json? get change => json['change'] as Json?;

  /// How it got there: `across` and `points`.
  Json? get line => json['line'] as Json?;
  double? get goal => _maybe(json['goal']);
  String? get format => json['format'];
}

/// What a mark in a text or an image says.
extension type const Tagged(Json json) {
  int get series => (json['series'] as num).toInt();
  List<Said> get said => saidIn(json['said']);
}

/// A text cut at its marks. `kind` is what one of them is called, such as `kind`.
extension type const MarkedText(Json json) {
  List<Series> get series => Chart(json).series;
  String get kind => json['kind'];
  String get legend => json['legend'] ?? 'top';
  List<({String text, Tagged? mark})> get pieces =>
      [for (final one in json['pieces'] as List) (text: (one as Json)['text'] as String, mark: one['mark'] == null ? null : Tagged(one['mark'] as Json))];
}

/// A rectangle, from the upper left corner of the image on.
extension type const ImagePlace(Json json) implements Tagged {
  double get left => _double(json['left']);
  double get top => _double(json['top']);
  double get right => _double(json['right']);
  double get bottom => _double(json['bottom']);
}

/// A line in the pixels of the image, and how long it is in the unit of `measure`.
extension type const Measured(Json json) implements Tagged {
  double get x1 => _double(json['x1']);
  double get y1 => _double(json['y1']);
  double get x2 => _double(json['x2']);
  double get y2 => _double(json['y2']);
  double get value => _double(json['value']);
}

/// Without a `file`, the result is the image. Of its lines, the longest one comes first.
extension type const Photo(Json json) {
  String? get file => json['file'];
  String get name => json['name'];
  List<Said> get said => saidIn(json['said']);
  List<ImagePlace> get places => [for (final one in json['places'] as List) ImagePlace(one as Json)];
  List<Measured>? get lines => json['lines'] == null ? null : [for (final one in json['lines'] as List) Measured(one as Json)];
}

/// Images of the result `of`, beside each other, or one with marks in it.
extension type const Photos(Json json) {
  List<Series> get series => Chart(json).series;
  String get kind => json['kind'];
  String get legend => json['legend'] ?? 'top';
  String get of => json['of'];
  List<Photo> get images => [for (final one in json['images'] as List) Photo(one as Json)];

  /// `pixels` or `shares`.
  String get unit => json['unit'];

  /// How much of `unit` one pixel is, for lines.
  ({double each, String unit})? get measure => switch (json['measure']) {
    {'each': final num each, 'unit': final String unit} => (each: each.toDouble(), unit: unit),
    _ => null,
  };
}

/// `is` is `chart`, `number`, `table`, `text`, `images` or `nothing`, and `Chart(figure.json)` and so on
/// reads the rest.
extension type const Figure(Json json) {
  String get is_ => json['is'];

  /// What is measured.
  String get about => json['about'] ?? '';

  /// What it does not show.
  List<String> get leftOut => ((json['left_out'] as List?) ?? const []).cast();

  /// The values that matter most. Without any, those at the last place.
  List<Said> get now => saidIn(json['now']);

  /// Of one that shows nothing.
  String get why => json['why'];
}
