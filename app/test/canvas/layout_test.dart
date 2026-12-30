import 'dart:ui';

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/detour.dart';
import 'package:cakrawala_app/canvas/grid.dart';
import 'package:cakrawala_app/canvas/layout.dart';
import 'package:cakrawala_app/canvas/pull.dart';
import 'package:cakrawala_app/canvas/tidy.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../chance.dart';
import 'made_up.dart';

Place _place({String? after, String? before, double across = 0, double down = 0}) => (after: after, before: before, across: across, down: down);
Layout _lay(List<Card> cards, List<Wire> wires, [Saved saved = const {}]) => layoutOf(cards, wires, tidy(cards, wires), saved);

Saved _apply(Saved saved, Changes changes) => {
  for (final MapEntry(:key, :value) in {...saved, ...changes}.entries) key: ?value,
};

Map<String, Rect> _boxesOf(Layout layout) => {for (final card in layout.cards.values) card.name: layout.places[card.name]! & card.size};

/// How many wires run behind a card, and how many there are. It looks at the wire as it is drawn, in finer steps than the code does.
(int, int) _behind(Layout layout, {bool hasDetours = true}) {
  final boxes = _boxesOf(layout);
  var found = 0;
  for (final wire in layout.wires) {
    final (from, to) = endsOf(wire, layout.cards, (name) => boxes[name]!.topLeft)!;
    final others = [for (final MapEntry(:key, :value) in boxes.entries) if (key != wire.from && key != wire.to) value];
    final points = pointsOf(from, to, hasDetours ? detourOf(from, to, others) : null);
    final isBehind = [
      for (var i = 1; i < points.length; i++)
        for (var part = 0; part <= 300; part++) onWay(points[i - 1], points[i].at, part / 300),
      // A corner that is only touched is nothing that anybody sees.
    ].any((at) => others.any((box) => box.deflate(1).contains(at)));
    if (isBehind) found += 1;
  }
  return (found, layout.wires.length);
}

