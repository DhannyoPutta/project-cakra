import 'dart:ui';

import 'package:cakrawala_app/canvas/grid.dart';
import 'package:flutter_test/flutter_test.dart';

import '../chance.dart';

bool _isOnGrid(double value) => value % square == 0;

List<Rect> _randomBoard(int Function(int below) random, int cards) {
  final placed = <Rect>[];
  for (var i = 0; i < cards; i++) {
    final at = Offset(random(1200) - 600, random(900) - 450), size = Size((6 + random(8)) * square, (4 + random(9)) * square);
    placed.add(freePlace(at & size, placed) & size);
  }
  return placed;
}

void main() {
  test('a card goes to the nearest crossing', () => expect(snap(const Offset(31, -9)), const Offset(40, 0)));

  test('wherever cards are dropped, they are on the grid and none covers another', () {
    for (var seed = 1; seed <= 40; seed++) {
      final cards = _randomBoard(chance(seed), 40);
      for (final (i, card) in cards.indexed) {
        expect(_isOnGrid(card.left) && _isOnGrid(card.top), isTrue, reason: 'seed $seed: $card');
        expect(cards.skip(i + 1).any((other) => areTooClose(card, other)), isFalse, reason: 'seed $seed, card $i');
      }
    }
  });

  test('no free place is nearer than the one that was found', () {
    for (var seed = 1; seed <= 40; seed++) {
      final random = chance(seed), others = _randomBoard(random, 12);
      final box = Rect.fromLTWH(random(800) - 400, random(600) - 300, 140, 120);
      final found = freePlace(box, others), wanted = snap(box.topLeft), far = (found - wanted).distance;
      // Every crossing that is nearer, one by one.
      final reach = (far / square).ceil();
      for (var x = -reach; x <= reach; x++) {
        for (var y = -reach; y <= reach; y++) {
          final at = wanted + Offset(x * square, y * square);
          if ((at - wanted).distance >= far) continue;
          expect(others.any((other) => areTooClose(at & box.size, other)), isTrue, reason: 'seed $seed: $at is free and nearer');
        }
      }
    }
  });

  test('a step goes past a card that is in the way', () {
    const box = Rect.fromLTWH(0, 0, 100, 100), wall = Rect.fromLTWH(120, 0, 100, 100);
    expect(step(box, Direction.right, 1, [wall]), const Offset(240, 0));
    expect(step(box, Direction.left, 1, [wall]), const Offset(-20, 0));
    expect(step(box, Direction.down, 5, [wall]), const Offset(0, 100));
  });

  test('steps in every direction end on a free place', () {
    for (var seed = 1; seed <= 20; seed++) {
      final [box, ...others] = _randomBoard(chance(seed), 30);
      for (final direction in Direction.values) {
        final at = step(box, direction, 1, others);
        expect(others.any((other) => areTooClose(at & box.size, other)), isFalse);
      }
    }
  });

  test('lines show which cards are level', () {
    const box = Rect.fromLTWH(0, 0, 100, 100), beside = Rect.fromLTWH(200, 0, 140, 60), below = Rect.fromLTWH(0, 300, 40, 60);
    const apart = Rect.fromLTWH(500, 500, 40, 60);
    expect(levelWith(box, [beside, below, apart]), const [
      (from: Offset.zero, to: Offset(0, 360)), (from: Offset.zero, to: Offset(340, 0)),
    ]);
    expect(levelWith(box, [apart]), isEmpty);
  });
}
