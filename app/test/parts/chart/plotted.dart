// A plot as the page would write it into a file, to hold one against the other: `page.json` has what
// the page answered for many charts.

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/themes/dark.dart';
import 'package:cakrawala_app/look/themes/light.dart';
import 'package:cakrawala_app/parts/chart/closer.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/look.dart';
import 'package:cakrawala_app/parts/chart/numbers.dart';
import 'package:cakrawala_app/parts/chart/paper.dart';
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:cakrawala_app/parts/chart/pointer.dart';
import 'package:cakrawala_app/parts/chart/words.dart';

final night = Paper(dark.colours), day = Paper(light.colours);

Json boxOf(Box box) => {'x': box.x, 'y': box.y, 'wide': box.wide, 'high': box.high};
Json saidOf(Said said) => said.json;
Json partJson(Part part) => {'from': part.from, 'to': part.to, 'up': {'from': part.up.from, 'to': part.up.to, 'ticks': part.up.ticks}};
Json toldOf(Told told) => {
  'head': told.head,
  'rows': [for (final (:name, :words, :colour) in told.rows) {'name': name, 'words': words, 'colour': ?colour}],
};
Json shapeOf(Shape shape) => switch (shape) {
  Drawn(:final kind, :final path, :final colour, :final thick, :final window) => {
    'is': kind, 'path': path, if (colour != '') 'colour': colour, 'thick': ?thick, if (window != null) 'window': boxOf(window),
  },
  CellShape(:final box, :final paint, :final words) => {'is': 'cell', 'box': boxOf(box), 'fill': paint.fill, 'ink': paint.ink, 'words': words},
  Cloud(:final colour, :final spots) => {'is': 'cloud', 'colour': colour, 'spots': spots},
  FieldShape(:final across, :final up, :final fills) => {'is': 'field', 'across': across, 'up': up, 'fills': fills},
};
Json labelOf(Label label) => {
  'x': label.x, 'y': label.y, 'words': label.words, 'anchor': label.anchor,
  if (label.isClear) 'isClear': true, if (label.isOver) 'isOver': true, if (label.isCalm) 'isCalm': true, 'ink': ?label.ink,
};
Json chosenOf(Chosen chosen) => switch (chosen) {
  ChosenPlace(:final spots) => {'is': 'place', 'spots': [for (final (:x, :y, :colour) in spots) {'x': x, 'y': y, 'colour': colour}]},
  ChosenBox(:final box) => {'is': 'box', 'box': boxOf(box)},
  ChosenPath(:final path) => {'is': 'path', 'path': path},
  ChosenDot(:final colour) => {'is': 'dot', 'colour': colour},
  ChosenLit(:final shapes, :final labels) => {'is': 'lit', 'shapes': shapes.map(shapeOf).toList(), 'labels': labels.map(labelOf).toList()},
};

/// All of a plot, with as many of its hits as the page wrote down.
Object plotJson(Drawing drawing, [List<int>? wanted]) {
  if (drawing case Empty(:final why)) return why;
  final plot = drawing as Plot, awake = Awake(plot), hits = awake.hits;
  return {
    'width': plot.width, 'height': plot.height, 'right': plot.right, 'top': plot.top, 'bottom': plot.bottom, 'reach': plot.reach, 'lines': plot.lines,
    if (plot.window != null) 'window': boxOf(plot.window!), 'opacity': ?plot.opacity, 'says': ?plot.says,
    if (plot.key case (:final wide, :final path, :final colour, :final words, :final isDashed)) 'key': {'wide': wide, 'path': path, 'colour': colour, 'words': words, if (isDashed) 'isDashed': true},
    'labels': plot.labels.map(labelOf).toList(), 'shapes': plot.shapes.map(shapeOf).toList(), 'many': hits.length,
    'hits': [
      for (final i in wanted ?? const <int>[])
        if (i < hits.length)
          if (hits[i] case final hit)
            {
              'i': i, 'area': hit.area == null ? null : boxOf(hit.area!), 'at': {'x': hit.at.x, 'y': hit.at.y}, 'isBelow': ?hit.isBelow?.call(),
              'chosen': chosenOf(hit.chosen), 'told': toldOf(hit.tell()), if (hit.row case (final at, final value)) 'row': [at, value], 'size': ?hit.on?.size,
            },
    ],
    if (plot.partOf case final partOf?)
      'parts': [
        for (final (one, other) in const [(0.2, 0.7), (0.0, 0.5), (0.45, 0.55), (0.0, 1.0)])
          if (partOf(one * plot.width, other * plot.width) case final part) part == null ? null : partJson(part),
      ],
    'newest': plot.newest().map(saidOf).toList(),
    'found': [for (var i = 0; i < 13 * 9; i++) awake.find(i % 13 / 12 * plot.width, i ~/ 13 / 8 * plot.height)],
  };
}

