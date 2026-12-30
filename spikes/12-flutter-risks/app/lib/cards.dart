// What a card and a wire are, how large a card is and which way a wire goes. The same rules as in
// `crates/cli/page/src/canvas/`: cards.ts, lanes.ts, detour.ts, tidy.ts and view.ts.

import 'dart:math';
import 'dart:ui';

const square = 20.0;

class Port {
  const Port(this.name, this.shape);
  final String name;

  /// `table`, `value` or `file`.
  final String shape;
}

class Card {
  Card({
    required this.name, required this.kind, this.grade, this.tone, this.growth, this.work, this.isGuess = false,
    this.inputs = const [], this.results = const [], this.settings = 0, this.changed = 0, this.value,
    this.hasPicture = false, this.picture, this.isOld = false,
    this.mark = '', this.footTone, this.foot = '', this.seconds,
  }) {
    size = _sizeOf(this);
  }

  factory Card.of(Map<String, dynamic> card) {
    final grade = card['grade'] as Map?;
    final work = card['work'] as Map?;
    final foot = card['foot'] as Map;
    List<Port> ports(String which) => [for (final Map port in card[which] as List) Port(port['name'], port['shape'])];
    return Card(
      name: card['name'], kind: card['kind'], grade: grade?['word'], tone: grade?['tone'], growth: card['growth'],
      work: work?['text'], isGuess: work?['isGuess'] ?? false, inputs: ports('inputs'), results: ports('results'),
      value: (card['look'] as Map?)?['value'], mark: foot['mark'], footTone: foot['tone'], foot: foot['text'],
    );
  }

  final String name, kind, mark, foot;
  final String? grade, tone, growth, work, value, footTone;
  final bool isGuess, hasPicture, isOld;
  final List<Port> inputs, results;
  final int settings, changed;
  final Image? picture;
  final double? seconds;
  late final Size size;

  double get heightOfLook => hasPicture ? 4 * square : value != null ? 2 * square : 0;
  double? get topOfFold => settings == 0 ? null : 3 * square + (inputs.length + results.length + 1) * square - 27 + 10;
  double heightOf(int index) => 3 * square + index * square;
}

class Wire {
  const Wire(this.from, this.result, this.to, this.input, this.label);
  factory Wire.of(Map<String, dynamic> wire) =>
      Wire(wire['from'], wire['result'], wire['to'], wire['input'], wire['label'] ?? wire['answer']);
  final String from, to;
  final String? result, input, label;
}

String foldWords(int settings) => '$settings ${settings == 1 ? 'setting' : 'settings'}';

double _wide(String value) => value.split('').fold(0, (wide, letter) => wide + ('.,-'.contains(letter) ? 6.4 : 11.2));

Size _sizeOf(Card card) {
  final points = [...card.inputs, ...card.results];
  final head = card.name.length + (card.grade == null ? 0 : card.grade!.length + 2);
  final longest = [
    head * 7.5,
    card.kind.length * 6.8 + (card.growth == null ? 0 : card.growth!.length * 7.6 + 8),
    (card.work == null ? 0 : 'not run yet'.length + card.work!.length) * 6.8 + 8,
    for (final point in points) point.name.length * 7.6,
  ].reduce(max);
  final value = card.value != null && RegExp(r'^-?[\d,]+(\.\d+)?$').hasMatch(card.value!) ? card.value! : '';
  double whole(double length) => (length / square).ceil() * square;
  final wide = min(13 * square, whole(max(longest, value == '' ? 0 : 1.25 * _wide(value) + 8) + 22));
  final fold = card.settings == 0 ? 0.0 : whole((foldWords(card.settings).length + '${card.settings} changed'.length) * 6.8 + 48);
  return Size(
    [card.hasPicture ? 9 * square : 6 * square, wide, fold].reduce(max),
    3 * square + points.length * square + (card.settings == 0 ? 0 : 2 * square) + card.heightOfLook + square,
  );
}

Offset inputPoint(Card card, Offset at, String? input) {
  final index = card.inputs.indexWhere((port) => port.name == input);
  return at + Offset(0, index < 0 ? square : card.heightOf(index));
}

