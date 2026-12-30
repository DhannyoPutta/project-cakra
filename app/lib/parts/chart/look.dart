// Puts the look that a person or a step wants on a chart (D54). What each setting means stands in
// the engine (`crates/engine/src/parts/look.rs`), which also checks them. This only changes the
// figure, so every part gets a look from the same place.

import '../../core/door.dart';
import 'figure.dart';
import 'marked.dart';
import 'numbers.dart';
import 'sheet.dart';
import 'words.dart';

/// A place is a number, or a word or a time as somebody writes it.
typedef Place = Object;

/// - `colours`, `names` and `marks` (a sign) by the name of a series or a word, `order`, `dashes`.
/// - `up` and `across`: `from`, `to`, `name`, `ticks`, `scale` (`even` or `log`), `format`.
/// - `lines`: `at` or `across`, name, colour. `areas`: from and to, or two places `across`, name, colour.
///   `notes`: across, up, text.
/// - `amounts`, and as in `Finish`: `format`, `values`, `legend`, `grid`, `height`, `thick`, `opacity`.
extension type const ChartLook(Json json) {
  Map<String, String> _words(String name) => {for (final MapEntry(:key, :value) in ((json[name] as Json?) ?? const {}).entries) key: value as String};
  Map<String, Paint> get colours => _words('colours');
  Map<String, String> get names => _words('names');
  Map<String, String> get marks => _words('marks');
  List<String> get order => ((json['order'] as List?) ?? const []).cast();
  List<String> get dashes => ((json['dashes'] as List?) ?? const []).cast();
  Json get up => (json['up'] as Json?) ?? const {};
  Json get across => (json['across'] as Json?) ?? const {};
  List<Json> _all(String name) => ((json[name] as List?) ?? const []).cast();
  List<Json> get lines => _all('lines');
  List<Json> get areas => _all('areas');
  List<Json> get notes => _all('notes');
  Amounts? get amounts => json['amounts'] == null ? null : Amounts(json['amounts'] as Json);
  String? get legend => json['legend'];
  String? get format => json['format'];
}

/// The figure with this look. `isShared` is one for several charts, which can have names that are
/// not in this one.
Figure styled(Figure figure, ChartLook look, {bool isShared = false}) {
  final missed = <String>{};
  List<String> unknown(Iterable<String> known) => isShared || missed.isEmpty ? const [] : ['nothing here is called ${_listed(missed, 'or')}${_fewOf(known)}'];
  switch (figure.is_) {
    case 'nothing':
      return figure;
    case 'number':
      return Figure({...figure.json, 'format': ?look.format});
    case 'table':
      final sheet = Sheet(figure.json);
      final (sheet: next, :isLess) = styledSheet(sheet, look, missed);
      final known = [for (final one in sheet.heads) one.name, for (final one in sheet.rows) one.name].where((name) => name != '');
      return Figure({
        ...figure.json, ...next.json, if (isLess) 'now': const [],
        'left_out': [...figure.leftOut, if (isLess) 'only some are shown', ...unknown(known)],
      });
    case 'text' || 'images':
      final (figure: next, :known) = styledMarks(figure.json, look, missed);
      return Figure({...next, 'left_out': [...figure.leftOut, ...unknown(known)]});
  }
  final all = Chart(figure.json);
  final (:chart, :isLess) = _picked(all, look, missed);
  final (chart: done, :leftOut) = _drawnOn(_named(_coloured(chart, look, missed), look.names, missed), look, missed);
  final words = [..._wordsOf(all.across), ..._wordsOf(all.up)], series = all.series;
  return Figure({
    ...done.json,
    'finish': {...done.finish.json, for (final name in const ['height', 'grid', 'legend', 'values', 'thick', 'opacity', 'format']) name: ?look.json[name]},
    // What was found out about all of it is not true for a part.
    if (isLess) 'now': const [],
    'left_out': [
      ...figure.leftOut, if (isLess) 'only some are shown', ...leftOut,
      // What the groups are called, because that can be different from what stands in the file.
      ...unknown([...words, if (series.length > 1 || words.isEmpty) for (final one in series) one.name]),
    ],
  });
}

