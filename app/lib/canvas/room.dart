// Which place cards have while some of them show their settings. The places that are saved are
// those of folded cards, because which cards are open is only how one person looks at them.
// Knows nothing of widgets.

import 'dart:ui';

import 'package:flutter/foundation.dart';

import 'cards.dart';
import 'grid.dart';

/// The same card without its settings.
Card folded(Card card) => card.isOpen ? card.copy(isOpen: false) : card;

/// Where the cards go so that the open ones have room: only down, and only as far as they have
/// to. `places` is where they are when all are folded.
Map<String, Offset> roomFor(List<Card> cards, Map<String, Offset> places) {
  if (!cards.any((card) => card.isOpen)) return places;
  final all = [for (final card in cards) (name: card.name, box: places[card.name]! & card.size, pushes: card.isOpen)];
  // The upper ones first, so that each keeps its place in the order.
  mergeSort(all, compare: (a, b) => a.box.top.compareTo(b.box.top));
  final pushing = <Rect>[], found = <String, Offset>{};
  for (var (:name, :box, :pushes) in all) {
    // One that nothing pushed is as far from the others as it always was. Places are saved in
    // hundredths of a square, so a touch too close is close enough.
    Rect? above() => pushing.where((other) => areTooClose(box.deflate(0.2), other)).firstOrNull;
    for (var next = above(); next != null; next = above()) {
      box = Offset(box.left, next.bottom + square) & box.size;
      pushes = true;
    }
    if (pushes) pushing.add(box);
    found[name] = box.topLeft;
  }
  return {for (final card in cards) card.name: found[card.name]!};
}
