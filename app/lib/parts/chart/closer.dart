// Only a part of a chart, from left to right, to look at it more closely. Nothing is counted again:
// it is what the app has already.

import 'dart:math' as math;

import 'figure.dart';
import 'look.dart';

/// `from` and `to` are numbers of the axis, or the places of the first and the last word. The scale
/// that goes `up` stays as it is, so that one sees what became larger.
typedef Part = ({double from, double to, ({double from, double to, List<double> ticks}) up});

/// The chart between the two ends of the part.
Chart closerTo(Chart chart, Part part) {
  final (:from, :to, :up) = part;
  final own = chart.up.isNumber ? {...chart.up.json, 'from': up.from, 'to': up.to, 'ticks': up.ticks} : chart.up.json;
  if (!chart.across.isWords) return Chart({...chart.json, 'up': own, 'across': {...chart.across.json, 'from': from, 'to': to}});
  final words = chart.across.words, first = from.toInt(), last = math.min(to.toInt(), words.length - 1);
  final places = [for (var i = first; i <= last; i++) i];
  final marks = [
    for (final mark in chart.marks)
      if (mark.is_ == 'note') ...[
        if (mark.at >= from && mark.at <= to) Mark({...mark.json, 'at': mark.at - from}),
      ] else if (mark.is_ != 'zone' || !mark.isUpright) ...movedMark(mark, places, null)
      else if ((mark.to ?? to) >= from && (mark.from ?? from) <= to)
        Mark({...mark.json, 'from': math.max(mark.from ?? from, from) - from, 'to': math.min(mark.to ?? to, to) - from}),
  ];
  final tints = chart.finish.tints;
  return Chart({
    ...chart.withMarks(marks).json, 'up': own, 'across': {...chart.across.json, 'words': words.sublist(first, last + 1)},
    if (tints != null) 'finish': {...chart.finish.json, 'tints': {for (final MapEntry(:key, :value) in tints.entries) key - first: value}},
  });
}

/// A part of a part, in the numbers of the whole.
Part within(Chart chart, Part? outer, Part inner) =>
    outer == null || !chart.across.isWords ? inner : (from: outer.from + inner.from, to: outer.from + inner.to, up: inner.up);

/// Which number stands at a place, for any scale that only goes up.
double numberAt(double Function(double at) xOf, double x, double from, double to) {
  var low = from, high = to;
  for (var i = 0; i < 60; i++) {
    final middle = low + (high - low) / 2;
    xOf(middle) < x ? low = middle : high = middle;
  }
  return high;
}
