// Which project shows when others open and close, and what its tab says.

import 'package:cakrawala_app/tabs/row.dart';
import 'package:cakrawala_app/tabs/sides.dart';
import 'package:flutter_test/flutter_test.dart';

TabsRow row(List<int> tabs, int at, int times) => TabsRow({
  'tabs': [for (final at in tabs) {'at': at, 'name': 'p$at', 'folder': '/p$at', 'is': null, 'mistakes': 0}],
  'wanted': {'at': at, 'times': times},
  'arrangement': {'is_hidden': false, 'areas': {'is': 'cards'}},
  'has_terminal': false,
});

/// One row with these, of which `on` shows.
Sides one(List<int> tabs, int on) => (all: [(tabs: tabs, on: on)], active: 0);
Sides two(List<int> left, int on, List<int> right, int other, [int active = 0]) => (all: [(tabs: left, on: on), (tabs: right, on: other)], active: active);

/// As texts, because two lists with the same in them are not the same.
void same(Sides one, Sides other) => expect(textOf(one), textOf(other));

void main() {
  test('the app starts where it was, or at the project that was opened last', () {
    final now = row([1, 2, 3], 2, 5);
    same(settled(none, null, now), one([1, 2, 3], 2));
    same(settled(one([1, 2, 3], 3), null, now), one([1, 2, 3], 3));
    // That one is not there any more.
    same(settled(one([9], 9), null, now), one([1, 2, 3], 2));
    same(settled(none, null, row([1, 3], 2, 5)), one([1, 3], 3));
    same(settled(one([2], 2), null, row([], 2, 5)), none);
    // It is kept as a text.
    final kept = two([1], 1, [2, 3], 3, 1);
    same(readSides(textOf(kept)), kept);
    const wrong = ['', '2', '{}', '{"all":[{"tabs":[1]}],"active":0}', '{"all":[{"tabs":[1],"on":1}],"active":1}', '{"all":[{"tabs":["a"],"on":1}],"active":0}'];
    for (final text in [null, ...wrong]) {
      same(readSides(text), none);
    }
  });

  test('the app goes to a project that somebody opens, and only once', () {
    final before = row([1], 1, 1), now = row([1, 2], 2, 2);
    same(settled(one([1], 1), before, now), one([1, 2], 2));
    same(settled(one([1, 2], 1), now, now), one([1, 2], 1));
    // It was open already.
    same(settled(one([1, 2], 2), now, row([1, 2], 1, 3)), one([1, 2], 1));
    // It opens where somebody did something last.
    same(settled(two([1], 1, [2], 2, 1), now, row([1, 2, 3], 3, 3)), two([1], 1, [2, 3], 3, 1));
    same(settled(two([1], 1, [2, 3], 3, 1), row([1, 2, 3], 3, 3), row([1, 2, 3], 1, 4)), two([1], 1, [2, 3], 3, 0));
  });

  test('a project that closes gives its place to the next one', () {
    final before = row([1, 2, 3], 3, 3);
    Sides after(List<int> tabs, int on) => settled(one([1, 2, 3], on), before, row(tabs, 3, 3));
    same(after([1, 3], 2), one([1, 3], 3));
    same(after([1, 2], 3), one([1, 2], 2));
    same(after([2, 3], 3), one([2, 3], 3));
    same(after([], 3), none);
    // Without any project, a row is gone.
    same(settled(two([1, 2], 1, [3], 3, 1), before, row([1, 2], 3, 3)), one([1, 2], 1));
    same(settled(two([1], 1, [2, 3], 3, 1), before, row([2, 3], 3, 3)), one([2, 3], 3));
  });

  test('two projects stand next to each other', () {
    final now = row([1, 2, 3], 3, 3), single = one([1, 2, 3], 3);
    expect(waysOf(single, 3), ['left', 'right']);
    expect(waysOf(one([1], 1), 1), <String>[]);
    final next = put(single, 3, 'right', now);
    same(next, two([1, 2], 2, [3], 3, 1));
    same(put(single, 1, 'left', now), two([1], 1, [2, 3], 3, 0));
    expect([waysOf(next, 1), waysOf(next, 3)], [['right'], ['left']]);
    // In the order in which they opened.
    same(put(next, 1, 'right', now), two([2], 2, [1, 3], 1, 1));
    // The last one takes its row along.
    same(put(next, 3, 'left', now), one([1, 2, 3], 3));
    same(showing(next, 1), two([1, 2], 1, [3], 3, 0));
    same(using(next, 0), two([1, 2], 2, [3], 3, 0));
    same(using(next, 2), next);
    // It closed while its menu was open.
    for (final sides in [single, next]) {
      expect(waysOf(sides, 9), <String>[]);
      same(put(sides, 9, 'left', now), sides);
      same(put(sides, 9, 'right', now), sides);
    }
  });

  test('a tab in the hand goes to the half that it is over, but not in its own row', () {
    String? goal(List<String> ways, double x, double y) => goalOf(ways, x: x, y: y, width: 1000, high: 38);
    expect([goal(['left', 'right'], 100, 300), goal(['left', 'right'], 900, 300), goal(['left', 'right'], 900, 20)], ['left', 'right', null]);
    // With two rows, the other one is a place too.
    expect([goal(['right'], 900, 20), goal(['right'], 100, 300), goal([], 100, 300)], ['right', null, null]);
  });
}
