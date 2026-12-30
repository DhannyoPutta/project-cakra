// Who is linked with whom: dots with lines between them. The engine says where each one stands.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';
import 'threads.dart' show farOf;
import 'words.dart';

const _height = 222.0;

/// Around the middles of the dots, with room for a name above them.
const _side = 18.0, _top = 26.0, _bottom = 14.0;

/// Half of a dot, from almost nothing to the most.
const _small = 3.4, _larger = 6.4;

/// The same for a line.
const _thin = 0.6, _thicker = 3.8;

/// Beside a dot, the pointer still means it.
const _near = 3.0, _reach = 6.0;
const _longestName = 110.0;

/// The height of small letters, and how far below their place they go.
const _letters = 11.0, _tails = 3.0;

/// Not only the colour says which group it is.
const _signs = ['dot', 'square', 'triangle'];
String signOf(Series series, int index) => series.sign ?? _signs[index % _signs.length];

class _Dot {
  _Dot(this.knot, this.at, this.r) : up = knot.up, series = knot.series, value = knot.value;
  final Item knot;
  final Spot at;
  final double r, value;
  final int up, series;
}

typedef _Line = ({Item link, _Dot from, _Dot to, double thick});

Drawing networkOf(Chart chart, Mark mark, Paper paper, double width) {
  final up = chart.up, series = chart.series, finish = chart.finish, knots = mark.items('knots'), links = mark.items('links');
  if (!up.isWords || knots.isEmpty) return nothing;
  final names = up.words, written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final strongest = most(knots.map((knot) => knot.value)), widest = links.fold(0.0, (most, link) => math.max(most, link.value));
  final dots = {
    for (final knot in knots)
      knot.up: _Dot(
        knot, (x: _side + knot.number('across') * (width - 2 * _side), y: _top + knot.number('down') * (_height - _top - _bottom)),
        _small + _larger * math.sqrt(knot.value / (strongest == 0 ? 1 : strongest)),
      ),
  };
  final List<_Line> lines = [
    for (final link in links)
      if ((dots[link.from.toInt()], dots[link.to.toInt()]) case (final from?, final to?))
        (link: link, from: from, to: to, thick: _thin + _thicker * (link.value / (widest == 0 ? 1 : widest))),
  ];
  String pathOf(_Line line) => 'M${spot(line.from.at.x, line.from.at.y)}L${spot(line.to.at.x, line.to.at.y)}';

  /// Few shapes, also of very many lines.
  List<Shape> drawnLines(List<_Line> own, String colour) => [
    for (final MapEntry(key: thick, value: all) in grouped(own, (line) => rounded(line.thick * 5) / 5).entries) Drawn('line', all.map(pathOf).join(), colour: colour, thick: thick),
  ];
  List<Shape> drawnDots(List<_Dot> own) => [
    for (final (i, one) in series.indexed)
      if ([for (final dot in own) if (dot.series == i) sizedPath(signOf(one, i), dot.at, dot.r)].join() case final path when path != '')
        Drawn(isHollow(signOf(one, i)) ? 'hollow' : 'signs', path, colour: inkOf(one.colour)),
  ];

  /// The names of these, where they are free of each other and of all dots. The first ones have the
  /// first choice.
  List<Label> named(List<_Dot> own) {
    final taken = [for (final (_Dot(at: (:x, :y), :r)) in own) boxAt(x - r, y - r, 2 * r, 2 * r)], labels = <Label>[];
    for (final _Dot(at: (:x, :y), :r, :up) in own) {
      final words = paper.cutTo(wordIn(names, up), _longestName), wide = paper.wideOf(words), beside = y + _letters / 2 - 1;
      for (final (at, low, anchor, left) in [
        (x, y - r - 4, 'middle', x - wide / 2), (x, y + r + _letters + 2, 'middle', x - wide / 2), (x + r + 4, beside, 'start', x + r + 4), (x - r - 4, beside, 'end', x - r - 4 - wide),
      ]) {
        final box = boxAt(left, low - _letters, wide, _letters + _tails);
        if (left < 0 || left + wide > width || box.y < 0 || box.y + box.high > _height) continue;
        // Its own dot is beside it.
        if (taken.any((other) => isOn(box, other))) continue;
        taken.add(box);
        labels.add(Label(at, low, words, anchor, isClear: true, isOver: true));
        break;
      }
    }
    return labels;
  }

  List<_Dot> strongestFirst(Iterable<_Dot> own) => inOrder(own, (one, other) => other.value.compareTo(one.value));
  final all = strongestFirst(dots.values);
  List<_Dot> friendsOf(_Dot dot) => [for (final line in lines) if (line.from == dot) line.to else if (line.to == dot) line.from];
  ChosenLit lit(_Dot dot) {
    final own = [dot, ...strongestFirst(friendsOf(dot))];
    return ChosenLit([
      ...drawnLines([for (final line in lines) if (line.from == dot || line.to == dot) line], 'soft'), ...drawnDots(own),
      Drawn('hollow', sizedPath(signOf(series[dot.series], dot.series), dot.at, dot.r), colour: 'frame'),
    ], named(own));
  }

  return Plot(
    width: width, height: _height, reach: _reach, labels: named(all), shapes: [...drawnLines(lines, 'wire'), ...drawnDots(all)],
    // First everybody, those with the most at the beginning, and then what is between them.
    hits: () => [
      for (final dot in all)
        Hit(
          at: dot.at, choose: () => lit(dot),
          on: (size: dot.r, has: (x, y) => (x - dot.at.x) * (x - dot.at.x) + (y - dot.at.y) * (y - dot.at.y) <= (dot.r + _near) * (dot.r + _near)),
          isBelow: () {
            final friends = friendsOf(dot);
            return friends.where((one) => one.at.y < dot.at.y).length * 2 > friends.length;
          },
          tell: () => (head: '${wordIn(names, dot.up)}${series.length > 1 ? ', ${series[dot.series].name}' : ''}', rows: factsOf(dot.knot.said, written)),
        ),
      for (final line in lines)
        Hit(
          far: farOf([line.from.at, line.to.at]), at: (x: (line.from.at.x + line.to.at.x) / 2, y: (line.from.at.y + line.to.at.y) / 2),
          choose: () => ChosenPath(pathOf(line)), tell: () => (head: '${wordIn(names, line.from.up)} and ${wordIn(names, line.to.up)}', rows: factsOf(line.link.said, written)),
        ),
    ],
  );
}
