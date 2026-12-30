// A map with lines of the same height, stronger for higher, and a dot at the highest place.

import 'dart:math' as math;

import 'axes.dart';
import 'field.dart' show higher;
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

const _top = 10.0, _below = 22.0, _thin = 0.9, _dot = 4.5;

/// Where the numbers of the lines stand, seen from the highest place: to the lower left.
const _towards = 142 / 180 * math.pi;

/// At least so far from each other, in pixels.
const _apart = 14.0;

typedef _Line = List<(double, double)>;
List<_Line> _linesIn(Object? list) => [for (final one in list as List) [for (final (at, value) in pointsIn(one)) (at, value!)]];

Drawing hillsOf(Chart chart, Mark mark, Paper paper, double width, double usual) {
  final across = chart.across, up = chart.up, finish = chart.finish, ramp = mark.ramp!, best = mark.number('top').toInt();
  final hills = [for (final one in mark.items('hills')) (level: one.number('level'), edges: _linesIn(one.json['edges']), lines: _linesIn(one.json['lines']))];
  final values = gapsIn(mark.json['values']);
  if (across.isWords || !up.isNumber || hills.isEmpty || best < 0 || best >= values.length || values[best] == null) return nothing;
  final ats = numbersIn(mark.json['across']), heights = numbersIn(mark.json['up']), wide = ats.length;
  final height = finish.height ?? rounded(usual * higher).toDouble();
  final written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final low = up.from ?? heights.first, high = up.to ?? heights.last;
  // The map ends where the last place is, and not at the next round number.
  final (:ticks, :words, from: _, to: _) = upOf(Scaled({...up.json, 'from': low, 'to': high}), heights);
  final right = width - paper.widestOf(words) - 10, bottom = height - _below;
  final (:xOf, :from, :to, :slot) = acrossOf(across, ats, right, room: 0);
  final yOf = placed(up.isLog, low, high, bottom, _top);
  String pathOf(_Line points) => 'M${[for (final (x, y) in points) spot(xOf(x), yOf(y))].join('L')}';
  String ringsOf(List<_Line> rings) => [for (final ring in rings) '${pathOf(ring)}Z'].join();
  final step = hills.length > 1 ? hills[1].level - hills[0].level : 1.0;
  // With only one line, there still are two colours.
  final colours = ramp.from < ramp.to ? ramp : Ramp({...ramp.json, 'from': ramp.from - step, 'to': ramp.to + step});

  /// Of what is over so many lines. Its number is in the middle to the next one.
  Filled paintOf(int over) =>
      paper.amountOn(colours, finish.amounts, over < hills.length ? hills[over].level - (over == 0 ? step : step / 2) : hills.last.level + step);
  final placeOf = wordsAt(across, ats);
  Spot spotOf(int i) => (x: xOf(ats[i % wide]), y: yOf(heights[i ~/ wide]));
  bool isIn(Spot at) => at.x >= -1 && at.x <= right + 1 && at.y >= _top - 1 && at.y <= bottom + 1;
  final summit = spotOf(best), highest = written(values[best]!);
  final isLeft = summit.x + _dot + 5 + paper.wideOf(highest) * 1.2 > right;

  /// The line stops around its number, as on a printed map. So no other colour is below it.
  final labels = <Label>[], under = <Shape>[], taken = [summit];
  // Every second one is enough to know the others, and the last one is most important.
  for (var i = hills.length - 1; i >= 0; i -= hills.length > 5 ? 2 : 1) {
    final (:level, edges: _, :lines) = hills[i];
    final at = _placeFor([for (final line in lines) [for (final (x, y) in line) (x: xOf(x), y: yOf(y))]], summit);
    final words = written(level), half = paper.wideOf(words) / 2;
    final isFree = at != null && at.x - half > 2 && at.x + half < right - 2 && at.y > _top + 8 && at.y < bottom - 6 &&
        taken.every((other) => _far(other.x - at.x, other.y - at.y) >= _apart);
    if (!isFree) continue;
    final (:fill, :ink) = paintOf(hills.indexWhere((hill) => hill.level == level) + 1);
    under.add(Drawn('bars', block(boxAt(at.x - half - 3, at.y - 7, 2 * half + 6, 14)), colour: fill));
    labels.add(Label(at.x, at.y + 4.5, words, 'middle', ink: ink, isCalm: true));
    taken.add((x: at.x, y: at.y + 4.5));
  }
  return Plot(
    width: width, height: height, right: right, top: _top, bottom: bottom, window: boxAt(0, _top, right, bottom - _top), opacity: finish.opacity,
    shapes: [
      Drawn('bars', ringsOf(_linesIn(mark.json['ground'])), colour: paintOf(0).fill),
      for (final (i, (level: _, :edges, :lines)) in hills.indexed) ...[
        Drawn('bars', ringsOf(edges), colour: paintOf(i + 1).fill),
        Drawn('line', lines.map(pathOf).join(), colour: 'card', thick: _thin),
      ],
      ...under,
      Drawn('signs', circlePath(summit, _dot), colour: 'text'),
    ],
    labels: [
      ...labels,
      if (isIn(summit)) Label(summit.x + (isLeft ? -1 : 1) * (_dot + 5), summit.y + 4.5, highest, isLeft ? 'end' : 'start', ink: paintOf(hills.length).ink),
      for (final (i, tick) in ticks.indexed) Label(width, yOf(tick) + 4.5, words[i], 'end'),
      ...belowOf(across, ats, paper, from: from, to: to, slot: slot, right: right, y: bottom + _below - 4, middleOf: xOf, placeOf: placeOf),
    ],
    hits: () => [
      for (final (i, value) in values.indexed)
        if ((value, spotOf(i)) case (final value?, final at) when isIn(at))
          Hit(
            at: at, choose: () => const ChosenDot('main'),
            tell: () {
              final x = placeOf(ats[i % wide], true);
              return (
                head: across.isNumber && (across.name ?? '') != '' ? '${across.name} $x' : x,
                rows: [fact(up.name ?? '', numberWords(heights[i ~/ wide])), fact(ramp.name, written(value))],
              );
            },
          ),
    ],
  );
}

double _far(double x, double y) => math.sqrt(x * x + y * y);

/// Of the longest line, the place that is to the lower left of the highest one.
Spot? _placeFor(List<List<Spot>> lines, Spot from) {
  final longest = lines.fold(const <Spot>[], (one, other) => other.length > one.length ? other : one);
  double farOf(Spot at) {
    final turn = (math.atan2(at.y - from.y, at.x - from.x) - _towards).abs();
    return math.min(turn, 2 * math.pi - turn);
  }

  return longest.isEmpty ? null : longest.reduce((one, other) => farOf(other) < farOf(one) ? other : one);
}
