// The lines and boxes that a chart is drawn with, in pixels.

import 'dart:math' as math;

import '../../look/theme.dart';
import 'numbers.dart';
import 'plot.dart';

typedef Scale = double Function(double value);
typedef Band = (double at, double? low, double? high);

/// Halves, because the whole way can be more than a number can be.
Scale scaleOf(double low, double high, double from, double to) {
  if (low == high) return (_) => (from + to) / 2;
  return (value) => from + (value / 2 - low / 2) / (high / 2 - low / 2) * (to - from);
}

Box between(double x, double wide, double one, double other) => (x: x, wide: wide, y: math.min(one, other), high: (one - other).abs());

String linePath(Iterable<(double, double?)> points, Scale xOf, Scale yOf) => [
  // One alone is a dot, because the ends of the line are round.
  for (final run in _runsOf(points, (point) => point.$2 != null))
    run.length == 1 ? 'M${spot(xOf(run[0].$1), yOf(run[0].$2!))}h0' : 'M${[for (final (at, value) in run) spot(xOf(at), yOf(value!))].join('L')}',
].join();

/// The same if each value holds until the next place. The first one comes from `start`.
String stepsPath(List<(double, double?)> points, Scale xOf, Scale yOf, [double start = 0]) {
  final path = StringBuffer();
  for (final (i, (at, value)) in points.indexed) {
    final x = plain(short(xOf(at))), y = plain(short(yOf(value ?? 0)));
    path.write(i == 0 ? 'M$x,${plain(short(yOf(start)))}V$y' : 'H${x}V$y');
  }
  return '$path';
}

String areaPath(Iterable<Band> points, Scale xOf, Scale yOf) => [
  for (final run in _runsOf(points, (point) => point.$2 != null && point.$3 != null))
    'M${[for (final (at, low, _) in run) spot(xOf(at), yOf(low!)), for (final (at, _, high) in run.reversed) spot(xOf(at), yOf(high!))].join('L')}Z',
].join();

/// Where an area in steps has its corners: both edges hold until the next place.
List<Band> stairs(List<Band> points) => [
  for (final (i, point) in points.indexed) ...[
    point,
    if (i + 1 < points.length && point.$2 != null) (points[i + 1].$1, point.$2, point.$3),
  ],
];

/// Each is a line without length, and its round ends make it a dot.
String dotsPath(Iterable<Spot> spots) => [for (final (:x, :y) in spots) 'M${spot(x, y)}h0'].join();

/// The parts of a list without gaps.
List<List<T>> _runsOf<T>(Iterable<T> all, bool Function(T one) isThere) {
  final runs = <List<T>>[[]];
  for (final one in all) {
    if (isThere(one)) {
      runs.last.add(one);
    } else if (runs.last.isNotEmpty) {
      runs.add([]);
    }
  }
  return [for (final run in runs) if (run.isNotEmpty) run];
}

/// Whether two boxes cover each other.
bool isOn(Box one, Box other) => one.x < other.x + other.wide && other.x < one.x + one.wide && one.y < other.y + other.high && other.y < one.y + one.high;

/// A bar with round corners, as far as there is room for them.
String block(Box box, [double round = Shapes.roundBar]) {
  final (:x, :y, :wide, :high) = box;
  final r = math.max(0.0, math.min(round, math.min(wide / 2, high / 2)));
  final w = short(wide - 2 * r), h = short(high - 2 * r), corner = plain(short(r));
  String turn(double dx, double dy) => 'a$corner,$corner 0 0 1 ${spot(dx, dy)}';
  return 'M${spot(x + r, y)}h${plain(w)}${turn(r, r)}v${plain(h)}${turn(-r, r)}h${plain(-w)}${turn(-r, -r)}v${plain(-h)}${turn(r, -r)}Z';
}