Offset resultPoint(Card card, Offset at, String? result) {
  final index = card.results.indexWhere((port) => port.name == result);
  return at + Offset(card.size.width, index < 0 ? square : card.heightOf(card.inputs.length + index));
}

/// A point that a wire goes through, and how much farther to the right it bends from there.
class Stop {
  const Stop(this.at, [this.lean = 0]);
  final Offset at;
  final double lean;
}

double _bend(Offset from, Offset to) => 30 + min(120, max(0, from.dx - to.dx) / 4);

(Offset, Offset) _pulls(Stop from, Offset to) {
  final bend = _bend(from.at, to);
  return (from.at.translate(bend + from.lean, 0), to.translate(-bend + from.lean, 0));
}

/// The way of a wire, with an arrow in its middle.
Path wayOf(List<Stop> points) {
  final path = Path()..moveTo(points.first.at.dx, points.first.at.dy);
  for (var i = 1; i < points.length; i++) {
    final (first, second) = _pulls(points[i - 1], points[i].at);
    path.cubicTo(first.dx, first.dy, second.dx, second.dy, points[i].at.dx, points[i].at.dy);
  }
  final half = points.length ~/ 2;
  final (from, to) = (points[half - 1], points[half].at);
  final middle = Offset((from.at.dx + to.dx) / 2 + from.lean * 0.75, (from.at.dy + to.dy) / 2);
  var way = Offset(points.length > 2 ? 1 : to.dx - from.at.dx - _bend(from.at, to), to.dy - from.at.dy);
  way = way / (way.distance == 0 ? 1 : way.distance);
  Offset point(double forward, double aside) =>
      middle + Offset(forward * way.dx - aside * way.dy, forward * way.dy + aside * way.dx);
  final (one, tip, other) = (point(-3, -5), point(3, 0), point(-3, 5));
  return path..moveTo(one.dx, one.dy)..lineTo(tip.dx, tip.dy)..lineTo(other.dx, other.dy);
}

typedef Lane = ({double aside, double more});
typedef Detour = ({double left, double right, double y});

Map<Wire, Lane> lanesOf(List<Wire> wires, Map<String, Card> cards) {
  final groups = <(String, String), List<(Wire, double, double)>>{};
  for (final wire in wires) {
    final (from, to) = (cards[wire.from], cards[wire.to]);
    if (from == null || to == null) continue;
    (groups[(wire.from, wire.to)] ??= []).add((wire, resultPoint(from, Offset.zero, wire.result).dy, inputPoint(to, Offset.zero, wire.input).dy));
  }
  final lanes = <Wire, Lane>{};
  for (final group in groups.values.where((group) => group.length > 1)) {
    group.sort((a, b) => a.$2 != b.$2 ? a.$2.compareTo(b.$2) : a.$3.compareTo(b.$3));
    final apart = min(18, 56 / (group.length - 1));
    final mean = group.fold(0.0, (sum, one) => sum + one.$3 - one.$2) / group.length;
    for (final (i, (wire, start, end)) in group.indexed) {
      lanes[wire] = (aside: (i - (group.length - 1) / 2) * apart, more: mean - (end - start));
    }
  }
  return lanes;
}

List<Stop> pointsOf(Offset from, Offset to, Detour? way, Lane? lane) {
  final (aside, more) = (lane?.aside ?? 0, lane?.more ?? 0);
  double lean(double down) => down >= 0 ? -aside : aside;
  if (way == null) return [Stop(from, lean(to.dy - from.dy + more)), Stop(to)];
  final y = way.y + aside / 3;
  return [Stop(from, lean(y - from.dy)), Stop(Offset(way.left, y), lean(0)), Stop(Offset(way.right, y), lean(to.dy - y)), Stop(to)];
}

Detour? detourOf(Offset from, Offset to, Iterable<Rect> others, Lane? lane) {
  if (to.dx <= from.dx) return null;
  final near = [for (final box in others) if (box.left < to.dx && box.right > from.dx) box];
  final inWay = _hits(pointsOf(from, to, null, lane), near);
  if (inWay.isEmpty) return null;
  final middle = (from.dy + to.dy) / 2;
  final ways = [for (final side in [-1, 1]) ?_around(from, to, near, inWay, side, lane)];
  ways.sort((a, b) => (a.y - middle).abs().compareTo((b.y - middle).abs()));
  return ways.firstOrNull;
}

