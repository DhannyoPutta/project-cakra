// Finds what the pointer means. Nothing of it exists while no pointer is near, so that many
// charts on one page cost nothing.

import 'plot.dart';
import 'scaled.dart' show Singles;

/// Beside its edge, a small bar still counts.
const _edge = 1.0;

class Awake {
  Awake(this._plot) : hits = _plot.hits();
  final Plot _plot;
  final List<Hit> hits;
  late final _areas = [if (hits is! Singles) for (final (i, hit) in hits.indexed) if (hit.area case final area?) (i, hit, area)];
  late final _others = [if (hits is! Singles) for (final (i, hit) in hits.indexed) if (hit.area == null) (i, hit)];

  /// The number of what is there, or nothing.
  int? find(double x, double y) {
    if (hits case final Singles singles) return singles.nearestTo(x, y, _plot.reach);
    for (final (i, hit, area) in _areas) {
      if (x < area.x - _edge || x > area.x + area.wide + _edge || y < area.y - _edge || y > area.y + area.high + _edge) continue;
      if (hit.isIn?.call(x, y) ?? true) return i;
    }
    int? best;
    var far = _plot.reach * _plot.reach, size = double.infinity;
    for (final (i, hit) in _others) {
      final on = hit.on;
      if (on != null && on.size < size && on.has(x, y)) (best, size) = (i, on.size);
      if (size < double.infinity) continue;
      final away = hit.far?.call(x, y), wide = hit.at.x - x, high = hit.at.y - y;
      final now = away == null ? wide * wide + high * high : away * away;
      if (now < far) (best, far) = (i, now);
    }
    return best;
  }
}
