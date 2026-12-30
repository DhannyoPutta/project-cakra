// Puts all cards in order of work, each as level as possible with what feeds it (D15).
// Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

import 'package:flutter/foundation.dart';

import 'cards.dart';
import 'grid.dart';

/// Between two columns there is room for wires, and between two cards one square of air.
const _betweenColumns = 4 * square, _betweenCards = 2 * square;

/// Something in a column: a card, or the way of a wire past that column.
class _Item {
  _Item(this.name, {required this.height, required this.wants, required this.level});
  final String? name;
  final double height;

  /// Where its top wants to be, and how high the wires come in that lead to it.
  final double? wants;
  final double level;
  double y = 0;
}

Map<String, Offset> tidy(List<Card> cards, List<Wire> wires) {
  final byName = {for (final card in cards) card.name: card};
  final known = [for (final wire in wires) if (byName.containsKey(wire.from) && byName.containsKey(wire.to)) wire];
  final into = <String, List<Wire>>{}, outOf = <String, List<Wire>>{};
  for (final wire in known) {
    (into[wire.to] ??= []).add(wire);
    (outOf[wire.from] ??= []).add(wire);
  }

  // A card is one column after the last one that feeds it.
  final columnOf = <String, int>{};
  int find(String name, Set<String> above) {
    final before = columnOf[name];
    if (before != null) return before;
    // The project has no circles, but a mistake must not hang the app.
    if (above.contains(name)) return 0;
    final path = {...above, name};
    return columnOf[name] = [0, for (final wire in into[name] ?? const <Wire>[]) find(wire.from, path) + 1].reduce(max);
  }

  for (final card in cards) {
    find(card.name, const {});
  }
  // Data that is only needed later stands next to the first card that needs it.
  for (final Card(:name) in cards) {
    final needed = outOf[name];
    if (!into.containsKey(name) && needed != null) columnOf[name] = [for (final wire in needed) columnOf[wire.to]!].reduce(min) - 1;
  }

  final columns = <List<_Item>>[];
  final itemOf = <String, _Item>{};

  /// Where each wire is in the column it passed last.
  final levelOf = <Wire, double>{};
  final last = columnOf.values.fold(-1, max);
  for (var column = 0; column <= last; column++) {
    final items = <_Item>[], passing = <(Wire, _Item)>[];
    for (final card in cards) {
      if (columnOf[card.name] != column) continue;
      // How far down the card would be if each wire into it were straight.
      final feeds = [
        for (final wire in into[card.name] ?? const <Wire>[])
          if (levelOf[wire] case final level?) (level: level, below: inputPoint(card, Offset.zero, wire.input).dy),
      ];
      final item = _Item(
        card.name, height: card.size.height,
        wants: _middleOf([for (final feed in feeds) feed.level - feed.below]), level: _middleOf([for (final feed in feeds) feed.level]) ?? double.infinity,
      );
      items.add(item);
      itemOf[card.name] = item;
    }
    for (final wire in known) {
      if (columnOf[wire.from]! >= column || columnOf[wire.to]! <= column) continue;
      final item = _Item(null, height: 0, wants: levelOf[wire], level: levelOf[wire]!);
      items.add(item);
      passing.add((wire, item));
    }
    _place(items);
    columns.add(items);
    for (final (wire, item) in passing) {
      levelOf[wire] = item.y;
    }
    for (final wire in known) {
      if (columnOf[wire.from] == column) levelOf[wire] = itemOf[wire.from]!.y + resultPoint(byName[wire.from]!, Offset.zero, wire.result).dy;
    }
  }

  final places = <String, Offset>{};
  final top = itemOf.values.fold(0.0, (top, item) => min(top, item.y));
  var x = 0.0;
  for (final items in columns) {
    var widest = 0.0;
    for (final _Item(:name, :y) in items) {
      if (name == null) continue;
      places[name] = Offset(x, y - top);
      widest = max(widest, byName[name]!.size.width);
    }
    x += widest + _betweenColumns;
  }
  return places;
}

double? _middleOf(List<double> levels) => levels.isEmpty ? null : levels.reduce((sum, level) => sum + level) / levels.length;

typedef _Block = ({List<_Item> items, double height, double sum});

/// Puts the items of a column below each other, each as near as possible to where it wants
/// to be. Items that would touch become a block, which goes where its items want on average.
void _place(List<_Item> items) {
  // Wires that only pass go over the cards that the same result leads to.
  int isCard(_Item item) => item.name == null ? 0 : 1;
  mergeSort(items, compare: (a, b) => a.level == b.level ? isCard(a) - isCard(b) : a.level.compareTo(b.level));
  double topOf(_Block block) => block.sum / block.items.length;
  final blocks = <_Block>[];
  // Without a wish, a card stays behind the one before it.
  var before = 0.0;
  for (final item in items) {
    before = item.wants ?? before;
    _Block block = (items: [item], height: item.height, sum: before);
    while (blocks.isNotEmpty) {
      final above = blocks.last, next = above.height + _betweenCards;
      if (topOf(above) + next <= topOf(block)) break;
      blocks.removeLast();
      block = (items: [...above.items, ...block.items], height: next + block.height, sum: above.sum + block.sum - next * block.items.length);
    }
    blocks.add(block);
  }
  var free = double.negativeInfinity;
  for (final block in blocks) {
    var y = max(free, (topOf(block) / square + 0.5).floorToDouble() * square + 0.0);
    for (final item in block.items) {
      item.y = y;
      y += item.height + _betweenCards;
    }
    free = y;
  }
}