Detour? _around(Offset from, Offset to, List<Rect> near, Set<Rect> first, int side, Lane? lane) {
  final group = {...first};
  for (var tries = 0; tries < 12; tries++) {
    final way = (
      left: group.map((box) => box.left).reduce(min) - 10,
      right: group.map((box) => box.right).reduce(max) + 10,
      y: side < 0 ? group.map((box) => box.top).reduce(min) - 10 : group.map((box) => box.bottom).reduce(max) + 10,
    );
    final hit = _hits(pointsOf(from, to, way, lane), near);
    if (hit.difference(group).isEmpty) return hit.isEmpty ? way : null;
    group.addAll(hit);
  }
  return null;
}

Set<Rect> _hits(List<Stop> points, List<Rect> boxes) {
  final found = <Rect>{};
  for (var i = 1; i < points.length; i++) {
    final (start, end) = (points[i - 1].at, points[i].at);
    final (top, bottom) = (min(start.dy, end.dy), max(start.dy, end.dy));
    final close = [for (final box in boxes) if (box.top < bottom + 1 && box.bottom > top - 1) box];
    if (close.isEmpty) continue;
    final (first, second) = _pulls(points[i - 1], end);
    final parts = (((end.dx - start.dx).abs() + bottom - top) / 12).ceil() + 1;
    for (var part = 0; part <= parts; part++) {
      final t = part / parts, u = 1 - t;
      double mix(double a, double b, double c, double d) => u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d;
      final x = mix(start.dx, first.dx, second.dx, end.dx), y = mix(start.dy, start.dy, end.dy, end.dy);
      for (final box in close) {
        if (x > box.left && x < box.right && y > box.top && y < box.bottom) found.add(box);
      }
    }
  }
  return found;
}

/// Each card one column after the last one that feeds it. Simpler than on the real board, which also
/// keeps wires level.
Map<String, Offset> tidy(List<Card> cards, List<Wire> wires) {
  final columns = <String, int>{};
  int find(String name, Set<String> above) => columns[name] ??= above.contains(name)
      ? 0
      : wires.where((wire) => wire.to == name).fold(0, (most, wire) => max(most, find(wire.from, {...above, name}) + 1));
  final places = <String, Offset>{};
  final all = <int, List<Card>>{};
  for (final card in cards) {
    (all[find(card.name, {})] ??= []).add(card);
  }
  var x = 0.0;
  for (final column in (all.keys.toList()..sort())) {
    var (y, widest) = (0.0, 0.0);
    for (final card in all[column]!) {
      places[card.name] = Offset(x, y);
      y += card.size.height + 2 * square;
      widest = max(widest, card.size.width);
    }
    x += widest + 4 * square;
  }
  return places;
}

/// Which part of the board can be seen: a point of it is at `point * zoom + at` in the window.
class Sight {
  const Sight(this.at, this.zoom);
  final Offset at;
  final double zoom;

  bool get isSimple => zoom < 0.5;
  Offset toBoard(Offset window) => (window - at) / zoom;
  Sight moved(Offset by) => Sight(at + by, zoom);
  Sight zoomed(double factor, Offset still) {
    final next = (zoom * factor).clamp(0.1, 2.0);
    return Sight(still - toBoard(still) * next, next);
  }

  static Sight showingAll(Iterable<Rect> boxes, Size size) {
    if (boxes.isEmpty) return const Sight(Offset.zero, 1);
    final all = boxes.reduce((one, other) => one.expandToInclude(other));
    final zoom = min((size.width - 40) / all.width, (size.height - 40) / all.height).clamp(0.1, 1.0);
    final at = Offset((size.width - all.width * zoom) / 2 - all.left * zoom, (size.height - all.height * zoom) / 2 - all.top * zoom);
    return Sight(Offset(at.dx.roundToDouble(), at.dy.roundToDouble()), zoom);
  }
}