String _listed(Iterable<String> names, String last) {
  final all = [for (final name in names) '“$name”'];
  return all.length > 1 ? '${all.take(all.length - 1).join(', ')} $last ${all.last}' : all.join();
}

/// So many names still help whoever wrote another one.
const _few = 6;
String _fewOf(Iterable<String> names) {
  final all = names.toSet();
  return all.isNotEmpty && all.length <= _few ? ', only ${_listed(all, 'and')}' : '';
}

List<String> _wordsOf(Scaled axis) => axis.isWords ? axis.words : const [];

/// Only the series and words that `order` has, in that order.
({Chart chart, bool isLess}) _picked(Chart figure, ChartLook look, Set<String> missed) {
  final order = look.order.toSet(), own = figure.series;
  final ways = [_wordsOf(figure.across), _wordsOf(figure.up), [for (final one in own) one.name]];
  missed.addAll(order.where((name) => !ways.any((words) => words.contains(name))));

  /// The old places in their new order. All of them, if none is meant.
  List<int> placesOf(List<String> words) {
    final places = [for (final name in order) if (words.contains(name)) words.indexOf(name)];
    return places.isNotEmpty ? places : [for (var i = 0; i < words.length; i++) i];
  }

  final [first, up, series] = ways.map(placesOf).toList();
  final across = figure.across.isWords ? _wordsBetween(first, ways[0], look.across, missed) : first, next = [across, up, series];
  final isSame = [for (final (i, places) in next.indexed) places.length == ways[i].length && places.indexed.every((one) => one.$1 == one.$2)].every((one) => one);
  if (isSame) return (chart: figure, isLess: false);
  Json cut(Scaled axis, List<int> places) => axis.isWords ? {...axis.json, 'words': [for (final at in places) axis.words[at]]} : axis.json;

  /// Things that have a series each, with its new place and without those that have none any more.
  List<Json> bySeries(Mark mark, String name) => [
    for (final one in mark.items(name)) if (series.indexOf(one.series) case final at when at >= 0) {...one.json, 'series': at},
  ];
  final marks = <Mark>[];
  for (var mark in figure.marks) {
    if (mark.hasSeries) {
      final at = series.indexOf(mark.series);
      if (at < 0) continue;
      mark = Mark({...mark.json, 'series': at});
    }
    switch (mark.is_) {
      case 'slices':
        marks.add(Mark({...mark.json, 'slices': inOrder(bySeries(mark, 'slices'), (a, b) => (a['series'] as int) - (b['series'] as int))}));
        continue;
      case 'links':
        mark = Mark({...mark.json, 'knots': bySeries(mark, 'knots')});
      case 'tree':
        mark = Mark({...mark.json, 'nodes': [
          for (final one in mark.items('nodes')) if (one.maybe('series') case final own) {...one.json, 'series': own != null && series.contains(own.toInt()) ? series.indexOf(own.toInt()) : null},
        ]});
    }
    marks.addAll(movedMark(mark, figure.across.isWords ? across : null, figure.up.isWords ? up : null));
  }
  // Bars stand in the order of their marks. What has no series stays behind them.
  int placeOf(Mark mark) => mark.hasSeries ? mark.series : series.length;
  return (
    chart: Chart({
      ...figure.json, 'across': cut(figure.across, across), 'up': cut(figure.up, up), 'series': [for (final at in series) own[at].json],
      'marks': [for (final mark in inOrder(marks, (one, other) => placeOf(one) - placeOf(other))) mark.json],
    }),
    isLess: next.indexed.any((one) => one.$2.length < ways[one.$1].length),
  );
}

/// The words from one to another, wherever they stand now.
List<int> _wordsBetween(List<int> places, List<String> words, Json ends, Set<String> missed) {
  int placeOf(Object? word, int other) {
    if (word == null) return other;
    final name = word is num ? plain(word.toDouble()) : '$word', at = places.indexWhere((place) => words[place] == name);
    if (at < 0) missed.add(name);
    return at < 0 ? other : at;
  }

  final from = placeOf(ends['from'], 0), to = placeOf(ends['to'], places.length - 1) + 1;
  return from < to ? places.sublist(from, to) : places;
}

