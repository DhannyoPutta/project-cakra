// Which place cards have while some of them show their settings.

import 'dart:ui';

import 'package:cakrawala_app/canvas/grid.dart';
import 'package:cakrawala_app/canvas/room.dart';
import 'package:flutter_test/flutter_test.dart';

import '../chance.dart';
import 'made_up.dart';

void main() {
  test('what is below an open card goes down, and is back when that is folded', () {
    final [one, below, beside, ...] = [for (final card in madeUp(14, hasKnobs: true).cards) if (card.knobs.isNotEmpty) card];
    final Size(:width, :height) = one.size;
    final places = {one.name: Offset.zero, below.name: Offset(5, height + square), beside.name: Offset(width + square, 40)};
    expect(identical(roomFor([one, below, beside], places), places), isTrue);
    final open = one.copy(isOpen: true);
    expect(roomFor([open, below, beside], places), {...places, below.name: Offset(5, open.size.height + square)});
    expect(folded(open), one);
  });

  test('whatever is open, no card is on another, and all of them only went down', () {
    for (final count in [5, 14, 60, 200]) {
      final (:cards, :places, wires: _) = madeUp(count, hasKnobs: true);
      final random = chance(count);
      for (var round = 0; round < 12; round++) {
        final some = [for (final card in cards) random(3) == 0 && card.knobs.isNotEmpty ? card.copy(isOpen: true) : card], now = roomFor(some, places);
        final all = [for (final card in some) (was: places[card.name]!, box: now[card.name]! & card.size)];
        for (final (i, one) in all.indexed) {
          expect(one.box.left == one.was.dx && one.box.top >= one.was.dy, isTrue);
          for (final other in all.skip(i + 1)) {
            expect(areTooClose(one.box, other.box), isFalse, reason: '$count cards, round $round');
          }
          // The order from top to bottom stays, wherever one is above another.
          for (final other in all) {
            if (one.was.dx == other.was.dx && one.was.dy < other.was.dy) expect(one.box.top, lessThan(other.box.top));
          }
        }
      }
    }
  });
}
