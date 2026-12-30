// A row of points for each thing that a model looks at. Those that would lie on each other move up
// and down. Small and orange is a low value, and large and blue a high one.

import 'dart:math' as math;

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

const _top = 4.0, _below = 24.0;

/// From one row to the next. Many get less room.
double _rowOf(int rows) => rows <= 6 ? 39 : 28;

/// Half as wide as a point for the lowest value, and as one for the highest.
const _small = 1.4, _large = 2.8;

/// So near two points can be, where 1 is beside each other.
const _near = 0.88, _step = 0.8;

/// So many colours are enough for the eye.
const _colours = 20;

/// The golden ratio. Going on by it each time takes them in an order without a pattern.
const _golden = 0.6180339887498949;

double halfOf(double? strength) => _small + (_large - _small) * (strength ?? 0.5);
String swarmPaint(Paper paper, double? strength) {
  final far = 2 * (strength ?? 0.5) - 1;
  return paper.paintBetween('grey', far < 0 ? 'orange' : 'blue', far.abs());
}

Drawing swarmsOf(Chart chart, Mark mark, Paper paper, double width) {
  final up = chart.up, finish = chart.finish;
  final swarms = [
    for (final one in mark.items('swarms'))
      (up: one.up, points: [for (final point in itemsIn(one.json['points'])) (adds: point.number('adds'), value: point.maybe('value'), strength: point.maybe('strength'))]),
  ];
  if (!up.isWords || swarms.every((one) => one.points.isEmpty)) return nothing;
  final own = finish.format == null ? null : numberFormat(finish.format!), written = own ?? numberWords, names = up.words;
  final called = mark.json['value'] as String, adds = mark.json['adds'] as String;

  /// Whether it adds or takes away is what one looks for.
  String signed(String words, double value) => value > 0 ? '+$words' : words;
  final row = _rowOf(names.length), left = math.min(width * 0.36, paper.widestOf(names) + 12), room = width - left;
  final all = [for (final one in swarms) for (final point in one.points) point.adds];
  final (xOf: inside, :from, :to, slot: _) = acrossOf(chart.across, [0, least(all), most(all)], room, room: _large + 1);
  double xOf(double at) => left + inside(at);
  double middleOf(int at) => _top + (at + 0.5) * row;
  final placed = [
    for (final (:up, :points) in swarms)
      () {
        final xs = [for (final one in points) xOf(one.adds)], ys = _beside(xs, [for (final one in points) halfOf(one.strength)], row / 2 - 2);
        return (up: up, points: inOrder([for (final (i, one) in points.indexed) (at: (x: xs[i], y: middleOf(up) + ys[i]), point: one)], (a, b) => a.at.x.compareTo(b.at.x)));
      }(),
  ];
  final bottom = _top + names.length * row;
  final ticks = ticksIn(from, to, (room / 48).floor().clamp(2, 6)), words = own == null ? tickWords(ticks) : [for (final tick in ticks) own(tick)];
  String upright(double at) => 'M${plain(short(xOf(at)))},${plain(_top)}V${plain(bottom)}';
  return Plot(
    width: width, height: bottom + _below, bottom: bottom, opacity: finish.opacity,
    shapes: [
      if (finish.hasGrid) Drawn('line', [for (final tick in ticks) if (tick != 0) upright(tick)].join(), colour: 'gridStrong', thick: 1),
      Drawn('rule', upright(0), colour: inkOf('grey')),
      for (final MapEntry(key: share, value: dots) in grouped([for (final one in placed) ...one.points], (one) => rounded((one.point.strength ?? 0.5) * _colours) / _colours).entries)
        Drawn('far', dotsPath([for (final one in dots) one.at]), colour: swarmPaint(paper, share), thick: 2 * halfOf(share)),
    ],
    labels: [
      for (final (i, name) in names.indexed) Label(0, middleOf(i) + 4.5, paper.cutTo(name, left - 8), 'start', isClear: true),
      for (final (i, tick) in ticks.indexed)
        if (signed(words[i], tick) case final label) Label(math.min(width - paper.wideOf(label) / 2, math.max(left, xOf(tick))), bottom + 17, label, 'middle'),
    ],
    hits: () => [
      for (final (:up, :points) in placed)
        for (final (:at, point: (adds: much, :value, :strength)) in points)
          Hit(
            at: at, choose: () => ChosenDot(swarmPaint(paper, strength)),
            tell: () => (
              head: wordIn(names, up),
              rows: [fact(adds, signed(written(much), much), swarmPaint(paper, strength)), fact(called, value == null ? 'none' : numberWords(value))],
            ),
          ),
    ],
  );
}

/// Finds a height for each, as near to the middle as the others let it. Without chance, so that a
/// point is where it was before.
List<double> _beside(List<double> xs, List<double> halves, double most) {
  final order = inOrder([for (var i = 0; i < xs.length; i++) (i: i, key: (i * _golden) % 1)], (a, b) => a.key.compareTo(b.key));
  final ys = List.filled(xs.length, 0.0);

  /// Those that have a place, by where they are, so that far ones need no look.
  final columns = <int, List<int>>{};
  for (final (:i, key: _) in order) {
    final x = xs[i], half = halves[i], column = (x / (2 * _large)).floor();
    final near = [for (final one in [column - 1, column, column + 1]) ...?columns[one]];
    var best = 0.0, room = double.negativeInfinity;
    for (var step = 0; room < 0; step++) {
      final y = (step / 2).ceil() * _step * (step.isOdd ? 1 : -1);
      if (y.abs() > most - half) break;
      var own = 0.0;
      for (final other in near) {
        final wide = x - xs[other], high = y - ys[other];
        own = math.min(own, math.sqrt(wide * wide + high * high) - _near * (half + halves[other]));
      }
      // Without any room, the place where it covers the least of the others.
      if (own > room) (best, room) = (y, own);
    }
    ys[i] = best;
    (columns[column] ??= []).add(i);
  }
  return ys;
}