/// The same mark where the words of an axis are now.
List<Mark> movedMark(Mark mark, List<int>? across, List<int>? up) {
  if (across == null && up == null) return [mark];
  Map<int, int>? newOf(List<int>? places) => places == null ? null : {for (final (i, at) in places.indexed.toList().reversed) at: i};
  final right = newOf(across), down = newOf(up);
  double to(Map<int, int>? places, double at) {
    if (places == null) return at;
    // A point can stand a little beside its word.
    final next = places[rounded(at)];
    return next == null ? -1 : next + at - rounded(at);
  }

  /// Things in another order, without those whose word is gone.
  Mark moved(String name, String by, Map<int, int>? places, {bool isSorted = false}) {
    final own = [for (final one in mark.items(name)) if (to(places, one.number(by)) case final at when at >= 0) (at: at, json: {...one.json, by: at})];
    return Mark({...mark.json, name: [for (final one in isSorted ? inOrder(own, (a, b) => a.at.compareTo(b.at)) : own) one.json]});
  }

  /// The same for what goes from one to another one.
  List<Json> links(String name) => [
    for (final one in mark.items(name)) if ((to(down, one.from), to(down, one.to)) case (final from, final to) when from >= 0 && to >= 0) {...one.json, 'from': from, 'to': to},
  ];
  List pick(Object? all) => across == null ? all as List : [for (final at in across) (all as List)[at]];
  switch (mark.is_) {
    case 'area' || 'line' || 'bars' || 'dots':
      final points = mark.json['points'] as List, isDots = mark.is_ == 'dots';
      // What belongs to each point goes with it.
      final kept = inOrder([for (final (i, point) in points.indexed) if (to(right, ((point as List)[0] as num).toDouble()) case final at when at > -0.5) (i: i, at: at)], (a, b) => a.at.compareTo(b.at));
      List own(Object? all) => [for (final (:i, at: _) in kept) (all as List)[i]];
      return [
        Mark({
          ...mark.json, 'points': [for (final (:i, :at) in kept) [at, ...(points[i] as List).skip(1)]],
          for (final name in const ['rows', 'names', 'said']) if (mark.json[name] case final all?) name: own(all),
          if (isDots) 'homes': own(mark.json['homes'] ?? points),
        }),
      ];
    case 'boxes' || 'falls':
      return [moved(mark.is_, 'at', right, isSorted: true)];
    case 'lengths' || 'drops' || 'stages':
      return [moved('lengths', 'up', down, isSorted: true)];
    case 'estimates' || 'ridges' || 'swarms':
      return [moved(mark.is_, 'up', down, isSorted: true)];
    case 'moves' || 'tiles' || 'reaches' || 'spans':
      return [moved(mark.is_, 'up', down)];
    case 'streams':
      return [Mark({...moved('places', 'up', down).json, 'streams': links('streams')})];
    case 'links':
      return [Mark({...moved('knots', 'up', down).json, 'links': links('links')})];
    case 'bubbles':
      return [moved('bubbles', 'at', right)];
    case 'bands':
      return [Mark({...mark.json, 'bands': [for (final one in mark.items('bands')) {...one.json, 'empty': pick(one.json['empty'])}]})];
    case 'threads':
      return [Mark({...mark.json, for (final name in const ['ends', 'middles', 'numbers']) name: pick(mark.json[name]), 'lines': [for (final line in mark.json['lines'] as List) pick(line)]})];
    case 'ranks':
      return [
        Mark({...mark.json, 'ranks': [
          for (final one in moved('ranks', 'up', down).items('ranks'))
            if (inOrder([
              for (final (i, (at, place)) in pointsIn(one.json['points']).indexed) if (to(right, at) case final at when at >= 0) (at: at, place: place, said: (one.json['said'] as List)[i]),
            ], (a, b) => a.at.compareTo(b.at)) case final kept)
              {...one.json, 'points': [for (final (:at, :place, said: _) in kept) [at, place]], 'said': [for (final one in kept) one.said]},
        ]}),
      ];
    case 'cells':
      return [
        Mark({...mark.json, 'cells': [
          for (final one in mark.items('cells'))
            if ((to(right, one.number('across')), to(down, one.number('up'))) case (final across, final up) when across >= 0 && up >= 0) {...one.json, 'across': across, 'up': up},
        ]}),
      ];
    case 'rule' when mark.isUpright:
      final at = to(right, mark.at);
      return [if (at >= 0) Mark({...mark.json, 'at': at})];
  }
  return [mark];
}

