// Where everything of a chart is, in pixels: a part of `scaled.ts`, `axes.ts` and `plot.ts` of the
// page, for lines, areas, bars and points between two scales. Nothing is drawn here.

import 'dart:math';

import 'package:flutter/painting.dart';

import 'look.dart' as look;
import 'words.dart';

const hues = <String, Color>{'blue': Color(0xff3987e5), 'orange': Color(0xffe8794c), 'teal': Color(0xff1f9e8f), 'purple': Color(0xffa04a9c), 'grey': Color(0xff8a8a8a)};
final tag = TextStyle(fontFamily: look.words, fontSize: 12.5, color: look.soft);
final _wide = <String, double>{};

double wideOf(String words) {
  if (_wide.length > 5000) _wide.clear();
  return _wide[words] ??= (TextPainter(text: TextSpan(text: words, style: tag), textDirection: TextDirection.ltr)..layout()).width;
}

String cutTo(String words, double room) {
  if (wideOf(words) <= room) return words;
  String cut(int letters) => '${words.substring(0, letters).trimRight()}…';
  var fits = 1, over = words.length;
  while (over - fits > 1) {
    final middle = (fits + over) ~/ 2;
    wideOf(cut(middle)) <= room ? fits = middle : over = middle;
  }
  return cut(fits);
}

/// One layer or series, with a list of place, value and upper value.
class Mark {
  const Mark(this.way, this.name, this.hue, this.points);
  final String way, name, hue;
  final List<(double, double?, double?)> points;
}

class Axis {
  const Axis({required this.name, this.words, this.isTime = false, this.isDay = false, this.isWhole = false});
  final String? name;
  final List<String>? words;
  final bool isTime, isDay, isWhole;
}

class Chart {
  const Chart(this.across, this.marks);
  final Axis across;
  final List<Mark> marks;

  /// From the part of a card that is ready-made (`/figure`).
  factory Chart.ofFigure(Map figure) {
    final across = figure['across'] as Map, series = figure['series'] as List;
    return Chart(
      Axis(name: across['name'], words: (across['words'] as List?)?.cast(), isTime: across['is'] == 'time', isDay: across['is_day'] ?? false, isWhole: across['is_whole'] ?? false),
      [for (final Map mark in figure['marks'])
        if (const {'line', 'bars', 'dots', 'area'}.contains(mark['is']))
          Mark(mark['is'], series[mark['series']]['name'], series[mark['series']]['colour'], [for (final List point in mark['points']) _point(point)])
        // A chart with something missing would be a lie.
        else throw UnsupportedError('no ${mark['is']} yet')],
    );
  }

  /// From the layers that somebody wrote into the file (`/drawn` once for each), as `layers.ts` does it.
  factory Chart.ofLayers(String across, List<(Map, Map)> layers) {
    final kinds = {for (final (_, drawn) in layers) drawn['across'] == 'day' ? 'time' : drawn['across']};
    if (kinds.length > 1) throw UnsupportedError('These do not fit into one chart');
    final words = kinds.contains('word') ? <String>{for (final (_, drawn) in layers) for (final List point in drawn['points']) point[0]}.toList() : null;
    double at(Object? place) => words == null ? (place! as num).toDouble() : words.indexOf(place! as String).toDouble();
    return Chart(
      Axis(name: across, words: words, isTime: kinds.contains('time'), isDay: layers.every((one) => one.$2['across'] == 'day')),
      [for (final (i, (layer, drawn)) in layers.indexed)
        Mark(
          const {'line': 'line', 'bars': 'bars', 'points': 'dots', 'band': 'area'}[layer['way']]!, layer['name'] ?? (layer['columns'] as List).join(' to '), layer['colour'] ?? hues.keys.elementAt(i % 5),
          [for (final [place, List values] in (drawn['points'] as List).cast<List>()) _point([at(place), ...values])],
        )],
    );
  }

  static (double, double?, double?) _point(List all) => ((all[0] as num).toDouble(), (all.elementAtOrNull(1) as num?)?.toDouble(), (all.elementAtOrNull(2) as num?)?.toDouble());
}

class Label {
  const Label(this.x, this.y, this.words, this.anchor);
  final double x, y;
  final String words;

  /// 0 for the start, 0.5 for the middle and 1 for the end.
  final double anchor;
}

typedef Told = ({String head, List<({String name, String words, Color? colour})> rows});

class Plot {
  Plot({required this.size, required this.right, required this.top, required this.bottom, required this.lines, required this.labels, required this.ats, required this.xOf, required this.yOf, required this.boxes, required this.tell, required this.placeOf});
  final Size size;
  final double right, top, bottom;
  final List<double> lines, ats;
  final List<Label> labels;
  final double Function(double) xOf, yOf;

  /// The bars of each mark.
  final Map<Mark, List<Rect>> boxes;
  final Told Function(double at) tell;
  final String Function(double at, bool isFull) placeOf;
}

const _day = 86400000.0;

