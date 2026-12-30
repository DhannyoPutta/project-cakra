// Wires between the same two cards. They are looked at as they are drawn.

import 'dart:math';
import 'dart:ui';

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/detour.dart';
import 'package:cakrawala_app/canvas/lanes.dart';
import 'package:cakrawala_app/canvas/pull.dart';
import 'package:flutter_test/flutter_test.dart';

import 'made_up.dart';

const _names = ['a', 'b', 'c', 'd'];
final _cards = {
  'one': Card(name: 'one', kind: 'python', foot: noFoot, results: [for (final name in _names) table(name)]),
  'two': Card(name: 'two', kind: 'python', foot: noFoot, inputs: [for (final name in _names) table(name)]),
};
Wire _wire(String result, [String? input]) => (from: 'one', result: result, to: 'two', input: input ?? result, label: null);

typedef _Drawn = ({Wire wire, List<Stop> points, List<Offset> along, List<Offset> arrow});

/// The points along each wire and the three corners of its arrow.
List<_Drawn> _draw(List<Wire> wires, double down, {List<Rect> others = const [], double right = 300}) {
  final places = {'one': Offset.zero, 'two': Offset(right, down)}, lanes = lanesOf(wires, _cards);
  return [
    for (final wire in wires)
      if (endsOf(wire, _cards, (name) => places[name]!) case (final from, final to))
        if (pointsOf(from, to, detourOf(from, to, others, lanes[wire]), lanes[wire]) case final points)
          (
            wire: wire, points: points, arrow: arrowOf(points, const Size(6, 10)),
            along: [for (var i = 1; i < points.length; i++) for (var part = 0; part < 200; part++) onWay(points[i - 1], points[i].at, part / 199)],
          ),
  ];
}

double _between(List<Offset> some, List<Offset> others) => [for (final a in some) for (final b in others) (a - b).distance].reduce(min);

void main() {
  test('wires between the same two cards never touch, wherever the cards are', () {
    for (final names in [['a', 'b'], ['b', 'd'], _names]) {
      for (final down in [-600.0, -200.0, -40.0, -20.0, 0.0, 20.0, 40.0, 200.0, 600.0]) {
        final drawn = _draw([for (final name in names) _wire(name)], down);
        for (final (i, one) in drawn.indexed) {
          for (final two in drawn.skip(i + 1)) {
            final what = '${one.wire.result} and ${two.wire.result}, $down down';
            expect(_between(one.along, two.along), greaterThan(8), reason: what);
            expect(min(_between(one.arrow, two.along), _between(two.arrow, one.along)), greaterThan(3), reason: what);
          }
        }
      }
    }
  });

  test('the arrows of wires that have to cross keep apart', () {
    for (final down in [-200.0, 0.0, 200.0]) {
      final [one, two] = _draw([_wire('a', 'b'), _wire('b', 'a')], down);
      expect(_between(one.arrow, two.arrow), greaterThan(4), reason: '$down');
    }
  });

  test('wires that go around the same card do not lie on each other', () {
    final [one, two] = _draw([_wire('a'), _wire('b')], 0, others: const [Rect.fromLTWH(280, 0, 140, 200)], right: 600);
    expect((one.points.length, two.points.length), (4, 4));
    expect(_between(one.along, two.along), greaterThan(4));
    expect(_between(one.arrow, two.arrow), greaterThan(4));
  });

  test('a wire alone is drawn as before, and a click finds the one that is drawn there', () {
    expect(lanesOf([_wire('a')], _cards), isEmpty);
    final drawn = _draw([_wire('a'), _wire('b')], 400);
    for (final one in drawn) {
      expect(wireAt(one.along[100], [for (final other in drawn) (other.wire, other.points)], 3), one.wire);
    }
  });
}
