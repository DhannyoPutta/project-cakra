// Pulling wires.

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/pull.dart';
import 'package:flutter_test/flutter_test.dart';

import 'made_up.dart';

Card _card(String name, List<String> results, {bool isData = false}) =>
    Card(name: name, kind: 'sql', results: [for (final result in results) table(result)], foot: noFoot, isData: isData);
Wire _wire(String from, String to) => (from: from, result: 'output', to: to, input: from, label: null);

void main() {
  final cards = [_card('data', ['output'], isData: true), _card('a', ['one', 'two']), _card('b', ['output']), _card('c', ['output'])];
  final wires = [_wire('data', 'a'), _wire('a', 'b'), _wire('b', 'c')];

  test('a wire can be taken at the connection point of a result, and nowhere else', () {
    final byName = {for (final card in cards) card.name: card}, card = byName['a']!, boxes = {'a': const Offset(100, 40) & card.size};
    Offset at(String result) => resultPoint(card, const Offset(100, 40), result);
    Start? found(Offset at, [double zoom = 1]) => startAt(at, byName, boxes, zoom);
    expect(found(at('two').translate(9, -9)), (step: 'a', result: 'two'));
    expect(found(at('one')), (step: 'a', result: 'one'));
    expect(found(at('two').translate(-15, 0)), null);
    expect(found(inputPoint(card, const Offset(100, 40), null)), null);
    // Large on the screen, so one can be more exact.
    expect(found(at('two').translate(9, 0), 2), null);
  });

  test('a wire never leads in a circle or into data', () {
    expect(needsOf(wires, 'b'), {'a', 'b', 'data'});
    expect(closedTo('b', cards, wires), {'a', 'b', 'data'});
    expect(closedTo('a', cards, wires), {'a', 'data'});
    // Also if the project has one already.
    expect(needsOf([_wire('a', 'b'), _wire('b', 'a')], 'a'), {'a', 'b'});
  });

  test('the nearest wire is the one that was clicked', () {
    final [one, two, _] = wires;
    final ways = [
      (one, [stopAt(Offset.zero), stopAt(const Offset(200, 100))]),
      (two, [stopAt(const Offset(0, 20)), stopAt(const Offset(200, 120))]),
    ];
    // Every wire is point symmetric, so it goes through the middle.
    expect(wireAt(const Offset(100, 52), ways, 7), one);
    expect(wireAt(const Offset(100, 68), ways, 7), two);
    expect(wireAt(const Offset(100, 10), ways, 7), null);
    expect(wireAt(const Offset(3, 1), ways, 7), one);
  });
}
