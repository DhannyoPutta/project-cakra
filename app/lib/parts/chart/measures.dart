// Lines over an image with how long they are, and a bar that shows how long something is there.
// Knows nothing of widgets.

import 'dart:math' as math;

import 'figure.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// Half of the short line at each end.
const _end = 5.5;
const _tag = (high: 20.0, beside: 5.0);

/// Between a line and its number, if there is no room on it.
const _aside = 7.0;

/// So much of a line has to be seen beside a number on it.
const _seen = 16.0;

/// The bar with its words: how long it is at most, as a part of the image, and the room around it.
const _bar = (most: 0.24, beside: 9.0, high: 34.0, edge: 6.0, least: 70.0);

/// `tag` is its number, or nothing where others stand already. The pointer still says it.
typedef MeasuredLine = ({Measured line, String path, ({Box box, String words})? tag});
typedef MeasureBar = ({Box box, String words, double from, double to, double y});

/// `wide` is the image in the app, and `size` its own pixels.
({List<MeasuredLine> all, MeasureBar? bar}) measuresOf(List<Measured> lines, ({double each, String unit})? measure, double wide, ({double wide, double high}) size, Paper paper) {
  final zoom = wide / size.wide, high = size.high * zoom;
  final bar = measure == null ? null : _barOf(measure, zoom, wide, high, paper);
  final taken = [?bar?.box], all = <MeasuredLine>[];
  for (final line in lines) {
    final x1 = line.x1 * zoom, y1 = line.y1 * zoom, x2 = line.x2 * zoom, y2 = line.y2 * zoom;
    final far = math.sqrt((x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1)), long = far == 0 ? 1.0 : far;
    // Across the line, for its ends.
    final a = -(y2 - y1) / long, b = (x2 - x1) / long;
    String end(double x, double y) => 'M${spot(x - a * _end, y - b * _end)}L${spot(x + a * _end, y + b * _end)}';
    final words = _tagWords(line.value);
    // Strong letters are a little wider than those that were measured.
    final own = paper.wideOf(words) * 1.1 + 2 * _tag.beside;
    final aside = (a.abs() * own + b.abs() * _tag.high) / 2 + _aside;
    final box = (long > own + _seen ? [0.0, -aside, aside] : [-aside, aside, 0.0])
        .map((far) => boxAt((x1 + x2) / 2 + a * far - own / 2, (y1 + y2) / 2 + b * far - _tag.high / 2, own, _tag.high))
        .where((box) => box.x >= 0 && box.y >= 0 && box.x + box.wide <= wide && box.y + box.high <= high && !taken.any((other) => isOn(box, other)))
        .firstOrNull;
    if (box != null) taken.add(box);
    all.add((line: line, path: 'M${spot(x1, y1)}L${spot(x2, y2)}${end(x1, y1)}${end(x2, y2)}', tag: box == null ? null : (box: box, words: words)));
  }
  return (all: all, bar: bar);
}

/// With as many digits as one can compare at a look.
String _tagWords(double value) => value >= 100 && value < 1e6 ? write(value, digits: 0) : write(value, significant: 3, isShort: value >= 1e6);

/// As long as a round number, in the lower right corner.
MeasureBar? _barOf(({double each, String unit}) measure, double zoom, double wide, double high, Paper paper) {
  if (wide < _bar.least || high < _bar.high + 2 * _bar.edge) return null;
  final most = wide * _bar.most * measure.each / zoom;
  if (!most.isFinite || most <= 0) return null;
  final ten = powerOf(tenOf(most)), value = const [5, 2, 1].map((one) => one * ten).where((one) => one <= most).firstOrNull ?? ten;
  final long = value / measure.each * zoom;
  if (!long.isFinite) return null;
  final words = paper.cutTo('${numberWords(value)} ${measure.unit}', wide / 2);
  final own = math.max(long, paper.wideOf(words)) + 2 * _bar.beside;
  final box = boxAt(wide - own - _bar.edge, high - _bar.high - _bar.edge, own, _bar.high), middle = box.x + own / 2;
  return (box: box, words: words, from: middle - long / 2, to: middle + long / 2, y: box.y + _bar.high - 8);
}
