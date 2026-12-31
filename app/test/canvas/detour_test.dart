// The way of a wire around cards, on many boards that nobody wrote.

import 'dart:ui';

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/detour.dart';
import 'package:cakrawala_app/canvas/scene.dart';
import 'package:flutter_test/flutter_test.dart';

import '../chance.dart';
import 'made_up.dart';

/// Looks at far more points than the app does. A wire may just touch the corner of a card.
bool _runsBehind(List<Stop> points, Rect card) => [
  for (var i = 1; i < points.length; i++)
    for (var part = 0; part <= 2000; part++) onWay(points[i - 1], points[i].at, part / 2000),
].any(card.deflate(6).contains);

void main() {
  test('a wire goes around the cards in its way, and straight on if there are none', () {
    final random = chance(7);
    var straight = 0, around = 0;
    for (var round = 0; round < 400; round++) {
      final from = Offset(random(300) / 1, random(3000) / 1), to = Offset(700 + random(900) / 1, random(3000) / 1);
      final cards = [for (var n = 1 + random(12); n > 0; n--) Rect.fromLTWH(20.0 * random(70), 20.0 * random(150), 140, 60 + 20.0 * random(10))];
      final way = detourOf(from, to, cards), isFree = !cards.any((card) => _runsBehind(pointsOf(from, to, null), card));
      if (way == null) {
        // Sometimes there is no way around. One card in the open can always be passed.
        final isOpen = cards.length == 1 && cards.single.left > from.dx + 200 && cards.single.right < to.dx - 200;
        if (isOpen) expect(isFree, isTrue, reason: '$from $to $cards');
        if (isFree) straight++;
        continue;
      }
      around++;
      for (final card in cards) {
        expect(_runsBehind(pointsOf(from, to, way), card), isFalse, reason: '$from $to $card of $cards');
      }
    }
    expect([straight, around], everyElement(greaterThan(50)));
  });

  test('when a card moves, a wire that still goes the same way is not made again', () {
    final (:cards, :wires, :places) = madeUp(100);
    final scene = Scene(arrow: const Size(8, 6));
    addTearDown(scene.dispose);
    void show(Map<String, Offset> places) => scene.show(cards: cards, wires: wires, places: places, chosen: null, isSnapping: true);
    show(places);
    final before = scene.ways, name = wires.first.to;
    show({...places, name: places[name]! + const Offset(0, 40)});
    final moved = [for (final wire in wires) if (!identical(scene.ways[wire], before[wire])) wire];
    expect(moved, containsAll(wires.where((wire) => wire.from == name || wire.to == name)));
    expect(moved.length, lessThan(wires.length / 4));
    // And the ways are what they would be on a board that begins like this.
    final fresh = Scene(arrow: const Size(8, 6));
    addTearDown(fresh.dispose);
    fresh.show(cards: cards, wires: wires, places: {...places, name: places[name]! + const Offset(0, 40)}, chosen: null, isSnapping: true);
    expect([for (final way in scene.ways.values) way.points], [for (final way in fresh.ways.values) way.points]);
  });

  test('when a card moves, only wires near it are looked at again, and all go as on a new board', () {
    final random = chance(5);
    final (:cards, :wires, places: first) = madeUp(100);
    final scene = Scene(arrow: const Size(8, 6));
    addTearDown(scene.dispose);
    void show(Scene scene, List<Card> cards, Map<String, Offset> places) => scene.show(cards: cards, wires: wires, places: places, chosen: null, isSnapping: true);
    var places = first, here = cards, most = 0, all = 0;
    show(scene, here, places);
    expect(scene.searched, scene.ways.length);
    for (var round = 0; round < 60; round++) {
      final name = cards[random(cards.length)].name, by = Offset(20.0 * (random(30) - 15), 20.0 * (random(30) - 15));
      places = {...places, name: places[name]! + by};
      // Now and then, a card goes away or comes back.
      if (round % 10 == 9) here = here.length == cards.length ? [for (final card in cards) if (card.name != name) card] : cards;
      show(scene, here, places);
      most = scene.searched > most ? scene.searched : most;
      all += scene.searched;
      final fresh = Scene(arrow: const Size(8, 6));
      show(fresh, here, places);
      expect(scene.ways.keys, fresh.ways.keys);
      expect([for (final way in scene.ways.values) way.points], [for (final way in fresh.ways.values) way.points], reason: 'round $round, $name by $by');
      fresh.dispose();
    }
    expect(most / wires.length, lessThan(0.3));
    expect(all / 60 / wires.length, lessThan(0.15));
  });
}