/// Colours, dashes and marks, each by the name of a series. A colour can also be for one word.
Chart _coloured(Chart chart, ChartLook look, Set<String> missed) {
  final series = [for (final one in chart.series) {...one.json}], words = _wordsOf(chart.up.isWords ? chart.up : chart.across), tints = <int, Paint>{};
  // Lines through places are named by the words, and the series only say who climbed or fell.
  final isPlain = series.length == 1 || chart.marks.any((mark) => mark.is_ == 'ranks');
  bool change(String name, String what, Object to) {
    final own = series.where((one) => one['name'] == name).firstOrNull;
    own?[what] = to;
    return own != null;
  }

  for (final MapEntry(key: name, value: colour) in look.colours.entries) {
    if (change(name, 'colour', colour)) continue;
    // With several series, the colour already says which one it is.
    isPlain && words.contains(name) ? tints[words.indexOf(name)] = colour : missed.add(name);
  }
  for (final name in look.dashes) {
    if (!change(name, 'is_dashed', true)) missed.add(name);
  }
  for (final MapEntry(key: name, value: sign) in look.marks.entries) {
    if (!change(name, 'sign', sign)) missed.add(name);
  }
  return Chart({...chart.json, 'series': series, 'finish': {...chart.finish.json, 'tints': tints}});
}

final _taken = RegExp(r'^(average|median|smallest|largest) (.+)$', dotAll: true);

Chart _named(Chart chart, Map<String, String> names, Set<String> missed) {
  if (names.isEmpty) return chart;
  final used = <String>{};

  /// A word of the data only has another name if somebody gave one to all of it.
  String wordOf(String name) {
    if (!names.containsKey(name)) return name;
    used.add(name);
    return names[name]!;
  }

  // Several groups are named by the data. A range beside them is not one of them.
  final groups = {for (final mark in chart.marks) if (mark.hasSeries && mark.is_ != 'area') mark.series}, across = _wordsOf(chart.across), up = _wordsOf(chart.up);
  final said = {...across, ...up, if (groups.length > 1) for (final (i, one) in chart.series.indexed) if (groups.contains(i)) one.name};
  String nameOf(String name) {
    if (names.containsKey(name) || said.contains(name)) return wordOf(name);
    // What is taken of a column, and a range from one column to another.
    final found = _taken.firstMatch(name);
    if (found != null && names.containsKey(found[2])) return '${found[1]} ${nameOf(found[2]!)}';
    final ends = name.split(' to ');
    return ends.length == 2 && ends.every(names.containsKey) ? ends.map(nameOf).join(' to ') : name;
  }

  Json axis(Scaled one) => {...one.json, 'name': one.name == null ? null : nameOf(one.name!), if (one.isWords) 'words': one.words.map(wordOf).toList()};
  final next = <String, dynamic>{
    ...chart.json, 'across': axis(chart.across), 'up': axis(chart.up),
    'now': [for (final Said(:name, :value) in saidIn(chart.json['now'])) {'name': nameOf(name), 'value': value is String ? wordOf(value) : value}],
    'series': [for (final one in chart.series) {...one.json, 'name': nameOf(one.name)}],
    'marks': [
      for (final mark in chart.marks)
        <String, dynamic>{
          ...mark.json,
          if (mark.ramp case final ramp?) 'ramp': {...ramp.json, 'name': nameOf(ramp.name)},
          ...switch (mark.is_) {
            'cells' => {'cells': [for (final one in mark.items('cells')) {...one.json, 'name': _cellName(one.name, up[one.up], across[one.number('across').toInt()], nameOf)}]},
            'hexagons' || 'slices' => {'name': nameOf(mark.name)},
            'swarms' => {for (final name in const ['adds', 'value']) name: nameOf(mark.json[name])},
            'bubbles' => {'size': nameOf(mark.json['size'])},
            _ => const {},
          },
        },
    ],
  };
  missed.addAll(names.keys.where((name) => !used.contains(name)));
  return Chart(next);
}

