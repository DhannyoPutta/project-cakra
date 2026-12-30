// The way of a wire around the cards that stand between its ends. Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

import 'cards.dart';
import 'lanes.dart';

/// A level stretch in the middle of a wire, above or below what is in its way.
typedef Detour = ({double left, double right, double y});

/// Half a square, so the wire goes through the middle of the air between two cards.
const _air = 10.0;

/// A wire is looked at once in so many pixels. No card is that small.
const _look = 12.0;

/// After so many cards more in the way, a straight wire is easier to follow.
const _most = 12;

/// `others` are all cards but the two that the wire connects. Nothing if the way is free.
Detour? detourOf(Offset from, Offset to, Iterable<Rect> others, [Lane? lane]) {
  // A wire that goes back makes a turn anyway.
  if (to.dx <= from.dx) return null;
  final near = [for (final box in others) if (box.left < to.dx && box.right > from.dx) box];
  final inWay = _hits(pointsOf(from, to, null, lane), near);
  if (inWay.isEmpty) return null;
  final middle = (from.dy + to.dy) / 2;
  final above = _goAround(from, to, near, inWay, isAbove: true, lane: lane), below = _goAround(from, to, near, inWay, isAbove: false, lane: lane);
  if (above == null || below == null) return above ?? below;
  return (above.y - middle).abs() <= (below.y - middle).abs() ? above : below;
}

Detour? _goAround(Offset from, Offset to, List<Rect> near, Set<int> first, {required bool isAbove, Lane? lane}) {
  final group = {...first};
  for (var tries = 0; tries < _most; tries++) {
    final all = [for (final i in group) near[i]].reduce((one, other) => one.expandToInclude(other));
    final way = (left: all.left - _air, right: all.right + _air, y: isAbove ? all.top - _air : all.bottom + _air);
    final hits = _hits(pointsOf(from, to, way, lane), near);
    if (hits.isEmpty) return way;
    // One that is still in the way is one that the wire cannot get around on this side.
    if (group.containsAll(hits)) return null;
    group.addAll(hits);
  }
  return null;
}

/// The points that a wire goes through, always from left to right.
List<Stop> pointsOf(Offset from, Offset to, Detour? way, [Lane? lane]) {
  final (:aside, :more) = lane ?? (aside: 0.0, more: 0.0);
  // The highest wire bends last on the way down and first on the way up. So none crosses another.
  double lean(double down) => down >= 0 ? -aside : aside;
  if (way == null) return [stopAt(from, lean: lean(to.dy - from.dy + more)), stopAt(to)];
  final y = way.y + aside / _level;
  return [
    stopAt(from, lean: lean(y - from.dy)), stopAt(Offset(way.left, y), lean: lean(0)),
    stopAt(Offset(way.right, y), lean: lean(to.dy - y)), stopAt(to),
  ];
}

/// Level stretches lie closer together than steep ones, or they would not fit between cards.
const _level = 3;

/// Which of the boxes the wire runs behind, by their numbers.
Set<int> _hits(List<Stop> points, List<Rect> boxes) {
  final found = <int>{};
  for (var i = 1; i < points.length; i++) {
    final start = points[i - 1], end = points[i].at;
    final top = min(start.at.dy, end.dy), bottom = max(start.at.dy, end.dy);
    final close = [for (final (i, box) in boxes.indexed) if (box.top < bottom + 1 && box.bottom > top - 1) i];
    if (close.isEmpty) continue;
    final parts = (((end.dx - start.at.dx).abs() + bottom - top) / _look).ceil() + 1;
    for (var part = 0; part <= parts; part++) {
      final at = onWay(start, end, part / parts);
      for (final i in close) {
        final box = boxes[i];
        if (at.dx > box.left && at.dx < box.right && at.dy > box.top && at.dy < box.bottom) found.add(i);
      }
    }
  }
  return found;
}

/// Where a wire is on its way between two of its points. `part` goes from 0 to 1.
Offset onWay(Stop start, Offset end, double part) {
  final (first, second) = pullsOf(start, end);
  final rest = 1 - part;
  return start.at * (rest * rest * rest) + first * (3 * rest * rest * part) + second * (3 * rest * part * part) + end * (part * part * part);
}
