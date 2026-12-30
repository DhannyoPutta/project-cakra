// Where the beginning of a story stands on the board: near its card, and on no card if there is
// room. Knows nothing of widgets.

import 'dart:ui';

/// Between a card and its story.
const _gap = 8.0;
const _widest = 200.0, _narrowest = 140.0;

/// The name and one line, or two.
const _low = 40.0, _high = 55.0;

/// So many letters fit into one line, for each pixel. A little less than it is.
const _perPixel = 0.165;

/// Of a story with these words.
Size sizeOfNote(String words, Size card) {
  final width = card.width.clamp(_narrowest, _widest);
  return Size(width, words.length <= (width - 20) * _perPixel ? _low : _high);
}

/// Below the card, above it, or beside it. If nothing is free, below it.
Rect _placeOf(Rect card, Size size, List<Rect> others) {
  final below = Offset(card.left, card.bottom + _gap) & size;
  final all = [
    below,
    Offset(card.left, card.top - size.height - _gap) & size,
    Offset(card.right + _gap, card.top) & size,
    Offset(card.left - size.width - _gap, card.top) & size,
  ];
  return all.where((box) => !others.any(box.overlaps)).firstOrNull ?? below;
}

/// Where all of them stand, by the name of their card.
Map<String, Rect> notesOf(Map<String, String> words, Map<String, Rect> cards) {
  final taken = [...cards.values];
  final notes = <String, Rect>{};
  for (final MapEntry(key: name, value: card) in cards.entries) {
    final own = words[name];
    if (own != null) taken.add(notes[name] = _placeOf(card, sizeOfNote(own, card.size), taken));
  }
  return notes;
}
