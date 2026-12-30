// The middle half of many numbers: as a box, a violin or a candle, or only as the line of its median.
// Also an average on the range where the true one could be.

import 'dart:math' as math;

import 'figure.dart';
import 'numbers.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';

const _widest = {'box': 20.0, 'violin': 60.0, 'candle': 12.0, 'middle': 60.0, 'range': 10.0};

/// Of the room that each has.
const _share = {'box': 0.6, 'violin': 0.84, 'candle': 0.62, 'middle': 0.64, 'range': 0.6};

/// Of a candle, so that one can see it if the price stayed the same.
const _flat = 1.5;

/// Half as wide as the dot of a range.
const _dot = 4.5;

double boxWide(double slot, String style) => math.max(1, math.min(_widest[style]!, slot * _share[style]!));

/// What is framed if somebody chooses it.
Box frameOf(Item one, String style, Scale xOf, Scale yOf, double slot) {
  final wide = boxWide(slot, style), left = xOf(one.at) - wide / 2;
  if (style == 'range') {
    final box = between(left, wide, yOf(one.number('low')), yOf(one.number('high')));
    // Around the dot too.
    return (x: box.x - 3, wide: wide + 6, y: box.y - _dot - 1, high: box.high + 2 * _dot + 2);
  }
  final (from, to) = style == 'violin' ? (one.number('low'), one.number('high')) : (one.from, one.to);
  return between(left, wide, yOf(from), yOf(to));
}

List<Shape> boxShapes(List<Item> boxes, String style, String colour, Scale xOf, Scale yOf, double slot) {
  final wide = boxWide(slot, style);
  String each(String Function(Item one, double x) path) => [for (final one in boxes) path(one, xOf(one.at))].join();
  String line(String from, String to) => each((one, x) {
    final low = one.number(from), high = one.number(to);
    return low == high ? '' : 'M${spot(x, yOf(low))}V${plain(short(yOf(high)))}';
  });
  String across(double x, double value) => 'M${spot(x - wide / 2, yOf(value))}h${plain(short(wide))}';
  Spot middleOf(Item one) => (x: xOf(one.at), y: yOf(one.number('middle')));
  final middles = Drawn('middles', each((one, x) => across(x, one.number('middle'))), colour: colour);
  final whiskers = Drawn('whiskers', line('low', 'from') + line('to', 'high'), colour: colour);
  switch (style) {
    case 'middle':
      return [middles];
    case 'range':
      final ends = each((one, x) {
        final low = one.number('low'), high = one.number('high');
        return low == high ? '' : across(x, low) + across(x, high);
      });
      return [
        Drawn('whiskers', line('low', 'high') + ends, colour: colour),
        Drawn('signs', [for (final one in boxes) circlePath(middleOf(one), _dot)].join(), colour: colour),
      ];
    case 'candle':
      return [whiskers, Drawn('bars', each((one, x) {
        final (:x, :y, :wide, :high) = frameOf(one, style, xOf, yOf, slot);
        return block((x: x, y: y, wide: wide, high: math.max(_flat, high)));
      }), colour: colour)];
    case 'violin':
      final shapes = each((one, x) {
        final curve = pointsIn(one.json['curve'] ?? const []);
        List<String> side(int way) => [for (final (value, share) in curve) spot(x + way * share! * wide / 2, yOf(value))];
        return curve.isEmpty ? '' : 'M${[...side(1), ...side(-1).reversed].join('L')}Z';
      });
      return [
        Drawn('boxes', shapes, colour: colour),
        Drawn('line', shapes, colour: colour, thick: 1.3),
        // The middle half, and its median.
        Drawn('whiskers', line('from', 'to'), colour: 'amountHigh', thick: 4),
        Drawn('far', dotsPath(boxes.map(middleOf)), colour: 'onDark', thick: 6),
      ];
    default:
      final far = [for (final one in boxes) for (final value in numbersIn(one.json['far'])) (x: xOf(one.at), y: yOf(value))];
      return [
        whiskers,
        Drawn('boxes', each((one, x) => block(frameOf(one, style, xOf, yOf, slot))), colour: colour),
        middles,
        if (far.isNotEmpty) Drawn('far', dotsPath(far), colour: colour),
      ];
  }
}
