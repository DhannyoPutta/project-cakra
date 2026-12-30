// The questions of a model from top to bottom, and what it says in the end.

import 'dart:math' as math;

import '../../look/theme.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

const _top = 2.0, _high = 42.0;

/// What a second line of a long name takes.
const _line = 15.0;

/// Between two levels, for the lines and their yes and no.
const _between = 38.0;

/// The widest box of each level, as a part of the whole chart.
const _widest = [0.51, 0.475, 0.3];

/// Between two boxes, and between the edge of one and its words.
const _apart = 7.0, _inside = 4.0;

/// Below the last boxes, to say how many more there are.
const _more = 18.0;

/// A line for nobody, and what one for everybody has more.
const _thin = 1.0, _thicker = 9.0;

/// Without amounts.
const _even = 2.0;

/// How strong the colour of a result is that is as good as a coin, and one that is always right.
const _weak = 0.12, _strong = 0.87;

typedef _Node = ({Item item, int? parent, int level, bool isResult, double? amount, double? score});

Drawing treeOf(Chart chart, Mark mark, Paper paper, double width) {
  final series = chart.series, finish = chart.finish, of = mark.json['of'] as String;
  final List<_Node> nodes = [
    for (final one in mark.items('nodes'))
      (item: one, parent: one.maybe('parent')?.toInt(), level: one.number('level').toInt(), isResult: one.flag('is_result'), amount: one.maybe('amount'), score: one.maybe('score')),
  ];
  if (nodes.isEmpty) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final childrenOf = [for (final _ in nodes) <int>[]];
  for (final (i, node) in nodes.indexed) {
    if (node.parent case final parent?) childrenOf[parent].add(i);
  }
  final slot = width / childrenOf.where((own) => own.isEmpty).length;

  /// What has nothing below it stands beside each other, and a question over the middle of its answers.
  final middles = List.filled(nodes.length, 0.0);
  var used = 0;
  double place(int i) {
    final own = childrenOf[i].map(place).toList();
    return middles[i] = own.isEmpty ? (used++ + 0.5) * slot : (own.first + own.last) / 2;
  }

  place(0);
  String nameOf(_Node node) => (node.isResult ? resultOf(node.item, series) : null) ?? node.item.json['text'] as String;
  // Strong letters are a little wider than those that were measured.
  double roomIn(double wide) => (wide - 2 * _inside) * 0.92;
  double wideIn(int level) {
    final own = [for (final (i, node) in nodes.indexed) if (node.level == level) middles[i]]..sort();
    final wanted = most([for (final node in nodes) if (node.level == level) paper.wideOf(nameOf(node)) / 0.92 + 2 * _inside + 1]);
    return math.max(1, least([
      math.max((level < _widest.length ? _widest[level] : 1) * width, wanted), width, for (var i = 1; i < own.length; i++) own[i] - own[i - 1] - _apart,
      2 * own.first, 2 * (width - own.last),
    ]));
  }

  final names = List.filled(nodes.length, const <String>[]), rows = <({double wide, double high, double y})>[];
  var y = _top;
  for (var level = 0; level <= nodes.fold(0, (most, node) => math.max(most, node.level)); level++) {
    final wide = wideIn(level);
    var lines = 1;
    for (final (i, node) in nodes.indexed) {
      if (node.level != level) continue;
      names[i] = _inTwo(nameOf(node), roomIn(wide), paper);
      lines = math.max(lines, names[i].length);
    }
    final high = _high + _line * (lines - 1);
    rows.add((wide: wide, high: high, y: y));
    y += high + _between;
  }
  final boxes = [
    for (final (i, node) in nodes.indexed) if (rows[node.level] case (:final wide, :final high, :final y)) boxAt(middles[i] - wide / 2, y, wide, high),
  ];
  final bottom = most(boxes.map((box) => box.y + box.high)) + _top, isMore = nodes.any((node) => node.item.number('below') > 0);

  String fillOf(_Node node) {
    final own = node.item.maybe('series')?.toInt(), score = node.score;
    if (!node.isResult || own == null) return 'amountNone';
    return paper.strongAs(series[own].colour, _weak + (score == null ? 1 : math.max(0, score * 2 - 1)) * (_strong - _weak));
  }

  /// As much as there is room for, and all of it is beside the pointer.
  String lineOf(_Node node, double room) {
    final many = node.amount == null ? null : written(node.amount!), sure = node.score == null ? null : shortPercentWords(node.score! * 100);
    final answer = resultOf(node.item, series), isBoth = many != null && sure != null;
    final all = node.isResult
        ? [if (isBoth) '$sure of $many', ?sure ?? (many == null ? null : '$many $of'), ?sure ?? many]
        : [
            if (isBoth) ...['$many $of, $sure${answer == null ? '' : ' $answer'}', '$many $of, $sure', '$many, $sure'],
            if (many != null) '$many $of', ?many ?? sure,
          ];
    return all.where((words) => paper.wideOf(words) <= room).firstOrNull ?? '';
  }

  final shapes = <Shape>[], labels = <Label>[], everybody = nodes.first.amount;
  for (final (i, node) in nodes.indexed) {
    final (:x, :y, :wide, :high) = boxes[i];
    final middle = x + wide / 2, ink = paper.inkOn(fillOf(node)), below = node.item.number('below');
    final second = lineOf(node, wide - 2 * _inside), lines = [for (final words in names[i]) if (words != '') (words, false), if (second != '') (second, true)];
    for (final (i, (words, isCalm)) in lines.indexed) {
      labels.add(Label(middle, y + high / 2 + 4.8 + (i - (lines.length - 1) / 2) * 16.5, words, 'middle', ink: ink, isCalm: isCalm));
    }
    if (node.parent case final parent?) {
      final up = middles[parent], from = boxes[parent].y + boxes[parent].high, half = (from + y) / 2, amount = node.amount, isLeft = middle < up;
      final thick = amount == null || everybody == null || everybody == 0 ? _even : _thin + math.min(1, amount / everybody) * _thicker;
      shapes.add(Drawn('line', 'M${spot(up, from)}C${spot(up, half)} ${spot(middles[i], half)} ${spot(middles[i], y)}', colour: 'wire', thick: thick));
      final way = node.item.json['way'] as String;
      if (way != '') labels.add(Label((up + middle) / 2 + (isLeft ? -13 : 10), y - 21, way, isLeft ? 'end' : 'start'));
    }
    if (below > 0) labels.add(Label(middle, y + high + 14, paper.cutTo('${numberWords(below)} more', wide), 'middle'));
  }
  return Plot(
    width: width, height: bottom + (isMore ? _more : 0), top: _top, bottom: bottom, labels: labels,
    shapes: [...shapes, for (final (i, node) in nodes.indexed) Drawn('bars', block(boxes[i], Shapes.roundTrack), colour: fillOf(node))],
    hits: () => [
      for (final (i, node) in nodes.indexed)
        Hit(
          area: boxes[i], at: (x: middles[i], y: boxes[i].y + boxes[i].high / 2), choose: () => ChosenBox(boxes[i]),
          tell: () => (head: nameOf(node), rows: factsOf(node.item.said, written)),
        ),
    ],
  );
}

/// What the model says there. Rare answers have one colour together, and each its own name.
String? resultOf(Item node, List<Series> series) {
  final own = node.maybe('series')?.toInt();
  return own == null ? null : node.json['says'] ?? series[own].name;
}

/// In a second line, if there is no room for all of it in one.
List<String> _inTwo(String words, double room, Paper paper) {
  if (paper.wideOf(words) <= room) return [words];
  final all = words.split(' ');
  var many = 0;
  while (many < all.length && paper.wideOf(all.take(many + 1).join(' ')) <= room) {
    many += 1;
  }
  // Not even the first word has room.
  if (many == 0 || many == all.length) return [paper.cutTo(words, room)];
  return [all.take(many).join(' '), paper.cutTo(all.skip(many).join(' '), room)];
}
