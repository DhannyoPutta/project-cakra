// What a view is (`crates/engine/src/views.rs`), and what it needs from the project. Knows
// nothing of widgets.

import 'dart:convert';

import '../core/door.dart';
import '../panel/kinds.dart';
import '../state.dart';

/// How a layer is drawn.
const ways = ['line', 'bars', 'points', 'band'];

/// In the order in which the layers of a chart get them.
const layerColours = ['blue', 'orange', 'teal', 'purple', 'grey'];

/// Where something is wrong in a file or in what was typed, and what.
extension type WrongLine(Json json) {
  /// Counted from 1.
  int? get line => json['line'];
  String get message => json['message'];
}

extension type const Layer(Json json) {
  /// One of `ways`.
  String get way => json['way'];

  /// One, or the lower and the upper one of a band.
  List<String> get columns => (json['columns'] as List).cast();

  /// A step, or one of its results, such as `forecast.cups`.
  String get from => json['from'];
  String? get name => json['name'];

  /// One of `layerColours`.
  String? get colour => json['colour'];
}

/// A ready-made part with its settings (`crates/engine/src/parts.rs`).
extension type const Show(Json json) {
  String get part => json['part'];

  /// Each is a text, a number, or yes or no.
  Json get settings => json['settings'];
  Show withSettings(Json settings) => Show({...json, 'settings': settings});
}

/// What is on a card.
extension type const Shows(Json json) {
  String? get title => json['title'];
  String? get value => json['value'];
  String? get note => json['note'];
  String? get across => json['across'];
  List<Layer> get draw => listOf(json['draw'], Layer.new);

  /// Instead of a chart made of layers.
  Show? get show => maybe(json['show'], Show.new);
  String? get picture => json['picture'];
  String? get table => json['table'];
  int? get rows => json['rows'];
  String? get text => json['text'];

  /// How the chart looks (`parts/chart/look.dart`), or the name of the result that says it.
  Object? get style => json['style'];

  /// With other values for these fields.
  Shows changed(Json fields) => Shows({...json, ...fields});
}

/// A card as it is in its file.
extension type Shown(Json json) implements Shows {
  int get line => json['line'];
  WrongLine? get mistake => maybe(json['mistake'], WrongLine.new);
}

extension type View(Json json) {
  /// Of its file, without the ending.
  String get name => json['name'];
  String? get title => json['title'];
  String get version => json['version'];
  WrongLine? get mistake => maybe(json['mistake'], WrongLine.new);
  List<Shown> get cards => listOf(json['cards'], Shown.new);
}

const nothingShown = Shows({
  'title': null, 'value': null, 'note': null, 'across': null, 'draw': <Object>[], 'show': null, 'picture': null, 'table': null, 'rows': null, 'text': null, 'style': null,
});

/// Without where it stands in the file, and always in the same order.
Shows showsOf(Shows shows) {
  final show = shows.show;
  return Shows({
    for (final name in nothingShown.json.keys) name: shows.json[name],
    'draw': [for (final layer in shows.draw) _layerOf(layer)],
    'show': show == null ? null : {'part': show.part, 'settings': {for (final name in show.settings.keys.toList()..sort()) name: show.settings[name]}},
  });
}

Json _layerOf(Layer layer) => {'way': layer.way, 'columns': layer.columns, 'from': layer.from, 'name': layer.name, 'colour': layer.colour};

bool isSameCard(Shows one, Shows other) => jsonEncode(showsOf(one)) == jsonEncode(showsOf(other));

/// What two versions of a page have next to each other, without the cards that both have. A card
/// with the same title is the same one, and the rest is new or gone.
typedef Pair = ({Shown? before, Shown? now});

List<Pair> differing(List<Shown> before, List<Shown> now) {
  final left = [...before];
  Shown? pull(bool Function(Shown card) is_) {
    final at = left.indexWhere(is_);
    return at < 0 ? null : left.removeAt(at);
  }

  // First all that are the same, so that none of them is taken for the earlier one of another.
  final open = [for (final card in now) if (pull((one) => isSameCard(one, card)) == null) card];
  return [
    for (final card in open) (before: pull((one) => one.title == card.title), now: card),
    for (final card in left) (before: card, now: null),
  ];
}

/// Where a card is now that was at this place. Somebody can have changed the file since then.
/// Nothing if it is gone or not clear.
int? placeOfCard(List<Shows> cards, int at, Shows before) {
  if (at < cards.length && isSameCard(cards[at], before)) return at;
  final all = [for (final (i, card) in cards.indexed) if (isSameCard(card, before)) i];
  return all.length == 1 ? all.single : null;
}

/// `result` is as the core calls it. Nothing if the step gives only one.
typedef Source = ({Step step, String? result});

/// The step and the result that a name means.
Source? sourceOf(String from, List<Step> steps) {
  final (name, result) = _split(from);
  final step = steps.where((step) => step.name == name).firstOrNull;
  return step == null ? null : (step: step, result: result);
}

/// The step in a name such as `forecast.cups`.
String stepIn(String from) => _split(from).$1;

(String, String?) _split(String from) {
  final dot = from.indexOf('.');
  return dot < 0 ? (from, null) : (from.substring(0, dot), from.substring(dot + 1));
}

/// Whether there is a result to show now.
bool isThere(Source source) {
  final (:step, :result) = source;
  return step.kind == 'data' || step.results.any((own) => (result == null || own.name == result) && (own.isThere || own.isOld));
}

/// All that a card shows, by name.
List<String> usedBy(Shows shows) {
  final show = shows.show, style = shows.style;
  final all = [
    shows.value, shows.picture, shows.table, for (final layer in shows.draw) layer.from, if (show != null) ...resultsOf(show), if (style is String) style,
  ];
  return {for (final name in all) if (name != null && name.isNotEmpty) name}.toList();
}

