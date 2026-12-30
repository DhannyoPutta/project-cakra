import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/grid.dart';
import 'package:cakrawala_app/canvas/tidy.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import 'made_up.dart';

void main() {
  test('tidied cards stand on the grid, apart, and after everything that feeds them', () {
    for (final count in [1, 2, 5, 9, 30, 200]) {
      final (:cards, :wires, places: _) = madeUp(count);
      final places = tidy(cards, wires);
      final boxes = {for (final card in cards) card.name: places[card.name]! & card.size}, all = boxes.values.toList();
      for (final (i, box) in all.indexed) {
        expect(box.left % square == 0 && box.top % square == 0 && box.top >= 0, isTrue, reason: '$box');
        expect(all.skip(i + 1).any((other) => areTooClose(box, other)), isFalse, reason: '$count cards');
      }
      for (final wire in wires) {
        expect(boxes[wire.from]!.right, lessThan(boxes[wire.to]!.left), reason: '$wire');
      }
    }
  });

  test('the café: what follows alone is level, and no wire runs behind a card', () {
    final (:cards, :wires) = cafe();
    final places = tidy(cards, wires), byName = {for (final card in cards) card.name: card};
    final ends = [for (final wire in wires) (wire: wire, ends: endsOf(wire, byName, (name) => places[name]!)!)];
    final first = ends.firstWhere((one) => one.wire.to == 'daily').ends;
    expect(first.$1.dy, first.$2.dy);
    for (final (:wire, ends: (start, end)) in ends) {
      for (final card in cards) {
        if (card.name == wire.from || card.name == wire.to) continue;
        // Near enough: the wire goes almost straight between its two bends.
        for (var part = 0.0; part <= 1; part += 0.02) {
          expect((places[card.name]! & card.size).contains(Offset.lerp(start, end, part)!), isFalse, reason: '$wire runs behind ${card.name}');
        }
      }
    }
  });

  test('a circle by mistake does not hang the app', () {
    final cards = madeUp(2).cards;
    final [a, b] = [for (final card in cards) card.name];
    expect(tidy(cards, [(from: a, result: null, to: b, input: null, label: null), (from: b, result: null, to: a, input: null, label: null)]).length, 2);
  });
}
