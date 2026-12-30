// Arrows for where something goes from many places, longer and with a stronger colour for more.

import 'dart:math' as math;

import 'figure.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

/// Arrows need more height than most charts, unless somebody wants another one.
const taller = 44.0;

/// How long the longest one is, in pixels, and how much of the way to the next one it takes.
const _longest = 30.0, _shortest = 9.0, _full = 0.92;

/// One without length is a dot.
const _still = 2.2, _dot = 0.8;

/// The two lines at the tip, and how far they open.
const _tip = 5.5, _open = 0.55;

/// So many colours, because each one is a shape. The weakest has to be seen well too.
const _colours = 12, _weakest = 0.38;
const _line = 1.7;

double _long(double right, double up) => math.sqrt(right * right + up * up);

/// Not through the squares of numbers that are as large as numbers can be.
double _longOf(Item one) {
  final right = one.number('right').abs(), up = one.number('up').abs(), more = math.max(right, up);
  return more == 0 ? 0 : more * _long(right / more, up / more);
}

/// Pixels for one of what they stand for, so that none covers the next one.
typedef ArrowSize = ({double longest, double high});

ArrowSize sizeOf(List<Item> arrows, double width, double height) {
  final between = math.sqrt(width * height / math.max(1, arrows.length));
  return (longest: arrows.isEmpty ? 0 : most(arrows.map(_longOf)), high: math.max(_shortest, math.min(_longest, between * _full)));
}

double _shareOf(Item one, ArrowSize size) => size.longest > 0 ? _longOf(one) / size.longest : 0;
String _colourOf(double share, Paint paint, Paper paper) =>
    paper.amountOf('main', _weakest + (1 - _weakest) * ((share * _colours).ceil() / _colours), paint == 'blue' ? null : paint).fill;

/// One with its middle at its place.
String _pathOf(Spot at, double right, double up) {
  final (:x, :y) = at;
  final long = _long(right, up);
  if (long < _still) return circlePath(at, _dot);
  final to = (x: x + right / 2, y: y - up / 2), turn = math.atan2(-up, right), tip = math.min(_tip, long / 2);
  String end(double open) => spot(to.x - tip * math.cos(turn + open), to.y - tip * math.sin(turn + open));
  return 'M${spot(x - right / 2, y + up / 2)}L${spot(to.x, to.y)}M${end(_open)}L${spot(to.x, to.y)}L${end(-_open)}';
}

/// Divided first, because the numbers can be as large as numbers can be.
String _drawnOf(Item one, ArrowSize size, Scale xOf, Scale yOf) {
  final (:longest, :high) = size;
  final (right, up) = longest > 0 ? (one.number('right') / longest * high, one.number('up') / longest * high) : (0.0, 0.0);
  return _pathOf((x: xOf(one.at), y: yOf(one.value)), right, up);
}

List<Shape> arrowShapes(List<Item> arrows, ArrowSize size, Paint paint, Paper paper, Scale xOf, Scale yOf) => [
  for (final MapEntry(key: colour, value: own) in grouped(arrows, (one) => _colourOf(_shareOf(one, size), paint, paper)).entries)
    Drawn('line', [for (final one in own) _drawnOf(one, size, xOf, yOf)].join(), colour: colour, thick: _line),
];

Hit arrowHit(Item one, ArrowSize size, Scale xOf, Scale yOf, Told Function() tell) =>
    Hit(at: (x: xOf(one.at), y: yOf(one.value)), tell: tell, choose: () => ChosenPath(_drawnOf(one, size, xOf, yOf)));

/// How long an arrow is for a round number, to compare the others with.
PlotKey? arrowKey(ArrowSize size, Paint paint, Paper paper, Written written) {
  final (:longest, :high) = size;
  final round = longest > 0 ? ticksIn(longest / 4, longest, 3).lastOrNull : null;
  if (round == null) return null;
  final wide = round / longest * high;
  return (wide: wide, path: _pathOf((x: wide / 2, y: 5), wide, 0), colour: _colourOf(round / longest, paint, paper), words: 'is ${written(round)}', isDashed: false);
}
