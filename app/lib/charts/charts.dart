// The charts that stand on the canvas beside their steps (`crates/engine/src/views/charts.rs`).
// Each is a small file with one card, as in a view. Knows nothing of widgets.

import 'dart:ui' show Size;

import 'package:flutter/foundation.dart' show mergeSort;

import '../canvas/cards.dart';
import '../canvas/grid.dart';
import '../state.dart' show Step;
import '../views/making.dart';
import '../views/views.dart';

const chartWidth = 15 * square;

/// As high as most charts are. So nothing moves when the first one is drawn.
const _usual = 10 * square;

/// What the card of a chart is called among all cards. No step can have a `-` in its name.
String idOf(String chart) => 'chart-$chart';

/// The one card in its file, or why there is none.
({Shown? card, WrongLine? wrong}) cardIn(View chart) {
  final card = chart.cards.firstOrNull;
  final wrong = chart.mistake ?? card?.mistake ?? (card == null ? WrongLine({'line': null, 'message': 'this file is empty'}) : null);
  return (card: wrong == null ? card : null, wrong: wrong);
}

/// What stands on top if the file has no title: what kind of chart it is.
String titleOfChart(View chart, List<PartKind> parts) {
  final card = chart.cards.firstOrNull;
  if (card?.title case final title? when title.isNotEmpty) return title;
  final name = card?.show?.part ?? chart.name;
  return parts.where((part) => part.name == name).firstOrNull?.title ?? spoken(name);
}

/// The first step whose result the chart draws.
String? stepOfChart(View chart, List<Step> steps) {
  final card = cardIn(chart).card;
  return card == null ? null : usedBy(card).map((name) => sourceOf(name, steps)?.step.name).nonNulls.firstOrNull;
}

/// The charts as cards of the canvas. `heights` is how high the app drew each, by the name of its card.
List<Card> cardsOfCharts(List<View> charts, List<PartKind> parts, Map<String, double> heights) => [
  for (final chart in charts)
    Card(
      name: idOf(chart.name), kind: titleOfChart(chart, parts), foot: (mark: '', tone: null, text: '', seconds: null),
      chart: Size(chartWidth, heights[idOf(chart.name)] ?? _usual),
    ),
];

/// Whole squares, so that charts stand on the grid as steps do.
double heightFor(double pixels) => (pixels / square).ceil() * square;

/// A wire from each result that a chart draws. `daily` and `daily.output` can be the same.
List<Wire> wiresOfCharts(List<View> charts, List<Step> steps) => [
  for (final chart in charts)
    if (cardIn(chart).card case final card?)
      ...{
        for (final name in usedBy(card))
          if (sourceOf(name, steps) case (:final step, :final result))
            (from: step.name, result: result ?? step.results.firstOrNull?.name, to: idOf(chart.name), input: null, label: null),
      },
];

/// What can be drawn. `is_` is `table` or `images`.
typedef Drawable = ({String name, String is_});

/// Every result that a chart can show. Also of SQL that runs inside other steps, because it keeps
/// its result as soon as a chart draws it.
List<Drawable> drawable(List<Step> steps) => [
  for (final is_ in const ['table', 'images']) for (final name in resultsFor(is_, steps)) (name: name, is_: is_),
];

/// A part for a result, with columns that fit. `lacks` is why it cannot be drawn, and `asks` what
/// somebody has to say first.
typedef Fit = ({PartKind part, Show show, String? lacks, String? asks});

/// Those that somebody most likely wants for a quick look.
const _first = ['histogram', 'line_chart', 'box_plot', 'bar_chart', 'scatter_plot', 'key_facts'];

bool _isColumn(PartSetting setting) => setting.isNeeded && (setting.takes.is_ == 'column' || setting.takes.is_ == 'numbers');

/// Two parts need columns that they do not list as needed: either of two, or both if there is more
/// than one row.
Show _fillMore(Show show, List<Column> columns, int? rows) {
  final group = columns.where((one) => !isNumber(one) && !isTime(one)).firstOrNull;
  final first = group ?? columns.where(isTime).firstOrNull ?? columns.firstOrNull;
  if (first == null) return show;
  final of = columns.where((one) => one != first && isNumber(one)).firstOrNull;
  if (show.part == 'bar_chart') return show.withSettings({...show.settings, first == group ? 'by' : 'across': first.name, 'of': ?of?.name});
  final value = of ?? columns.where((one) => one != first).firstOrNull;
  if (show.part != 'key_facts' || rows == 1 || value == null) return show;
  return show.withSettings({...show.settings, 'name': first.name, 'of': value.name});
}

/// All parts for this result: first those that show at once, and last those that cannot. `rows` is
/// how many it has, if somebody knows.
List<Fit> fitting(List<PartKind> parts, Drawable source, String images, List<Column> columns, {int? rows}) {
  final own = source.is_ == 'table' ? (table: source.name, images: images) : (table: '', images: source.name);
  Fit fitOf(PartKind part) {
    final show = _fillMore(fillSettings(begin(part, own), part, columns, isOther: false), columns, rows), settings = part.settings;
    final empty = [for (final setting in settings) if (show.settings[setting.name] == '') setting];
    // It could only compare the result with itself.
    final other = settings.where((setting) => setting.takes.is_ == 'table' && setting.isNeeded).elementAtOrNull(1);
    final lacks = empty.isEmpty ? null : _lackOf(settings, empty, columns), asked = other ?? empty.firstOrNull;
    return (part: part, show: show, lacks: lacks, asks: lacks != null || asked == null ? null : wordsFor(asked));
  }

  final first = columns.any(isTime) ? ['line_chart', ..._first] : _first;
  int rank(Fit fit) {
    final at = first.indexOf(fit.part.name);
    return (fit.lacks == null ? 0 : 1000) + (at < 0 ? first.length : at);
  }

  final fits = parts.map(fitOf).toList();
  mergeSort(fits, compare: (one, other) => rank(one) - rank(other));
  return fits;
}

String? _lackOf(List<PartSetting> settings, List<PartSetting> empty, List<Column> columns) {
  bool lacks(String what) => empty.any((setting) => setting.takes.is_ == what);
  if (lacks('table')) return 'Needs a table';
  if (lacks('images')) return 'Needs images';
  if (!empty.any(_isColumn)) return null;
  final all = settings.where(_isColumn), numbers = all.where((setting) => setting.takes.is_ == 'numbers').length;
  if (!lacks('numbers') && all.length > columns.length) return 'Needs ${all.length} columns';
  return numbers == 1 ? 'Needs a column of numbers' : 'Needs $numbers columns of numbers';
}

/// Those with all of these words. The ones with the words in their name come first.
List<Fit> found(List<Fit> fits, String words) => words.trim().isEmpty ? fits : withWords(fits, words, (fit) => fit.part);

/// Whether it can be drawn at once with what is known.
bool isReady(Fit fit) => fit.lacks == null && fit.asks == null && isWholeShow(fit.show);