/// A cell is called by its row first and mostly by its column last.
String _cellName(String name, String row, String column, String Function(String name) nameOf) {
  if (!name.startsWith(row)) return name;
  final rest = name.substring(row.length);
  return nameOf(row) + (rest.endsWith(' $column') ? rest.substring(0, rest.length - column.length) + nameOf(column) : rest);
}

/// The axes as somebody wants them, and what they draw into the chart.
({Chart chart, List<String> leftOut}) _drawnOn(Chart chart, ChartLook look, Set<String> missed) {
  double? placeOn(Place place) {
    final at = _placeOf(chart.across, place);
    if (at == null) missed.add(place is num ? plain(place.toDouble()) : '$place');
    return at;
  }

  final across = _acrossOf(chart.across, look.across, placeOn), up = _upOf(chart.up, look.up), drawn = <Json>[];
  for (final area in look.areas) {
    final places = (area['across'] as List?)?.map((place) => placeOn(place as Place)).toList();
    if (places != null && places.contains(null)) continue;
    final [from, to] = places ?? [area['from'], area['to']];
    drawn.add({'is': 'zone', 'is_upright': places != null, 'from': from, 'to': to, 'name': area['name'] ?? '', 'colour': area['colour'] ?? 'grey'});
  }
  for (final line in look.lines) {
    final own = line['across'] as Place?, at = own == null ? line['at'] : placeOn(own);
    if (at != null) drawn.add({'is': 'rule', 'is_upright': own != null, 'at': at, 'name': line['name'] ?? '', 'is_own': true, 'colour': ?line['colour']});
  }
  for (final note in look.notes) {
    final at = placeOn(note['across'] as Place);
    if (at != null) drawn.add({'is': 'note', 'at': at, 'up': note['up'], 'text': note['text']});
  }
  final (:marks, :gone) = up.isLog || across.isLog ? _aboveZero(chart.marks, across.isLog, up.isLog) : (marks: chart.marks, gone: const <String>[]);
  return (
    chart: Chart({
      ...chart.json, 'across': across.json, 'up': up.json, 'marks': [for (final mark in marks) _withAmounts(mark, look.amounts), ...drawn],
      'finish': {...chart.finish.json, 'amounts': ?look.json['amounts']},
    }),
    // There is no place for them on such a scale.
    leftOut: [for (final words in gone) '$words not above 0 left out'],
  );
}

/// The strongest and the weakest colour stand for these amounts now.
Json _withAmounts(Mark mark, Amounts? own) {
  final ramp = mark.ramp;
  if (ramp == null || own == null) return mark.json;
  return {
    ...mark.json, 'ramp': {...ramp.json, 'from': own.from ?? ramp.from, 'to': own.to ?? ramp.to},
    if (mark.is_ == 'cells') 'cells': [for (final one in mark.items('cells')) {...one.json, 'amount': ramp.from + one.strength * (ramp.to - ramp.from)}],
  };
}

Scaled _acrossOf(Scaled axis, Json own, double? Function(Place place) placeOn) {
  double? endOf(String name) => axis.isWords || own[name] == null ? null : placeOn(own[name] as Place);
  final ticks = (own['ticks'] as List?)?.map((place) => placeOn(place as Place)).nonNulls.toList();
  return Scaled({
    ...axis.json, if (own['name'] case final name?) ...{'name': name, 'is_named': true}, 'format': ?own['format'], 'ticks': ?ticks,
    if (own['scale'] == 'log' && axis.isNumber) 'is_log': true,
    for (final name in const ['from', 'to']) if (!axis.isWords && own[name] != null) name: endOf(name),
  });
}

