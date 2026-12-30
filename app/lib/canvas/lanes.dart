// Several wires between the same two cards. Each gets a lane of its own, so that no wire and no
// arrow lies on another.

import 'dart:math';
import 'dart:ui';

import 'package:flutter/foundation.dart';

import 'cards.dart';

/// `aside` is how far it is from the middle of all of them. The highest wire has the least.
/// `more` is how much more than this wire all of them go down on average. The card where they end
/// is above or below for all of them, so they all bend to the same side.
typedef Lane = ({double aside, double more});

/// So that their steep parts are about 14 pixels apart.
const _apart = 18.0;

/// All lanes together are no wider than this, or a wire would bend before it starts.
const _most = 56.0;

/// Only for the wires that need one.
Map<Wire, Lane> lanesOf(List<Wire> wires, Map<String, Card> cards) {
  final groups = <(String, String), List<({Wire wire, double start, double end})>>{};
  for (final wire in wires) {
    final from = cards[wire.from], to = cards[wire.to];
    if (from == null || to == null) continue;
    (groups[(wire.from, wire.to)] ??= []).add((wire: wire, start: resultPoint(from, Offset.zero, wire.result).dy, end: inputPoint(to, Offset.zero, wire.input).dy));
  }
  final lanes = <Wire, Lane>{};
  for (final group in groups.values) {
    if (group.length < 2) continue;
    mergeSort(group, compare: (a, b) => a.start == b.start ? a.end.compareTo(b.end) : a.start.compareTo(b.start));
    final apart = min(_apart, _most / (group.length - 1));
    final mean = group.fold(0.0, (sum, one) => sum + one.end - one.start) / group.length;
    for (final (i, (:wire, :start, :end)) in group.indexed) {
      lanes[wire] = (aside: (i - (group.length - 1) / 2) * apart, more: mean - (end - start));
    }
  }
  return lanes;
}
