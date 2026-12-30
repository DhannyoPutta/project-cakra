// The projects that show at the same time: all tabs in one row, or two rows next to each other.
// Only this window knows it. Knows nothing of widgets.

import 'dart:convert';
import 'dart:math';

import '../core/door.dart';
import 'row.dart';

/// Projects in one row of tabs, and which one shows.
typedef Side = ({List<int> tabs, int on});

/// The one or two that are there. `active` is where somebody did something last.
typedef Sides = ({List<Side> all, int active});

const Sides none = (all: [], active: 0);

/// After projects opened or closed. `before` is what the row was then.
Sides settled(Sides sides, TabsRow? before, TabsRow now) {
  final wanted = now.wanted, open = [for (final tab in now.tabs) tab.at];
  bool isIn(int at) => sides.all.any((side) => side.tabs.contains(at));
  final all = sides.all.isNotEmpty ? sides.all : [(tabs: const <int>[], on: wanted.at)];
  final isNew = before != null && wanted.times > before.wanted.times;

  int shown(Side side, List<int> tabs) {
    if (isNew && tabs.contains(wanted.at)) return wanted.at;
    if (tabs.contains(side.on) || tabs.isEmpty) return side.on;
    // It was closed, so the one that is now at its place.
    final place = before == null ? -1 : side.tabs.indexOf(side.on);
    if (place >= 0) return tabs[min(place, tabs.length - 1)];
    return tabs.contains(wanted.at) ? wanted.at : tabs.last;
  }

  final next = [
    for (final (i, side) in all.indexed)
      if ([for (final at in open) if (side.tabs.contains(at) || (i == sides.active && !isIn(at))) at] case final tabs) (tabs: tabs, on: shown(side, tabs)),
  ];
  final isWanted = isNew ? next.indexWhere((side) => side.tabs.isNotEmpty && side.on == wanted.at) : -1;
  return _withoutEmpty(next, isWanted >= 0 ? isWanted : sides.active);
}

Sides _withoutEmpty(List<Side> all, int active) {
  final left = [for (final side in all) if (side.tabs.isNotEmpty) side];
  final before = all.take(active).where((side) => side.tabs.isNotEmpty).length;
  final isThere = active < all.length && all[active].tabs.isNotEmpty;
  return (all: left, active: isThere ? before : 0);
}

/// Shows a project in its row.
Sides showing(Sides sides, int at) => (
  all: [for (final side in sides.all) side.tabs.contains(at) ? (tabs: side.tabs, on: at) : side],
  active: max(0, sides.all.indexWhere((side) => side.tabs.contains(at))),
);

/// Somebody does something in this row, so the next project opens there.
Sides using(Sides sides, int index) => index < sides.all.length ? (all: sides.all, active: index) : sides;

/// Where else a project can go, `left` or `right`. With one row, that needs another project that
/// stays there.
List<String> waysOf(Sides sides, int at) {
  final all = sides.all;
  if (!all.any((side) => side.tabs.contains(at))) return const [];
  if (all.length > 1) return all.first.tabs.contains(at) ? const ['right'] : const ['left'];
  return all.single.tabs.length > 1 ? const ['left', 'right'] : const [];
}

/// Where a tab in the hand would go. `x` is from the left of the page and `y` from its top, where
/// the row of tabs is so `high`. Nothing if it would stay.
String? goalOf(List<String> ways, {required double x, required double y, required double width, required double high}) {
  final side = x < width / 2 ? 'left' : 'right';
  // In its own row it is where it was.
  final isRow = ways.length > 1 && y < high;
  return ways.contains(side) && !isRow ? side : null;
}

/// A project in the row on that side. It can have closed since somebody was asked where.
Sides put(Sides sides, int at, String to, TabsRow row) {
  if (!waysOf(sides, at).contains(to)) return sides;
  Side without(Side side) {
    final place = side.tabs.indexOf(at), left = [for (final other in side.tabs) if (other != at) other];
    return (tabs: left, on: side.on == at && left.isNotEmpty ? left[min(place, left.length - 1)] : side.on);
  }

  final Side alone = (tabs: [at], on: at);
  final rest = [for (final side in sides.all) without(side)], into = to == 'left' ? 0 : 1;
  if (rest.length < 2) return _withoutEmpty(to == 'left' ? [alone, ...rest] : [...rest, alone], into);
  // In the order in which they opened.
  final tabs = [for (final tab in row.tabs) if (tab.at == at || rest[into].tabs.contains(tab.at)) tab.at];
  return _withoutEmpty([for (final (i, side) in rest.indexed) i == into ? (tabs: tabs, on: at) : side], into);
}

/// To keep it, and to read it again.
String textOf(Sides sides) => jsonEncode({
  'all': [for (final (:tabs, :on) in sides.all) {'tabs': tabs, 'on': on}],
  'active': sides.active,
});

/// As it was kept, or nothing.
Sides readSides(String? text) {
  try {
    final kept = jsonDecode(text ?? '') as Json;
    final all = [for (final one in kept['all'] as List) (tabs: ((one as Json)['tabs'] as List).cast<int>().toList(), on: one['on'] as int)];
    final active = kept['active'] as int;
    if (all.length < 3 && active >= 0 && active < all.length) return (all: all, active: active);
  } on Object {
    // From another version of the app.
  }
  return none;
}
