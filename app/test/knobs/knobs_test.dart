// Values that can be changed on a card: what an arrow makes of them, and the room they take.

import 'dart:math';

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/grid.dart';
import 'package:cakrawala_app/knobs/knobs.dart';
import 'package:cakrawala_app/state.dart' show Knob;
import 'package:flutter_test/flutter_test.dart';

import '../canvas/made_up.dart';

Knob _knob(String takes, String? usual, {String? value, String name = 'days'}) => Knob({
  'name': name, 'takes': takes, 'options': takes == 'one_of' ? ['mean', 'median'] : null, 'value': value ?? usual, 'usual': usual,
  'is_set': value != null && value != usual, 'can_go_back': usual != null, 'is_extra': false,
});

Card _card(List<Knob> knobs, {bool isOpen = false}) =>
    Card(name: 'a', kind: 'python', inputs: [table('in')], results: [table('output')], knobs: knobs, isOpen: isOpen, foot: noFoot);

void main() {
  test('an arrow goes by the last digit of what the code says', () {
    final all = [
      (_knob('whole', '7'), 1, '8'), (_knob('whole', '7'), -10, '-3'), (_knob('whole', '0'), -1, '-1'),
      // Larger than a number with a point can be.
      (_knob('whole', '9007199254740993'), 1, '9007199254740994'),
      (_knob('number', '0.1'), 1, '0.2'), (_knob('number', '0.1', value: '0.2'), 1, '0.3'), (_knob('number', '0.1'), -1, '0.0'),
      (_knob('number', '0.25'), 1, '0.26'), (_knob('number', '0.1', value: '0.25'), 1, '0.35'), (_knob('number', '10.0'), 1, '11'),
      (_knob('number', '1e-05'), 1, '0.00002'), (_knob('number', '1e3'), 1, '1001'), (_knob('number', '-0.1'), 1, '0.0'),
      (_knob('number', null), 1, '1'), (_knob('number', null, value: '2.50'), 1, '2.6'),
      // Nothing that somebody typed is thrown away.
      (_knob('number', '1', value: 'abc'), 1, 'abc'),
    ];
    for (final (one, steps, expected) in all) {
      expect(stepped(one, steps), expected, reason: '${one.value} $steps');
    }
  });

  test('a value that the code says anyway is not one that somebody chose', () {
    final number = _knob('number', '7.0');
    expect(withValue(withValue(number, '8'), '7'), number);
    expect(withValue(withValue(number, '8'), null), number);
    expect(withValue(number, '8').isSet, isTrue);
    // If the code gives it none, the project file always has it.
    expect(withValue(_knob('whole', null, value: '7'), '7').isSet, isTrue);
    expect((isSame('number', '0.10', '0.1'), isSame('number', '', '0'), isSame('text', '7', '7.0')), (true, false, false));
  });

  test('under the pointer it says what the code says', () {
    expect(hintOf(_knob('whole', '7')), 'days: as the code says');
    expect(hintOf(_knob('whole', '7', value: '9')), 'days: the code says 7');
    expect(hintOf(_knob('switch', 'false', value: 'true')), 'days: the code says off');
    expect(hintOf(_knob('text', '', value: 'x')), 'days: the code says an empty text');
  });

  test('a card with values is a whole number of squares, folded and open, and its connection points stay', () {
    final bare = _card(const []);
    for (final many in [0, 1, 2, 4, 10, 11, 40]) {
      final knobs = [for (var i = 0; i < many; i++) _knob('whole', '7', name: 'n$i')], flat = _card(knobs), open = _card(knobs, isOpen: true);
      for (final one in [flat, open]) {
        expect((one.size.width % square, one.size.height % square), (0, 0));
        expect(resultPoint(one, Offset.zero, 'output').dy, resultPoint(bare, Offset.zero, 'output').dy);
      }
      // No card beside it moves when it opens.
      expect(open.size.width, flat.size.width);
      expect(flat.size.height, bare.size.height + (many == 0 ? 0 : 2 * square));
      expect(shownOf(knobs).shown.length, min(10, many));
      final fold = foldOf(flat);
      expect(fold == null, many == 0);
      if (fold == null) continue;
      const last = 27;
      expect(fold.top + fold.height, flat.size.height - last);
      final below = open.size.height - last - topOfKnobs(open) - heightOfLines(knobs);
      expect(topOfKnobs(open) >= fold.top + fold.height + 2 && below >= 10, isTrue, reason: '$many: $below');
    }
    expect(_card([_knob('text', 'x' * 400, name: 'y' * 400)]).size.width, 300);
  });

  test('a folded card has no signs of its values, and says how many there are', () {
    final knobs = [_knob('whole', '7'), _knob('one_of', 'mean')];
    List<String> signs(Card card) => [for (final sign in signsOf(card)) sign.kind];
    expect(signs(_card(const [])), isEmpty);
    expect(signs(_card(knobs)), ['folded']);
    expect(signs(_card(knobs, isOpen: true)), ['open', 'less', 'greater', 'hide']);
    expect((foldWords(knobs), foldWords([_knob('whole', '7')]), changedWords(0), changedWords(1)), ('2 settings', '1 setting', '', '1 changed'));
  });
}