/// All that the project says about what a card shows. While that is the same, the card is too.
String saidFor(Shows shows, Project state) {
  final steps = state.steps ?? const <Step>[];
  return jsonEncode([
    for (final name in usedBy(shows))
      if (sourceOf(name, steps)?.step case final step?) [step.json, if (step.kind == 'data') state.looks] else null,
  ]);
}

/// The results that a part reads. One that compares two of them has no `from`. A test of the engine
/// checks that every part keeps to these names.
List<String> resultsOf(Show show) {
  final settings = show.settings, isOne = settings.containsKey('from') || settings.containsKey('images');
  return [
    for (final name in [...isOne ? const ['from', 'with'] : const ['before', 'after'], 'images'])
      if (settings[name] case final String result when result.isNotEmpty) result,
  ];
}

/// Changes whenever the result of the step can be another one. A run that goes on changes
/// nothing yet. `looks` is that of the project.
String versionOf(Step step, int looks) => jsonEncode([
  step.name,
  step.kind == 'data' ? looks : [step.standing.ranAt ?? step.standing.is_, step.old, step.rows, step.json['results']],
]);

/// `is_` is `value` with its words, `wrong` with why there is none, or `soon`. An empty value has no words.
typedef Found = ({String is_, String? words});

/// The large value: a result that is one, or a table with only one.
Found valueOf(Source source) {
  final (:step, :result) = source;
  final results = step.results, name = result ?? results.firstOrNull?.name;
  final look = step.looks.where((look) => look.result == name).firstOrNull;
  if (look != null) return (is_: 'value', words: valueWords(look));
  final isTable = results.any((own) => own.name == name && own.shows == 'rows');
  return isTable && step.rows != null ? (is_: 'wrong', words: 'is a table. A large value needs one row with one column') : (is_: 'soon', words: null);
}

/// What a file with the chart of a card is called, if the card has one.
String? savesAs(Shows shows) => shows.draw.isNotEmpty || shows.show != null ? shows.title ?? shows.show?.part ?? 'chart' : null;

/// What can be chosen for one place on a card, as it is written in the file. `fits` is `value`,
/// `table`, `picture` or `images`.
List<String> sourcesFor(String fits, List<Step> steps) =>
    // SQL that runs inside another step has no result of its own.
    resultsFor(fits, [for (final step in steps) if (step.standing.is_ != 'inside') step]);

/// The same, also of steps without a result of their own.
List<String> resultsFor(String fits, List<Step> steps) {
  bool isFitting(Result result) => switch (fits) {
    'value' => result.type == 'value' || result.type == 'choice' || result.shows == 'rows',
    // Not a drawing in SVG, which can hold a program.
    'images' => result.type == 'folder' || (result.shows == 'picture' && result.type != 'svg'),
    'table' => result.shows == 'rows',
    _ => result.shows == 'picture',
  };
  return [
    for (final step in steps)
      if (step.results case final results)
        for (final result in results) if (isFitting(result)) results.length == 1 ? step.name : '${step.name}.${result.name}',
  ];
}

typedef Column = ({String name, String type});

final _time = RegExp('^(DATE|TIMESTAMP)');
bool isTime(Column column) => _time.hasMatch(column.type);
bool isNumber(Column column) => kindOf(column.type).isNumber;

/// The columns to begin with: time from left to right, and the first number that is not it.
({String? across, String? number}) firstColumns(List<Column> columns) {
  final across = columns.where(isTime).firstOrNull ?? columns.where((one) => !isNumber(one)).firstOrNull ?? columns.firstOrNull;
  final number = columns.where((one) => one != across && isNumber(one)).firstOrNull ?? columns.where(isNumber).firstOrNull;
  return (across: across?.name, number: number?.name);
}

/// Gives a layer the columns that it does not have yet. What somebody wrote stays, also if it is
/// not there now, unless they chose another table.
Layer fillColumns(Layer layer, List<Column> known, {required bool isOther}) {
  final number = firstColumns(known).number ?? '', columns = layer.columns;
  // As in SQL, capital letters do not matter.
  bool isKnown(String name) => known.any((one) => one.name.toLowerCase() == name.toLowerCase());
  return Layer({
    ...layer.json,
    'columns': [
      for (var i = 0; i < (layer.way == 'band' ? 2 : 1); i++)
        if (columns.elementAtOrNull(i) case final name? when name.isNotEmpty && (!isOther || isKnown(name))) name else number,
    ],
  });
}

/// Whether a layer says enough to be drawn.
bool isWhole(Layer layer) =>
    layer.from.isNotEmpty && layer.columns.length == (layer.way == 'band' ? 2 : 1) && layer.columns.every((column) => column.isNotEmpty);

/// Without what nobody finished, so that the file has only what says something.
Shows finished(Shows shows) {
  String? text(String? text) => text == null || text.trim().isEmpty ? null : text;
  final draw = [for (final layer in shows.draw) if (isWhole(layer)) {...layer.json, 'name': text(layer.name)}], hasLayers = draw.isNotEmpty;
  return Shows({
    'title': text(shows.title),
    'value': text(shows.value),
    'note': text(shows.note),
    'across': hasLayers ? text(shows.across) : null,
    'draw': draw,
    'show': hasLayers ? null : shows.json['show'],
    'picture': text(shows.picture),
    'table': text(shows.table),
    'rows': text(shows.table) == null ? null : shows.rows,
    'text': text(shows.text),
    // It is about a chart.
    'style': !hasLayers && shows.show == null ? null : shows.style,
  });
}

bool saysNothing(Shows shows) =>
    shows.value == null && shows.draw.isEmpty && shows.show == null && shows.picture == null && shows.table == null && shows.text == null;
