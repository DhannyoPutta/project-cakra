// Two dots in each row with a line between them, such as before and after.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'lengths.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

const _top = 2.0;

/// For the numbers below.
const _below = 22.0, _thick = 2.5;

Drawing movesOf(Chart chart, Mark mark, Paper paper, double width) {
  final up = chart.up, series = chart.series, finish = chart.finish;
  final moves = [for (final one in mark.items('moves')) (item: one, up: one.up, before: one.number('before'), after: one.number('after'))];
  if (!up.isWords || moves.isEmpty) return nothing;
  final names = up.words, written = finish.format == null ? numberWords : numberFormat(finish.format!), row = rowOf(names.length), left = roomFor(names, width, paper);
  final values = [for (final one in moves) ...[one.before, one.after]], low = least(values), high = most(values);
  // The dots say where and not how long, so the scale need not begin at nothing.
  final xOf = scaleOf(low, high, left + dotSize, width - dotSize - 2), bottom = _top + names.length * row;
  double middleOf(int at) => _top + (at + 0.5) * row;
  String lines(bool isLess) => [
    for (final one in moves) if (one.after != one.before && one.after < one.before == isLess) 'M${spot(xOf(one.before), middleOf(one.up))}H${plain(short(xOf(one.after)))}',
  ].join();
  String dot(double value, int up) => circlePath((x: xOf(value), y: middleOf(up)), dotSize);
  final ticks = low == high ? [low] : ticksIn(low, high, 4), own = finish.format == null ? tickWords(ticks) : [for (final tick in ticks) written(tick)];
  return Plot(
    width: width, height: bottom + _below, bottom: bottom,
    labels: [
      for (final (i, word) in names.indexed) Label(0, middleOf(i) + 4.5, paper.cutTo(word, left - 8), 'start'),
      for (final (i, tick) in ticks.indexed)
        if (paper.wideOf(own[i]) / 2 case final half) Label(math.min(width - half, math.max(left + half, xOf(tick))), bottom + 16, own[i], 'middle'),
    ],
    shapes: [
      Drawn('line', lines(false), colour: thinLine, thick: _thick),
      Drawn('line', lines(true), colour: inkOf('orange'), thick: _thick),
      Drawn('bars', [for (final one in moves) dot(one.before, one.up)].join(), colour: inkOf(series.isEmpty ? 'grey' : series[0].colour)),
      Drawn('bars', [for (final one in moves) dot(one.after, one.up)].join(), colour: inkOf(series.length < 2 ? 'blue' : series[1].colour)),
    ],
    hits: () => [
      for (final (:item, :up, :before, :after) in moves)
        Hit(
          area: boxAt(0, _top + up * row, width, row), at: (x: xOf(after), y: middleOf(up)), choose: () => ChosenPath(dot(before, up) + dot(after, up)),
          tell: () => (head: wordIn(names, up), rows: factsOf(item.said, written)),
        ),
    ],
  );
}