Plot plotOf(Chart chart, double width, double height) {
  final Chart(:across, :marks) = chart;
  final bars = marks.where((mark) => mark.way == 'bars').toList();
  final values = [for (final mark in marks) for (final (_, low, high) in mark.points) ...[?low, ?high]];
  if (values.isEmpty) throw UnsupportedError('There is nothing to draw yet, because no row has a number.');
  if (bars.isNotEmpty) values.add(0);
  final ticks = ticksOf(values.reduce(min), values.reduce(max));
  final beside = tickWords(ticks);
  final right = width - max(38, beside.map(wideOf).reduce(max) + 8);
  const top = 10.0;
  final bottom = height - 22;
  double scale(double value, double low, double high, double from, double to) => low == high ? (from + to) / 2 : from + ((value / 2 - low / 2) / (high / 2 - low / 2)) * (to - from);
  double yOf(double value) => scale(value, ticks.first, ticks.last, bottom, top);

  final ats = {for (final mark in marks) for (final (at, _, _) in mark.points) at}.toList()..sort();
  final columns = max(1, bars.length);
  final double from, to, slot, side;
  if (across.words case final words?) {
    (from, to, slot, side) = (0, words.length - 1, right / max(1, words.length), 0);
  } else {
    (from, to) = (ats.first, ats.last);
    final places = {for (final bar in bars) for (final (at, _, _) in bar.points) at}.toList()..sort();
    var gap = to - from;
    for (var i = 1; i < places.length; i++) {
      gap = min(gap, places[i] - places[i - 1]);
    }
    final share = from == to ? 1.0 : gap / (to - from);
    side = bars.isEmpty ? 3 : min(right * share / (1 + share) / 2, 24.0 * columns / 2);
    slot = (right - 2 * side) * share;
  }
  double xOf(double at) => across.words != null ? (at + 0.5) * slot : scale(at, from, to, side, right - side);

  final hasYears = across.isTime && yearOf(ats.first) != yearOf(ats.last);
  String placeOf(double at, bool isFull) => across.words != null ? across.words!.elementAtOrNull(at.round()) ?? '' : across.isTime ? timeWords(at, isDay: across.isDay, hasYear: isFull || hasYears) : placeWords(at);

  final y = bottom + 18;
  Label inside(double x, String words) {
    final half = wideOf(words) / 2;
    return x - half < 0 ? Label(0, y, words, 0) : x + half > right ? Label(right, y, words, 1) : Label(x, y, words, 0.5);
  }

  List<Label> below() {
    if (across.words case final all?) {
      final cut = [for (final word in all) slot - 4 < 6 * wideOf('n') ? word : cutTo(word, slot - 4)];
      if (cut.every((word) => wideOf(word) <= slot - 4) && cut.toSet().length == all.toSet().length) return [for (final (i, word) in cut.indexed) Label(xOf(i.toDouble()), y, word, 0.5)];
    } else if (!across.isTime) {
      List<String> wordsOf(List<double> ticks) => ticks.every((tick) => tick.abs() < 1) ? tickWords(ticks) : ticks.map(placeWords).toList();
      final longest = [...wordsOf(ticksIn(from, to, 6, isWhole: across.isWhole)), '000'].map(wideOf).reduce(max) + 16;
      final own = ticksIn(from, to, min(across.isWhole ? 10 : 6, (right / longest).floor()), isWhole: across.isWhole);
      final words = wordsOf(own);
      if (own.length > 1) return [for (final (i, tick) in own.indexed) inside(xOf(tick), words[i])];
    }
    if (from == to) return [inside(xOf(from), placeOf(from, false))];
    final fits = right / 2 - 6;
    return [Label(0, y, cutTo(placeOf(from, false), fits), 0), Label(right, y, cutTo(placeOf(to, false), fits), 1)];
  }

  final thick = max(1.0, min(24.0, slot * 0.62 / columns));
  final boxes = {
    for (final (own, bar) in bars.indexed)
      bar: [for (final (at, value, _) in bar.points)
        if (value != null) Rect.fromPoints(Offset(xOf(at) + (columns > 1 ? own - columns / 2 : -0.5) * thick, yOf(0)), Offset(xOf(at) + (columns > 1 ? own - columns / 2 : -0.5) * thick + (columns > 1 ? max(1, thick - 1) : thick), yOf(value)))],
  };
  Told tell(double at) => (
    head: '${!across.isTime && across.words == null && across.name != null ? '${across.name} ' : ''}${placeOf(at, true)}',
    rows: [for (final mark in marks)
      if (mark.points.where((point) => point.$1 == at).firstOrNull case (_, final low, final high)?)
        (name: mark.name, colour: hues[mark.hue], words: mark.way == 'area' ? '${low == null ? 'empty' : numberWords(low)} to ${high == null ? 'empty' : numberWords(high)}' : low == null ? 'empty' : numberWords(low))],
  );
  return Plot(
    size: Size(width, height), right: right, top: top, bottom: bottom, lines: ticks.map(yOf).toList(), ats: ats, xOf: xOf, yOf: yOf, boxes: boxes, tell: tell, placeOf: placeOf,
    labels: [for (final (i, tick) in ticks.indexed) Label(width, yOf(tick) + 4.5, beside[i], 1), ...below()],
  );
}

/// Days, for tests.
const day = _day;
