// A line for each group through its places, the first one on top, with the names where they end.

import 'dart:math' as math;

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

const _top = 12.0, _below = 32.0;

/// From one place to the next. Many get less room.
double _rowOf(int places) => places <= 8 ? 26 : 20;

/// Between the last dot and the names.
const _beside = 12.0;

/// What one looks for, and all others.
const _strong = (thick: 2.6, dot: 4.6), _calm = (thick: 1.8, dot: 3.6);

/// Closer to each other, dots would be a thick line.
const _near = 12.0;

typedef _Line = ({int up, int series, String colour, bool isCalm, List<({double at, double place, List<Said> said})> points});

Drawing ranksOf(Chart chart, Paper paper, double width) {
  final across = chart.across, up = chart.up, series = chart.series, finish = chart.finish, tints = finish.tints;
  final (low, high) = across.isWords ? (null, null) : (across.from, across.to);
  bool isIn(double at) => at >= (low ?? double.negativeInfinity) && at <= (high ?? double.infinity);
  final List<_Line> lines = [
    for (final mark in chart.marks)
      if (mark.is_ == 'ranks')
        for (final line in mark.items('ranks'))
          if ([
            for (final (i, (at, place)) in pointsIn(line.json['points']).indexed) if (isIn(at)) (at: at, place: place!, said: saidIn((line.json['said'] as List)[i])),
          ] case final points when points.isNotEmpty)
            (up: line.up, series: mark.series, colour: inkOf(tints?[line.up] ?? series[mark.series].colour), isCalm: series[mark.series].colour == 'grey', points: points),
  ];
  if (!up.isWords || lines.isEmpty) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!), names = up.words;
  final ats = {for (final line in lines) for (final point in line.points) point.at}.toList()..sort();
  final last = most([for (final line in lines) for (final point in line.points) point.place]), step = _rowOf(last.toInt());
  double yOf(double place) => _top + (place - 1) * step;
  final left = paper.wideOf(plain(last)) + _beside;
  final atEnd = [for (final line in lines) if (line.points.last.at == ats.last) line];
  final beside = math.min(width * 0.4, paper.widestOf([for (final line in atEnd) wordIn(names, line.up)])), room = width - left - beside - _beside;
  final (xOf: inside, :slot, :from, :to) = acrossOf(across, ats, room, room: _strong.dot);
  // The first and the last word need no room beside them, because the lines end there.
  final isWords = across.isWords && ats.length > 1;
  double xOf(double at) => left + (isWords ? _strong.dot + (at - ats.first) / (ats.last - ats.first) * (room - 2 * _strong.dot) : inside(at));
  final gap = ats.length > 1 ? least([for (var i = 1; i < ats.length; i++) xOf(ats[i]) - xOf(ats[i - 1])]) : room;
  final bottom = yOf(last) + _strong.dot, placeOf = wordsAt(across, ats), numberOf = {for (final (i, at) in ats.indexed) at: i};
  String pathOf(_Line line) {
    final path = StringBuffer();
    for (final (i, (:at, :place, said: _)) in line.points.indexed) {
      final x = xOf(at), y = yOf(place), before = i == 0 ? null : line.points[i - 1];
      // Somewhere between, it had no place.
      if (before == null || numberOf[at]! - numberOf[before.at]! > 1) {
        path.write('M${spot(x, y)}');
      } else {
        final middle = (xOf(before.at) + x) / 2;
        path.write('C${spot(middle, yOf(before.place))} ${spot(middle, y)} ${spot(x, y)}');
      }
    }
    return '$path';
  }

  final y = bottom + _below - 14;
  final below = isWords
      ? belowOf(
          Scaled({...across.json, 'words': [for (final at in ats) wordIn(across.words, at.toInt())]}), ats, paper,
          from: from, to: to, slot: gap, right: width - left, y: y, middleOf: (i) => xOf(ats[i.toInt()]) - left, placeOf: placeOf,
        )
      : belowOf(across, ats, paper, from: from, to: to, slot: slot, right: room, y: y, middleOf: (at) => xOf(at) - left, placeOf: placeOf);
  return Plot(
    width: width, height: bottom + _below - 10, bottom: bottom, opacity: finish.opacity,
    shapes: [
      // What one looks for lies above the others.
      for (final line in inOrder(lines, (one, other) => other.series - one.series)) ...[
        Drawn('line', pathOf(line), colour: line.colour, thick: line.isCalm ? _calm.thick : _strong.thick),
        if (gap >= _near) Drawn('signs', [for (final point in line.points) circlePath((x: xOf(point.at), y: yOf(point.place)), line.isCalm ? _calm.dot : _strong.dot)].join(), colour: line.colour),
      ],
    ],
    labels: [
      for (var place = 1; place <= last; place++) Label(0, yOf(place.toDouble()) + 4.5, '$place', 'start'),
      for (final line in atEnd) Label(width - beside, yOf(line.points.last.place) + 4.5, paper.cutTo(wordIn(names, line.up), beside + 1), 'start', isClear: !line.isCalm),
      for (final label in below) label.movedBy(left),
    ],
    hits: () => [
      for (final line in inOrder(lines, (one, other) => one.up - other.up))
        for (final (:at, :place, :said) in line.points)
          Hit(
            at: (x: xOf(at), y: yOf(place)), choose: () => ChosenDot(line.colour),
            tell: () => (head: wordIn(names, line.up), rows: [fact(across.isWords ? '' : across.name ?? '', placeOf(at, true)), ...factsOf(said, written)]),
          ),
    ],
  );
}
