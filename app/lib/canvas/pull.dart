// Pulling a wire out of a card: where one can take hold of it, where it may end, and which wire
// is under the pointer. Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

import 'cards.dart';
import 'detour.dart';

/// The result that a wire comes from.
typedef Start = ({String step, String result});

/// How far beside a connection point one can press and still mean it, in pixels of the window.
const _reach = 11.0;

/// Half of what is between two connection points, so that each has its own place.
const _most = 10.0;

/// The result whose connection point is there. The last card lies on top.
Start? startAt(Offset at, Map<String, Card> cards, Map<String, Rect> boxes, double zoom) {
  final reach = min(_most, _reach / zoom);
  for (final MapEntry(key: step, value: card) in cards.entries.toList().reversed) {
    final box = boxes[step];
    // Most of them are far away.
    if (box == null || !box.inflate(_most).contains(at)) continue;
    for (final result in card.results) {
      final far = resultPoint(card, box.topLeft, result.name) - at;
      if (max(far.dx.abs(), far.dy.abs()) <= reach) return (step: step, result: result.name);
    }
  }
  return null;
}

/// A step, and all that it needs. A wire from it to one of these would lead in a circle.
Set<String> needsOf(List<Wire> wires, String step) {
  final needs = {step}, open = [step];
  while (open.isNotEmpty) {
    final one = open.removeLast();
    for (final wire in wires) {
      if (wire.to == one && needs.add(wire.from)) open.add(wire.from);
    }
  }
  return needs;
}

/// The cards where a wire from this step cannot end.
Set<String> closedTo(String step, List<Card> cards, List<Wire> wires) {
  final needs = needsOf(wires, step);
  return {for (final card in cards) if (card.isData || card.chart != null || needs.contains(card.name)) card.name};
}

/// Each bend is looked at in so many places.
const _parts = 24;

/// The nearest wire that is not farther away. `ways` are the points that each goes through.
Wire? wireAt(Offset at, Iterable<(Wire, List<Stop>)> ways, double reach) {
  Wire? best;
  var least = reach;
  for (final (wire, points) in ways) {
    final far = _distanceTo(at, points);
    if (far <= least) (best, least) = (wire, far);
  }
  return best;
}

double _distanceTo(Offset at, List<Stop> points) {
  var least = double.infinity;
  for (var i = 1; i < points.length; i++) {
    final start = points[i - 1], end = points[i].at;
    var before = start.at;
    for (var part = 1; part <= _parts; part++) {
      final next = onWay(start, end, part / _parts);
      least = min(least, _toLine(at, before, next));
      before = next;
    }
  }
  return least;
}

double _toLine(Offset at, Offset from, Offset to) {
  final way = to - from, own = at - from, long = way.distanceSquared;
  final part = ((own.dx * way.dx + own.dy * way.dy) / (long == 0 ? 1 : long)).clamp(0.0, 1.0);
  return (own - way * part).distance;
}