void main() {
  test('a card keeps its distance to the step before it, also with a new step in between', () {
    final (:cards, :wires) = cafe();
    final layout = _lay(cards, wires), changes = placing(layout, 'chart', layout.places['chart']! + const Offset(2 * square, -3 * square));
    expect(changes.keys, ['chart']);
    final saved = _apply({}, changes);
    expect(saved['chart']!.after, 'daily');

    // A new step between the data and `daily`.
    final daily = cards.firstWhere((card) => card.name == 'daily');
    final clean = Card(name: 'clean', kind: daily.kind, foot: daily.foot, grade: daily.grade, growth: daily.growth, work: daily.work, inputs: daily.inputs, results: daily.results);
    final more = [
      for (final wire in wires)
        if (wire.to == 'daily') ...[
          (from: wire.from, result: wire.result, to: 'clean', input: wire.input, label: null), (from: 'clean', result: wire.result, to: 'daily', input: wire.input, label: null),
        ] else wire,
    ];
    final before = _lay(cards, wires, saved), after = _lay([...cards, clean], more, saved);
    Offset between(Layout layout) => layout.places['chart']! - layout.places['daily']!;
    expect(between(after), between(before));
    expect(after.places['chart']!.dx, greaterThan(before.places['chart']!.dx));
  });

  test('whatever is moved, only that card moves, and it is there again after loading', () {
    for (final count in [2, 5, 14, 40]) {
      final (:cards, :wires, places: _) = madeUp(count);
      final random = chance(count + 3);
      Saved saved = {};
      for (var i = 0; i < 60; i++) {
        final isSnapping = random(3) > 0, layout = _lay(cards, wires, saved), card = cards[random(count)];
        final wanted = Offset(random(1500) - 200, random(1200) - 200) & card.size;
        final others = [for (final MapEntry(:key, :value) in _boxesOf(layout).entries) if (key != card.name) value];
        final at = nearestPlace(wanted, others, isSnapping: isSnapping);
        saved = _apply(saved, placing(layout, card.name, at));
        final next = _lay(cards, wires, saved);
        for (final MapEntry(key: name, value: was) in layout.places.entries) {
          // Saved in hundredths of a square, each from the one before it.
          final far = (next.places[name]! - (name == card.name ? at : was)).distance;
          expect(far, lessThan(1), reason: '$count cards, move $i of ${card.name}: $name');
        }
      }
      // Snapping again puts every card on the grid, and none on another.
      final snapped = _apply(saved, snapping(_lay(cards, wires, saved)));
      expect(isOnGrid(snapped), isTrue);
      final all = _boxesOf(_lay(cards, wires, snapped)).values.toList();
      for (final (i, box) in all.indexed) {
        expect(box.left % square == 0 && box.top % square == 0, isTrue, reason: '$box');
        expect(all.skip(i + 1).any((other) => areTooClose(box, other)), isFalse);
      }
    }
  });

  test('a card that goes back to where it would be by itself is not saved any more', () {
    final (:cards, :wires) = cafe();
    final home = _lay(cards, wires), saved = _apply({}, placing(home, 'chart', const Offset(2000, 0)));
    expect(saved.length, 1);
    expect(_apply(saved, placing(_lay(cards, wires, saved), 'chart', home.places['chart']!)), isEmpty);
  });

  test('strange places do no harm', () {
    final (:cards, :wires) = cafe();
    final home = _lay(cards, wires).places;
    Map<String, Offset> at(Saved saved) => _lay(cards, wires, saved).places;
    expect(at({'chart': _place(after: 'nobody', across: 3, down: 3)}), home);
    expect(at({'nobody': _place(after: 'chart', across: 3, down: 3)}), home);
    // Each next to the other, after two people moved them. Both are shown.
    expect(at({'daily': _place(after: 'sales'), 'sales': _place(before: 'daily')}).length, home.length);
    expect(at({'daily': _place(after: 'daily')}).length, home.length);
    // Two cards at the same place.
    final same = _boxesOf(_lay(cards, wires, {for (final name in ['chart', 'shopping']) name: _place(after: 'forecast', across: 4)}));
    expect(areTooClose(same['chart']!, same['shopping']!), isFalse);
  });

  test('a place is read and said as the core has it', () {
    for (final said in [{'after': 'daily', 'before': null, 'by': [4, -2]}, {'after': null, 'before': 'daily', 'by': [4.25, 0]}]) {
      expect(saidOf(placeIn(said)), said);
      expect('${saidOf(placeIn(said))}', '$said');
    }
  });

  test('after tidying, no wire runs behind a card', () {
    final (:cards, :wires) = _choice();
    expect(_behind(_lay(cards, wires), hasDetours: false), (1, 6));
    expect(_behind(_lay(cards, wires)), (0, 6));
    final shop = cafe();
    expect(_behind(_lay(shop.cards, shop.wires)).$1, 0);
    for (final count in [5, 9, 14, 30, 60]) {
      final flow = madeUp(count);
      expect(_behind(_lay(flow.cards, flow.wires)).$1, 0, reason: '$count cards');
    }
    // Known limit: a wire goes around on one level only, which is not always enough.
    // How often depends on the widths of the cards, so on every word on them (0 to 7 of these).
    for (final count in [120, 200, 230]) {
      final flow = madeUp(count);
      final (found, all) = _behind(_lay(flow.cards, flow.wires));
      expect(found / all, lessThan(0.03), reason: '$found of $all wires, $count cards');
    }
  });

  test('a card of a chart stands beside its step, where the wire was let go', () {
    final (:cards, :wires) = cafe();
    final chart = Card(name: 'chart-cups', kind: 'Line chart', foot: noFoot, chart: const Size(300, 260));
    final all = [...cards, chart], ways = [...wires, (from: 'daily', result: 'output', to: 'chart-cups', input: null, label: null)];
    final home = _lay(all, ways), daily = home.places['daily']!;
    expect(home.places['chart-cups']!.dx, greaterThan(daily.dx));
    // Where the wire was let go is its connection point, one square below its top.
    final at = daily + const Offset(600, 900);
    final place = beside(home, 'daily', at, isSnapping: true, low: chartPoint);
    expect(_lay(all, ways, {'chart-cups': place}).places['chart-cups'], Offset((at.dx / 20).round() * 20, at.dy - 20));
    // No wire goes into it by hand, and none comes out.
    expect(closedTo('daily', all, ways), contains('chart-cups'));
  });

  test('a step that feeds only charts keeps no place by them, because they can go', () {
    final shopping = cafe().cards.firstWhere((card) => card.name == 'shopping');
    final all = [shopping, Card(name: 'chart-cups', kind: 'Table', foot: noFoot, chart: const Size(300, 200))];
    final layout = _lay(all, [(from: 'shopping', result: 'output', to: 'chart-cups', input: null, label: null)]);
    expect(placing(layout, 'shopping', layout.places['shopping']! - const Offset(100, 0))['shopping']!.before, null);
    expect(placing(layout, 'chart-cups', const Offset(900, 40))['chart-cups']!.after, 'shopping');
  });
}

/// A project with a yes/no choice.
({List<Card> cards, List<Wire> wires}) _choice() {
  Card card(String name, List<String> inputs) =>
      Card(name: name, kind: 'sql', inputs: [for (final input in inputs) table(input)], results: [table('output')], foot: (mark: '', tone: null, text: 'not run yet', seconds: null));
  Wire wire(String from, String to, [String? label]) => (from: from, result: 'output', to: to, input: label == null ? from : null, label: label);
  return (
    cards: [card('sales', []), card('numbered', ['sales']), card('many', ['numbered']), card('total', ['numbered']), card('nothing', ['numbered'])],
    wires: [
      wire('sales', 'numbered'), wire('numbered', 'many'), wire('numbered', 'total'), wire('numbered', 'nothing'),
      wire('many', 'total', 'yes'), wire('many', 'nothing', 'no'),
    ],
  );
}
