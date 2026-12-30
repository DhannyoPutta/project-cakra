// A tree on its side: the names on the right, and what is alike meets first on the way to the left.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'threads.dart' show farOf;
import 'words.dart';

/// From one name to the next.
const _row = 20.5, _top = 12.0;

/// From the last name to where the lines of the scale end, and the numbers below that.
const _end = 14.0, _below = 22.0;

/// Between the tree and the names.
const _beside = 12.0, _side = 2.0, _thick = 2.0, _near = 8.0;

Drawing joinsOf(Chart chart, Mark mark, Paper paper, double width) {
  final up = chart.up, finish = chart.finish;
  final joins = [for (final one in mark.items('joins')) (item: one, at: one.at, branches: [for (final branch in itemsIn(one.json['branches'])) (up: branch.number('up'), from: branch.from, colour: branch.colour)])];
  if (!up.isWords || joins.isEmpty) return nothing;
  final names = up.words, written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final right = width - math.min(width * 0.45, paper.widestOf(names)) - _beside, highest = most(joins.map((one) => one.at));
  final Scale xOf = highest > 0 ? scaleOf(highest, 0, _side, right) : (_) => right;
  // A branch can begin in the middle between two others.
  double yOf(double at) => _top + at * _row;
  final bottom = yOf(names.length - 1) + _end, cuts = [for (final mark in chart.marks) if (mark.is_ == 'rule') mark];
  List<Spot> spotsOf(Item one) {
    final [first, second] = itemsIn(one.json['branches']);
    final x = xOf(one.at), y1 = yOf(first.number('up')), y2 = yOf(second.number('up'));
    return [(x: xOf(first.from), y: y1), (x: x, y: y1), (x: x, y: y2), (x: xOf(second.from), y: y2)];
  }

  /// Each part in the colour of its own group, and one after the other, so that none lies on another.
  final parts = [
    for (final (:item, at: _, :branches) in joins)
      if (spotsOf(item) case [final begin, final first, final second, final end]) ...[
        (colour: branches[0].colour, path: 'M${spot(begin.x, begin.y)}H${plain(short(first.x))}'),
        (colour: branches[1].colour, path: 'M${spot(end.x, end.y)}H${plain(short(second.x))}'),
        (colour: item.colour, path: 'M${spot(first.x, first.y)}V${plain(short(second.y))}'),
      ],
  ];
  final ticks = highest > 0 ? ticksIn(0, highest, math.min(5, (right / 45).floor())) : const <double>[];
  final numbers = finish.format == null ? tickWords(ticks) : [for (final tick in ticks) written(tick)];
  String upright(double at) => 'M${plain(short(xOf(at)))},${plain(_side)}V${plain(short(bottom))}';
  return Plot(
    width: width, height: bottom + _below, right: right, top: _side, bottom: bottom, reach: _near,
    key: cuts.isEmpty ? null : (wide: 14, path: 'M0,5H14', colour: 'text', words: cuts.first.name, isDashed: true),
    labels: [
      for (final (i, name) in names.indexed) Label(right + _beside, yOf(i.toDouble()) + 4.5, paper.cutTo(name, width - right - _beside), 'start', isClear: true),
      for (final (i, tick) in ticks.indexed) Label(xOf(tick), bottom + 18, numbers[i], xOf(tick) < 10 ? 'start' : 'middle'),
    ],
    shapes: [
      if (finish.hasGrid) Drawn('upright', ticks.map(upright).join()),
      for (final MapEntry(key: colour, value: own) in grouped(parts, (one) => one.colour).entries) Drawn('line', [for (final one in own) one.path].join(), colour: inkOf(colour), thick: _thick),
      for (final cut in cuts) Drawn('rule', upright(cut.at)),
    ],
    hits: () => [
      for (final (:item, at: _, branches: _) in joins)
        () {
          final spots = spotsOf(item);
          return Hit(
            far: farOf(spots), at: (x: spots[1].x, y: (spots[1].y + spots[2].y) / 2),
            choose: () => ChosenPath('M${[for (final (:x, :y) in spots) spot(x, y)].join('L')}'), tell: () => (head: item.name, rows: factsOf(item.said, written)),
          );
        }(),
      // A long name is cut beside the tree.
      for (final (i, name) in names.indexed)
        () {
          final area = boxAt(right + _beside / 2, yOf(i.toDouble()) - _row / 2, width - right - _beside / 2, _row);
          return Hit(
            area: area, at: (x: area.x, y: area.y), choose: () => ChosenBox(area),
            tell: () {
              // The join where the branch of a name begins.
              final leaf = joins.where((one) => one.branches.any((branch) => branch.from == 0 && branch.up == i)).firstOrNull;
              return (head: name, rows: [if (leaf != null) fact('First meets others at', written(leaf.at))]);
            },
          );
        }(),
    ],
  );
}
