// Where the beginnings of the stories stand on the board.

import 'dart:ui';

import 'package:cakrawala_app/canvas/notes.dart';
import 'package:flutter_test/flutter_test.dart';

const _card = Size(160, 100);
Rect _at(double x, double y) => Offset(x, y) & _card;

void main() {
  test('a story stands below its card, or where nothing is over it', () {
    final size = sizeOfNote('Short.', _card);
    Map<String, Rect> place(Map<String, Rect> cards, [List<String> words = const ['a']]) => notesOf({for (final name in words) name: 'Short.'}, cards);
    expect(place({'a': _at(0, 0)})['a'], const Offset(0, 108) & size);
    expect(place({'a': _at(0, 0), 'b': _at(0, 120)})['a'], Offset(0, -8 - size.height) & size);
    final between = {'a': _at(0, 0), 'b': _at(0, 120), 'c': _at(0, -120)};
    expect(place(between)['a'], const Offset(168, 0) & size);
    // With no room anywhere it stands below, and a card without a story has none.
    expect(place({...between, 'd': _at(170, 0), 'e': _at(-170, 0)}), {'a': const Offset(0, 108) & size});
    // Two of them are not over each other.
    final two = place({'a': _at(0, 0), 'b': _at(0, 220)}, ['a', 'b']);
    expect((two['a']!.top, two['b']!.top), (108, 328));
  });

  test('a longer story gets another line, and a wide card no wider one', () {
    expect(sizeOfNote('Short.', _card).height, lessThan(sizeOfNote('This one needs a second line because it says more.', _card).height));
    expect(sizeOfNote('Short.', const Size(400, 100)).width, 200);
    expect(sizeOfNote('Short.', const Size(90, 100)).width, 140);
  });
}
