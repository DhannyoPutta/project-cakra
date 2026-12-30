// Small charts for tests, and what one asks about them.

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/look.dart';
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:cakrawala_app/parts/chart/pointer.dart';
import 'package:flutter_test/flutter_test.dart';

import 'plotted.dart';

const oneDay = 86400000;
const Json aNumber = {'is': 'number', 'name': null, 'from': null, 'to': null, 'is_whole': false};
Json wordsAxis(List<String> words, [String? name]) => {'is': 'words', 'name': name, 'words': words};
Json timeAxis({String? name, bool isDay = true}) => {'is': 'time', 'name': name, 'is_day': isDay};
Json said(String name, Object? value) => {'name': name, 'value': value};
Json series(String name, [String colour = 'blue']) => {'name': name, 'colour': colour};

/// A figure of a chart with numbers on both axes and one series, unless something else is asked for.
Json chartWith(List<Json> marks, [Json more = const {}]) => {
  'is': 'chart', 'about': '', 'left_out': <String>[], 'now': <Json>[],
  'across': aNumber, 'up': aNumber, 'series': [series('cups')], 'marks': marks, ...more,
};

/// The chart, or a failed test with the reason why there is none.
Plot drawn(Json chart, {double wide = 300, double high = 150, Set<int> hidden = const {}}) {
  final plot = plotOf(Chart(chart), night, wide, high, hidden: hidden);
  if (plot case Empty(:final why)) fail(why);
  for (final path in pathsOf(plot as Plot)) {
    expect(path, isNot(contains(RegExp('NaN|Infinity|null'))));
  }
  return plot;
}

String whyNot(Json chart) => switch (plotOf(Chart(chart), night, 300, 150)) { Empty(:final why) => why, Plot() => 'it can be drawn' };

Json looked(Json figure, Json look, {bool isShared = false}) => styled(Figure(figure), ChartLook(look), isShared: isShared).json;

/// What the box says for each thing that can be chosen.
List<String> toldBy(Plot plot) => [
  for (final hit in plot.hits())
    if (hit.tell() case (:final head, :final rows)) [head, for (final (:name, :words, colour: _) in rows) '$name $words'.trim()].join(', '),
];

/// What is said at this place, or nothing.
String? toldAt(Plot plot, double x, double y) => switch (Awake(plot).find(x, y)) { null => null, final hit => toldBy(plot)[hit] };

List<String> labelsOf(Plot plot) => [for (final label in plot.labels) label.words];
List<String> kindsOf(Plot plot) => [
  for (final shape in plot.shapes) switch (shape) { Drawn(:final kind) => kind, CellShape() => 'cell', Cloud() => 'cloud', FieldShape() => 'field' },
];
List<Drawn> drawnOf(Plot plot, [String? kind]) => [for (final shape in plot.shapes) if (shape is Drawn && (kind == null || shape.kind == kind)) shape];
List<String> pathsOf(Plot plot, [String? kind]) => [for (final shape in drawnOf(plot, kind)) shape.path];
List<String> coloursOf(Plot plot, [String? kind]) => [for (final shape in drawnOf(plot, kind)) shape.colour];
List<CellShape> cellsOf(Plot plot) => plot.shapes.whereType<CellShape>().toList();
List<Box> boxesOf(Plot plot) => [for (final hit in plot.hits()) if (hit.chosen case ChosenBox(:final box)) box];

int countOf(String all, String one) => one.allMatches(all).length;

/// All numbers behind one letter of a path, as `H`.
List<double> numbersAt(String path, String letter) => [for (final found in RegExp('$letter([\\d.]+)').allMatches(path)) double.parse(found[1]!)];
Matcher about(num value, [double off = 1e-9]) => closeTo(value, off);
