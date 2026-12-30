// Small charts of a few columns, each against each other. Where a column meets itself, bars say how
// often which numbers come in it.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// Of one small chart, and from one to the next.
const _high = 70.0, _room = 6.0;

/// Between its edge and what is in it, and the same above its bars, where its name stands.
const _edge = 6.0, _top = 20.0;

Drawing pairsOf(Chart chart, Mark mark, Paper paper, double width) {
  final up = chart.up, finish = chart.finish, columns = [for (final one in mark.items('columns')) (name: one.name, bins: itemsIn(one.json['bins']))], many = columns.length;
  if (columns.isEmpty) return nothing;
  final rows = [for (final row in mark.json['rows'] as List) gapsIn(row)];
  final wide = (width - _room * (many - 1)) / many, colour = inkOf(chart.series[mark.series].colour);
  final written = finish.format == null ? placeWords : numberFormat(finish.format!);
  // They can have other names than in the table.
  final given = up.isWords ? up.words : const <String>[], names = [for (final (i, one) in columns.indexed) i < given.length ? given[i] : one.name];
  Box boxOf(int up, int across) => boxAt(across * (wide + _room), up * (_high + _room), wide, _high);

  /// From the smallest to the largest number of a column.
  Scale along(int column, double from, double to) => scaleOf(columns[column].bins.first.from, columns[column].bins.last.to, from, to);
  final places = [for (var up = 0; up < many; up++) for (var across = 0; across < many; across++) (up: up, across: across, box: boxOf(up, across))];

  final bars = [
    for (final (i, (name: _, :bins)) in columns.indexed)
      () {
        final box = boxOf(i, i), xOf = along(i, box.x + _edge, box.x + wide - _edge);
        final high = scaleOf(0, most(bins.map((bin) => bin.value)), 0, _high - _top - _edge / 2);
        return [
          for (final bin in bins)
            if (high(bin.value) case final tall) (bin: bin, box: boxAt(xOf(bin.from) + 0.5, box.y + _high - _edge / 2 - tall, math.max(1, xOf(bin.to) - xOf(bin.from) - 1), tall)),
        ];
      }(),
  ];
  final dots = {
    for (final (:up, :across, :box) in places)
      if (up != across)
        (up, across): () {
          final xOf = along(across, box.x + _edge, box.x + wide - _edge), yOf = along(up, box.y + _high - _edge, box.y + _edge);
          return [for (final row in rows) if ((row[across], row[up]) case (final x?, final y?)) (at: (x: xOf(x), y: yOf(y)), x: x, y: y)];
        }(),
  };
  return Plot(
    width: width, height: many * (_high + _room) - _room,
    shapes: [
      Drawn('wells', [for (final one in places) block(one.box)].join(), colour: colour),
      Drawn('bars', [for (final own in bars) for (final (:bin, :box) in own) if (bin.value > 0) block(box)].join(), colour: colour),
      Drawn('specks', dotsPath([for (final own in dots.values) for (final one in own) one.at]), colour: colour),
    ],
    labels: [
      for (final (i, name) in names.indexed) Label(boxOf(i, i).x + _edge, boxOf(i, i).y + 14, paper.cutTo(name, wide - 2 * _edge), 'start', isClear: true),
    ],
    // From one small chart to the next, and in each from left to right.
    hits: () => [
      for (final (:up, :across, box: around) in places)
        if (up == across)
          for (final (:bin, :box) in bars[up])
            Hit(
              area: boxAt(box.x, around.y, box.wide, _high), at: topOf(box), choose: () => ChosenBox(box),
              tell: () => (head: '${names[up]} ${written(bin.from)} to ${written(bin.to)}', rows: factsOf(bin.said)),
            )
        else
          for (final (:at, :x, :y) in inOrder(dots[(up, across)]!, (a, b) => a.at.x.compareTo(b.at.x)))
            Hit(at: at, choose: () => ChosenDot(colour), tell: () => (head: '${names[across]} ${written(x)}', rows: [fact(names[up], written(y))])),
    ],
  );
}