Chart chartIn(Object? json) => Chart(_withTints(json as Json));
Json _withTints(Json chart) {
  final finish = chart['finish'] as Json?, tints = finish?['tints'] as Json?;
  if (tints == null) return chart;
  return {...chart, 'finish': {...finish!, 'tints': <int, String>{for (final MapEntry(:key, :value) in tints.entries) int.parse(key): value as String}}};
}

/// What this app says where the page wrote down its answer.
Object? answerOf(Json one) {
  switch (one['is']) {
    case 'look':
      return styled(Figure(one['figure'] as Json), ChartLook(one['look'] as Json), isShared: one['isShared'] == true).json;
    case 'closer':
      final Json part = one['part'], up = part['up'];
      double number(Object? value) => (value as num).toDouble();
      return closerTo(chartIn(one['chart']), (from: number(part['from']), to: number(part['to']), up: (from: number(up['from']), to: number(up['to']), ticks: numbersIn(up['ticks'])))).json;
  }
  final out = one['out'], isLight = '${one['from']}'.startsWith('light ');
  return plotJson(
    plotOf(
      chartIn(one['chart']), isLight ? day : night, (one['width'] as num).toDouble(), (one['height'] as num).toDouble(),
      hidden: {...(one['hidden'] as List).cast()}, now: DateTime.fromMillisecondsSinceEpoch(one['now'], isUtc: true),
    ),
    out is Map ? [for (final hit in out['hits'] as List) (hit as Map)['i'] as int] : null,
  );
}

final _number = RegExp(r'-?\d+(?:\.\d+)?(?:e[+-]?\d+)?');

/// Where two answers differ, or nothing. The last digits of a sum can be others, and so a number
/// with one digit can be rounded the other way.
String? differenceOf(Object? mine, Object? page, String at) {
  // What is not so is left out by one and written by the other.
  bool isNothing(Object? one) => one == null || one == false || one == '';
  if (isNothing(mine) && isNothing(page)) return null;
  if (mine is num && page is num) {
    return (mine - page).abs() <= 1e-6 * (1 + page.abs()) ? null : '$at: $mine and not $page';
  }
  if (mine is List && page is List) {
    if (mine.length != page.length) return '$at: ${mine.length} and not ${page.length}: $mine and not $page';
    for (var i = 0; i < mine.length; i++) {
      if (differenceOf(mine[i], page[i], '$at[$i]') case final found?) return found;
    }
    return null;
  }
  if (mine is Map && page is Map) {
    Object? of(Map map, Object? name) => map[name] ?? (name is String && int.tryParse(name) != null ? map[int.parse(name)] : null);
    for (final name in {...mine.keys.map((key) => '$key'), ...page.keys.cast<String>()}) {
      if (differenceOf(of(mine, name), of(page, name), '$at.$name') case final found?) return found;
    }
    return null;
  }
  if (mine is String && page is String && at.endsWith('path') && mine != page) {
    if (mine.replaceAll(_number, '0') != page.replaceAll(_number, '0')) return '$at: $mine and not $page';
    final ours = _number.allMatches(mine).toList(), theirs = _number.allMatches(page).toList();
    for (var i = 0; i < ours.length; i++) {
      if ((double.parse(ours[i][0]!) - double.parse(theirs[i][0]!)).abs() > 0.1001) return '$at: $mine and not $page';
    }
    return null;
  }
  return mine == page ? null : '$at: $mine and not $page';
}

/// Shown as numbers with few digits.
String roughly(double value) => plain(short(value));
