// Hexagons over very many points, each with a colour for how many are in it.

import 'dart:math' as math;

import 'figure.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// If all points are at one place, it still has to be seen. Half of it, in pixels.
const _smallest = 4.0;

double _finite(double value) => value.clamp(-double.maxFinite, double.maxFinite);

/// How far the values of one go. Its upper and lower corners are farther away than half a step,
/// because the next row stands between them.
(double, double) heightOf(Item one, double high) => (_finite(one.value - high / 3), _finite(one.value + high / 3));
(double, double) widthOf(Item one, double wide) => (_finite(one.at - wide / 2), _finite(one.at + wide / 2));

typedef _Place = ({Spot middle, double across, double up});

_Place _placeOf(Item one, Mark mark, Scale xOf, Scale yOf) {
  final (from, to) = widthOf(one, mark.number('wide'));
  final (low, high) = heightOf(one, mark.number('high'));
  final left = xOf(from), right = xOf(to), bottom = yOf(low), top = yOf(high);
  return (middle: (x: (left + right) / 2, y: (top + bottom) / 2), across: math.max(_smallest, (right - left) / 2), up: math.max(_smallest, (bottom - top) / 2));
}

String _pathOf(_Place place) {
  final (middle: (:x, :y), :across, :up) = place;
  return 'M${[
    spot(x, y - up), spot(x + across, y - up / 2), spot(x + across, y + up / 2), spot(x, y + up), spot(x - across, y + up / 2), spot(x - across, y - up / 2),
  ].join('L')}Z';
}

List<Shape> hexagonShapes(Mark mark, Amounts? amounts, Paper paper, Scale xOf, Scale yOf) {
  final ramp = mark.ramp!;
  return [
    for (final MapEntry(key: colour, value: own) in grouped(mark.items('hexagons'), (one) => paper.amountOn(ramp, amounts, one.number('rows')).fill).entries)
      Drawn('hexagons', [for (final one in own) _pathOf(_placeOf(one, mark, xOf, yOf))].join(), colour: colour),
  ];
}

Hit hexagonHit(Item one, Mark mark, Scale xOf, Scale yOf, Told Function() tell) {
  final place = _placeOf(one, mark, xOf, yOf);
  final (middle: at, :across, :up) = place;
  // From half of its height at the sides to all of it in the middle.
  bool has(double x, double y) => (x - at.x).abs() <= across && (y - at.y).abs() <= up * (1 - (x - at.x).abs() / across / 2);
  return Hit(at: at, tell: tell, on: (size: across, has: has), choose: () => ChosenPath(_pathOf(place)));
}

/// How many rows it has, and out of how many.
Said ofAll(num rows, num all) => Said.of('Rows', {'count': rows, 'all': all, 'of': 'all'});
