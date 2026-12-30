// Circles with an area for an amount. Their names stand beside them where there is room.

import 'dart:math' as math;

import 'figure.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

/// Half as wide as the largest circle, and as one for nothing, which one still has to find.
const _largest = 18.0, _smallest = 2.0;

/// Between a circle and its name, and how high that is.
const _beside = 5.0, _tall = 14.0;

typedef Circle = ({double at, double value, double size, String name, int series, String sizeName, double r});

/// From the largest to the smallest one, so that no small one is hidden.
List<Circle> circlesOf(Iterable<Mark> marks) {
  final all = [for (final mark in marks) for (final one in mark.items('bubbles')) (one, mark)];
  final largest = all.fold(0.0, (most, one) => math.max(most, one.$1.number('size')));
  // The area is the amount, so half the width is its root.
  return inOrder([
    for (final (one, mark) in all)
      (
        at: one.at, value: one.value, size: one.number('size'), name: one.name, series: mark.series, sizeName: mark.json['size'] as String,
        r: largest > 0 ? math.max(_smallest, _largest * math.sqrt(one.number('size') / largest)) : _smallest,
      ),
  ], (one, other) => other.r.compareTo(one.r));
}

List<Shape> circleShapes(List<Circle> circles, Scale xOf, Scale yOf, Paint Function(int series, double at) paintOf) => [
  for (final MapEntry(key: colour, value: own) in grouped(circles, (one) => inkOf(paintOf(one.series, one.at))).entries)
    Drawn('bubbles', [for (final one in own) circlePath((x: xOf(one.at), y: yOf(one.value)), one.r)].join(), colour: colour),
];

/// The names of those that have room for one, the largest first.
List<Label> circleNames(List<Circle> circles, Scale xOf, Scale yOf, Box room, Paper paper) {
  final spots = [for (final (:at, :value, :r, size: _, name: _, series: _, sizeName: _) in circles) (x: xOf(at), y: yOf(value), r: r)];
  final taken = <Box>[], labels = <Label>[];
  for (final (i, circle) in circles.indexed) {
    if (circle.name == '') continue;
    final (:x, :y, :r) = spots[i];
    final wide = paper.wideOf(circle.name);
    Box own(double from) => (x: from, y: y - _tall / 2, wide: wide, high: _tall);
    bool isFree(Box box) =>
        box.x >= room.x && box.x + wide <= room.x + room.wide && box.y >= room.y && box.y + _tall <= room.y + room.high &&
        !taken.any((other) => isOn(box, other)) && !spots.indexed.any((other) => other.$1 != i && _covers(other.$2, box));
    final right = own(x + r + _beside), left = own(x - r - _beside - wide), isRight = isFree(right);
    if (!isRight && !isFree(left)) continue;
    taken.add(isRight ? right : left);
    labels.add(Label(isRight ? right.x : left.x + wide, y + 4.5, circle.name, isRight ? 'start' : 'end', isClear: true));
  }
  return labels;
}

/// Whether a circle covers some of a box.
bool _covers(({double x, double y, double r}) circle, Box box) {
  final near = math.max(box.x, math.min(circle.x, box.x + box.wide)) - circle.x, up = math.max(box.y, math.min(circle.y, box.y + box.high)) - circle.y;
  return near * near + up * up < circle.r * circle.r;
}

/// What the pointer finds: a circle that it is on, the smallest of several.
Hit circleHit(Circle one, Scale xOf, Scale yOf, Told Function() tell) {
  final at = (x: xOf(one.at), y: yOf(one.value)), r = one.r;
  return Hit(
    at: at, tell: tell, row: (one.at, one.value),
    on: (size: r, has: (x, y) => (x - at.x) * (x - at.x) + (y - at.y) * (y - at.y) <= r * r),
    choose: () => ChosenPath(circlePath(at, r)),
  );
}
