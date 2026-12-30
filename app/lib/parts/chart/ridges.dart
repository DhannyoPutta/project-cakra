// Curves below each other, each a little over the one above.

import 'dart:math' as math;

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// From one row to the next, and how high the highest curve is.
const _row = 17.0, _highest = 30.0, _below = 22.0, _thick = 1.5;

Drawing ridgesOf(Chart chart, Mark mark, Paper paper, double width) {
  final across = chart.across, up = chart.up, finish = chart.finish, own = chart.series[mark.series].colour, tints = finish.tints;
  final ridges = [for (final one in mark.items('ridges')) (up: one.up, points: pointsIn(one.json['points']), item: one)];
  if (!up.isWords || !across.isNumber || ridges.isEmpty) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!), names = up.words;
  final left = math.min(width * 0.35, math.max(32.0, paper.widestOf(names) + 12)), wide = width - left;
  final ats = [for (final (at, _) in ridges.first.points) at], from = ats.first, to = ats.last, xOf = scaleOf(from, to, left, width);
  final top = most([for (final one in ridges) for (final (_, height) in one.points) height!]), highest = top == 0 ? 1.0 : top;

  /// Where each row stands.
  double baseOf(int at) => _highest + 4 + at * _row;
  final bottom = baseOf(names.length - 1);
  return Plot(
    width: width, height: bottom + _below, bottom: bottom,
    shapes: [
      for (final (:up, :points, item: _) in inOrder(ridges, (one, other) => one.up - other.up))
        ...() {
          final colour = inkOf(tints?[up] ?? own), base = baseOf(up), line = linePath(points, xOf, (height) => base - height / highest * _highest);
          return [Drawn('boxes', '${line}L${plain(width)},${plain(base)}L${plain(left)},${plain(base)}Z', colour: colour), Drawn('line', line, colour: colour, thick: _thick)];
        }(),
    ],
    labels: [
      for (final (i, words) in names.indexed) Label(0, baseOf(i), paper.cutTo(words, left - 8), 'start'),
      for (final label in belowOf(across, ats, paper, from: from, to: to, slot: wide, right: wide, y: bottom + _below - 4, middleOf: (at) => xOf(at) - left, placeOf: wordsAt(across, ats)))
        label.movedBy(left),
    ],
    hits: () => [
      for (final (:up, points: _, :item) in ridges)
        Hit(
          area: boxAt(0, baseOf(up) - _row, width, _row), at: (x: (left + width) / 2, y: baseOf(up) - _row), choose: () => ChosenBox(boxAt(left, baseOf(up) - _row, wide, _row)),
          tell: () => (head: wordIn(names, up), rows: factsOf(item.said, written)),
        ),
    ],
    newest: () => [Said.of('', wordIn(names, ridges.last.up)), ...ridges.last.item.said.take(2)],
  );
}
