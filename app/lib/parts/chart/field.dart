// A spectrogram: how loud each pitch is at each time, as many small cells with the colours for amounts.

import 'dart:math' as math;

import 'axes.dart';
import 'closer.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'plot.dart';
import 'words.dart';

const _top = 10.0, _below = 22.0;

/// Thin lines need more room than bars, so it is higher than other charts.
const higher = 1.28;

Drawing fieldOf(Chart chart, Mark mark, Paper paper, double width, double usual) {
  final across = chart.across, finish = chart.finish, up = chart.up;
  final start = mark.number('from'), wide = mark.number('wide'), low = mark.number('low'), high = mark.number('high');
  final columns = mark.number('columns').toInt(), rows = mark.number('rows').toInt(), quietest = mark.number('quietest').toInt();
  if (across.isWords || columns == 0) return nothing;
  final quieter = [for (final one in mark.json['quieter'] as List) (one as num).toInt()], unit = mark.json['unit'] as String;
  final height = finish.height ?? rounded(usual * higher).toDouble();
  final most = (up.isNumber ? up.to : null) ?? low + rows * high;
  final begin = start, last = start + columns * wide;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final (:ticks, :words, from: _, to: _) = upOf(finish.format == null ? up : Scaled({...up.json, 'format': finish.format}), [0, most]);
  final right = width - paper.widestOf(words) - 10, bottom = height - _below;
  final (xOf: inside, :from, :to, :slot) = acrossOf(across, [begin, last], right, room: 0);
  double yOf(double value) => bottom - value / most * (bottom - _top);
  // What is outside of the ends that somebody chose is not there.
  final xs = [for (var i = 0; i <= columns; i++) math.max(0.0, math.min(right, inside(start + i * wide)))];
  // The first and the last row have only half of their room, because no pitch is below 0.
  final ys = [for (var i = 0; i <= rows; i++) yOf(math.max(0, math.min(most, low + i * high)))];
  final fills = [for (var quiet = 0; quiet <= quietest; quiet++) paper.amountOf('main', 1 - quiet / quietest).fill];
  final placeOf = wordsAt(across, [begin, last]);
  Hit hitOf(int i) {
    final column = i ~/ rows, row = i % rows, left = xs[column], end = xs[column + 1], top = ys[row + 1], base = ys[row];
    return Hit(
      on: (size: 1, has: (x, y) => x >= left && x < end && y >= top && y < base),
      at: (x: (left + end) / 2, y: (top + base) / 2), choose: () => ChosenDot(fills[quieter[i]]),
      tell: () {
        final time = placeOf(roundOf(start + (column + 0.5) * wide, wide), true), pitch = written(roundOf(low + (row + 0.5) * high, high));
        return (
          head: across.isNumber && (across.name ?? '') != '' ? '${across.name} $time' : time,
          rows: [fact('Pitch', '$pitch $unit'), fact('Quieter by', '${quieter[i] == quietest ? 'at least ' : ''}${quieter[i]} dB')],
        );
      },
    );
  }

  return Plot(
    width: width, height: height, right: right, top: _top, bottom: bottom, reach: 0, opacity: finish.opacity,
    partOf: (one, other) {
      final left = math.max(0.0, math.min(one, other)), end = math.min(right, math.max(one, other));
      final there = [for (var i = 0; i < columns; i++) if (xs[i + 1] > xs[i]) i], picked = there.where((i) => xs[i + 1] > left && xs[i] < end).length;
      return picked < 2 || picked == there.length ? null : (from: numberAt(inside, left, from, to), to: numberAt(inside, end, from, to), up: (from: 0, to: most, ticks: ticks));
    },
    shapes: [FieldShape(xs, ys, [for (final quiet in quieter) fills[quiet]])],
    labels: [
      for (final (i, tick) in ticks.indexed) Label(width, yOf(tick) + 4.5, words[i], 'end'),
      ...belowOf(across, [from, to], paper, from: from, to: to, slot: slot, right: right, y: bottom + _below - 4, middleOf: inside, placeOf: placeOf),
    ],
    hits: () {
      // The arrow keys go along the loudest pitch first.
      final loudest = <int>{};
      for (var column = 0; column < columns; column++) {
        var best = column * rows;
        for (var i = best; i < (column + 1) * rows; i++) {
          if (quieter[i] < quieter[best]) best = i;
        }
        loudest.add(best);
      }
      final all = [for (var i = 0; i < quieter.length; i++) if (xs[i ~/ rows] < xs[i ~/ rows + 1]) i];
      return [for (final isLoud in const [true, false]) for (final i in all) if (loudest.contains(i) == isLoud) hitOf(i)];
    },
  );
}
