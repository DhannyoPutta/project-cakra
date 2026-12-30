// The shapes that a point can have, as paths around their middle.

import 'numbers.dart';
import 'plot.dart';

/// Half as wide as a dot, in pixels. The others are as large to the eye.
const _half = 3.4;

String circlePath(Spot at, double r) => 'M${spot(at.x - r, at.y)}a${plain(r)},${plain(r)} 0 1 0 ${plain(2 * r)},0a${plain(r)},${plain(r)} 0 1 0 ${plain(-2 * r)},0Z';

String signPath(String sign, Iterable<Spot> spots) => [
  for (final at in spots)
    switch ((x: short(at.x), y: short(at.y))) {
      final spot when sign == 'dot' || sign == 'ring' => circlePath(spot, _half),
      (:final x, :final y) when sign == 'square' => 'M${spot(x - 3, y - 3)}h6v6h-6Z',
      (:final x, :final y) when sign == 'triangle' => 'M${spot(x, y - 4)}l4,7h-8Z',
      (:final x, :final y) => 'M${spot(x - 3, y - 3)}l6,6M${spot(x - 3, y + 3)}l6,-6',
    },
].join();

/// The same as large as a circle with this radius.
String sizedPath(String sign, Spot at, double r) {
  final (:x, :y) = at;
  // To the eye, a square is as large as a circle that is a little wider than it.
  final half = short(r * 0.9), side = plain(2 * half);
  return switch (sign) {
    'square' => 'M${spot(x - half, y - half)}h${side}v${side}h-${side}Z',
    'triangle' => 'M${spot(x, y - 1.15 * r)}L${spot(x + 1.1 * r, y + 0.85 * r)}L${spot(x - 1.1 * r, y + 0.85 * r)}Z',
    'cross' => 'M${spot(x - half, y - half)}L${spot(x + half, y + half)}M${spot(x - half, y + half)}L${spot(x + half, y - half)}',
    _ => circlePath(at, short(r)),
  };
}

/// Drawn as a line around it, and not filled.
bool isHollow(String sign) => sign == 'ring' || sign == 'cross';