Scaled _upOf(Scaled axis, Json own) => !axis.isNumber
    ? axis
    : Scaled({
        ...axis.json, if (own['name'] case final name?) ...{'name': name, 'is_named': true}, if (own['scale'] == 'log') 'is_log': true,
        for (final name in const ['ticks', 'format', 'from', 'to']) name: ?own[name],
      });

final _time = RegExp(r'^(\d{4})-(\d\d)(?:-(\d\d))?(?:[T ](\d\d):(\d\d)(?::(\d\d)(?:\.(\d+))?)?(?:Z|([+-])(\d\d):(\d\d))?)?$');

/// The number that the marks have for a place as somebody writes it.
double? _placeOf(Scaled axis, Place place) {
  if (axis.isWords) {
    final at = axis.words.indexOf(place is num ? plain(place.toDouble()) : '$place');
    return at < 0 ? null : at.toDouble();
  }
  if (axis.isNumber) return place is num ? place.toDouble() : null;
  final found = place is String ? _time.firstMatch(place.trim()) : null;
  // A month needs its day here if there is an hour.
  if (found == null || (found[3] == null && found[4] != null)) return null;
  int part(int i, [int other = 0]) => found[i] == null ? other : int.parse(found[i]!);
  final year = part(1), month = part(2), day = part(3, 1), hour = part(4), minute = part(5), second = part(6);
  if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 24 || minute > 59 || second > 59 || (hour == 24 && minute + second > 0)) return null;
  final time = DateTime.utc(year, month, day, hour, minute, second, part(7) == 0 ? 0 : int.parse(found[7]!.padRight(3, '0').substring(0, 3)));
  // Without a zone, it is taken as it is written, like the times of the project.
  final away = (part(9) * 60 + part(10)) * 60000 * (found[8] == '-' ? -1 : 1);
  return time.month == month || hour == 24 ? (time.millisecondsSinceEpoch - away).toDouble() : null;
}

/// A scale where each step is ten times as large never comes to zero.
({List<Mark> marks, List<String> gone}) _aboveZero(List<Mark> all, bool isAcross, bool isUp) {
  var gone = 0, ranges = 0;
  bool isFine(double at, double? value) {
    final isOut = (isAcross && at <= 0) || (isUp && value != null && value <= 0);
    if (isOut) gone += 1;
    return !isOut;
  }

  /// Also what belongs to each point.
  Mark kept(Mark mark, List<bool> isKept, [List? points]) => Mark({
    ...mark.json, 'points': ?points,
    for (final name in const ['points', 'rows', 'names', 'said', 'homes'])
      if ((name == 'points' ? points ?? mark.json[name] : mark.json[name]) case final List own) name: [for (final (i, one) in own.indexed) if (isKept[i]) one],
  });
  Mark markOf(Mark mark) {
    switch (mark.is_) {
      case 'dots':
        return kept(mark, [for (final (at, value) in mark.points) isFine(at, value)]);
      case 'bubbles' || 'arrows' || 'hexagons':
        return Mark({...mark.json, mark.is_: [for (final one in mark.items(mark.is_)) if (isFine(one.at, one.value)) one.json]});
      case 'bins':
        // One that begins at 0 or below is drawn from where the scale begins.
        final own = mark.items('bins'), bins = [for (final bin in own) if (!isAcross || bin.to > 0) bin.json];
        ranges += own.length - bins.length;
        return Mark({...mark.json, 'bins': bins});
      // A value without a height is a gap, and one without a place is nowhere.
      case 'area':
        return kept(mark, [for (final (at, _) in mark.points) mark.isGuide ? !isAcross || at > 0 : isFine(at, null)]);
      case 'line' || 'bars':
        final points = mark.points;
        return kept(mark, [for (final (at, _) in points) !isAcross || at > 0], [for (final (at, value) in points) [at, isFine(at, value) ? value : null]]);
    }
    return mark;
  }

  final marks = [for (final mark in all) markOf(mark)];
  return (marks: marks, gone: [if (gone > 0) countWords(gone, 'value'), if (ranges > 0) countWords(ranges, 'bar')]);
}
