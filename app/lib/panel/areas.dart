// How the cards and the tabs of a step share the room: which tabs stand together, where, and
// how large. Knows nothing of widgets.
//
// A tab is its name, one of `tabs`. Where the cards can be meant too, that is `cards`.

import 'dart:math';
import 'dart:ui';

import '../core/door.dart';
import '../state.dart';

/// These belong to the project and not to the step.
const ofProject = ['Scratchpad', 'Views', 'History', 'Proposals', 'Terminal'];

const ofStep = ['Result', 'Code', 'Setup', 'Output', 'Why', 'Story'];

/// Only while somebody looks closer at a result (`closer/`).
const ofLooking = ['Groups', 'Overview', 'Picked'];

/// Always in this order, wherever they stand.
const tabs = [...ofStep, ...ofProject];

bool isOfProject(String tab) => ofProject.contains(tab);

/// The cards, some tabs in one row, or parts next to each other. The core keeps it as it is.
extension type Part(Json json) {
  Part.cards() : this({'is': 'cards'});
  Part.tabs(List<String> tabs, {bool isFolded = false}) : this({'is': 'tabs', 'tabs': tabs, if (isFolded) 'is_folded': true});
  Part.split(String way, List<Part> parts, List<double> sizes) : this({'is': 'split', 'way': way, 'parts': parts, 'sizes': sizes});

  /// `cards`, `tabs` or `split`.
  String get is_ => json['is'];
  bool get isCards => is_ == 'cards';
  bool get isSplit => is_ == 'split';

  /// All that stand in it.
  List<String> get tabs => switch (is_) {
    'tabs' => (json['tabs'] as List).cast(),
    'split' => [for (final part in parts) ...part.tabs],
    _ => const [],
  };

  /// Whether only the names of its tabs show. Of a split: whether that is so for all of it.
  bool get isFolded => switch (is_) { 'tabs' => json['is_folded'] ?? false, 'split' => parts.every((part) => part.isFolded), _ => false };

  /// Nothing but the cards is open.
  bool get isAllFolded => leaves.every((leaf) => leaf.isCards || leaf.isFolded);

  /// The cards and the areas, in their order in the room.
  List<Part> get leaves => isSplit ? [for (final part in parts) ...part.leaves] : [this];
  bool get hasCards => isCards || (isSplit && parts.any((part) => part.hasCards));

  /// Of a split: `row` or `column`.
  String get way => json['way'];
  List<Part> get parts => listOf(json['parts'], Part.new);

  /// They only say how large the parts are next to each other.
  List<double> get sizes => [for (final size in json['sizes'] as List) (size as num).toDouble()];
}

extension type Arrangement(Json json) {
  Arrangement.of(Part areas, {required bool isHidden}) : this({'is_hidden': isHidden, 'areas': areas});
  bool get isHidden => json['is_hidden'];
  Part get areas => Part(json['areas']);
}

/// The cards and what is next to them.
const _shares = [3.0, 2.0];

/// As it is at first: the project on the left, the step on the right, and below what needs to be wide.
Part usual() => Part.split('row', [
  Part.tabs(const ['Views', 'History', 'Proposals']),
  Part.split('column', [Part.cards(), Part.tabs(const ['Scratchpad', 'Terminal'], isFolded: true)], _shares),
  Part.tabs(ofStep),
], const [280, 676, 452]);

/// All in one row below the cards.
Part together() => Part.split('column', [Part.cards(), Part.tabs(tabs)], _shares);

/// What the core gives as long as nobody moved anything.
bool isUntouched(Arrangement now) {
  final Part(:isSplit, :isAllFolded) = now.areas;
  return !now.isHidden && isSplit && !isAllFolded && '${_shapeOf(now.areas)}${now.areas.sizes}' == '${_shapeOf(together())}$_shares';
}

/// Only which tabs stand where.
Object _shapeOf(Part part) => part.isSplit ? [part.way, for (final one in part.parts) _shapeOf(one)] : part.tabs;

/// Whether everything stands where it did at first, however large it is.
bool isUsual(Part part) => '${_shapeOf(part)}' == '${_shapeOf(usual())}';

/// Those that stand in one row with it.
List<String> tabsWith(Part part, String tab) {
  if (!part.isSplit) return part.tabs.contains(tab) ? part.tabs : const [];
  return part.parts.map((one) => tabsWith(one, tab)).where((all) => all.isNotEmpty).firstOrNull ?? const [];
}

List<String> _sorted(Iterable<String> some) => [for (final tab in const [...ofLooking, ...tabs]) if (some.contains(tab)) tab];
double _sum(Iterable<double> numbers) => numbers.fold(0, (a, b) => a + b);

/// With each part changed, and without what is empty then.
Part? _changed(Part part, Part Function(Part leaf) how) {
  if (!part.isSplit) {
    final now = how(part);
    return now.is_ == 'tabs' && now.tabs.isEmpty ? null : now;
  }
  final parts = <Part>[], sizes = <double>[], before = part.sizes;
  for (final (i, one) in part.parts.indexed) {
    final now = _changed(one, how);
    if (now == null) continue;
    // Of the same way, so they can stand in one row, and each line between them moves alone.
    if (now.isSplit && now.way == part.way) {
      final its = now.sizes, all = _sum(its);
      parts.addAll(now.parts);
      sizes.addAll([for (final size in its) size * before[i] / all]);
    } else {
      parts.add(now);
      sizes.add(before[i]);
    }
  }
  return parts.length < 2 ? parts.firstOrNull : Part.split(part.way, parts, sizes);
}

/// The same area with other tabs.
Part _with(Part leaf, List<String> tabs) => Part.tabs(_sorted(tabs), isFolded: leaf.isFolded);

/// With each area folded or open.
Part folding(Part part, bool Function(Part leaf) isFolded) => _changed(part, (leaf) => leaf.isCards ? leaf : Part.tabs(leaf.tabs, isFolded: isFolded(leaf)))!;

/// Folded as another one, which has the same areas.
Part foldedAs(Part part, Part other) {
  final folded = tabsFolded(other);
  return folding(part, (leaf) => folded.contains(leaf.tabs.first));
}

/// So wide the cards are at least before something beside them folds by itself.
const _wideCards = 420.0;

/// As much of it open as there is room for. The areas on the left fold first, then those on the right, the
/// results as the last ones, and never the area with the tab `last`, which somebody opened just now.
Part fitting(Part part, Rect box, String? last) {
  final left = tabsAt(part, 'left'), right = tabsAt(part, 'right');
  int turnOf(Part leaf) => leaf.tabs.any(left.contains) ? 0 : leaf.tabs.contains('Result') ? 2 : 1;
  final beside = [for (final leaf in part.leaves) if (!leaf.isFolded && !leaf.tabs.contains(last) && leaf.tabs.any([...left, ...right].contains)) leaf];
  for (final turn in const [0, 1, 2]) {
    for (final next in beside.where((leaf) => turnOf(leaf) == turn)) {
      if (laid(part, box).leaves.firstWhere((leaf) => leaf.tabs == null).box.width >= _wideCards) return part;
      part = folding(part, (leaf) => leaf.isFolded || leaf.tabs.contains(next.tabs.first));
    }
  }
  return part;
}

/// All tabs of which only the names show.
List<String> tabsFolded(Part part) => [for (final leaf in part.leaves) if (leaf.isFolded) ...leaf.tabs];

/// All tabs on one side of the cards. The side is that of the split that parts them.
List<String> tabsAt(Part part, String side) {
  if (!part.isSplit || !part.hasCards) return const [];
  final (before, after) = part.way == 'row' ? ('left', 'right') : ('top', 'bottom');
  final parts = part.parts, own = parts.indexWhere((one) => one.hasCards);
  return [
    for (final (i, one) in parts.indexed)
      if (i == own) ...tabsAt(one, side) else if ((i < own ? before : after) == side) ...one.tabs,
  ];
}

/// As it was kept, together with the tabs that are new since then.
Part whole(Part part) {
  final there = part.tabs, missing = [for (final tab in tabs) if (!there.contains(tab)) tab];
  if (missing.isEmpty) return part;
  if (there.isEmpty) return usual();
  return _changed(part, (leaf) => leaf.tabs.contains(there.last) ? _with(leaf, [...leaf.tabs, ...missing]) : leaf)!;
}

/// Where tabs can go: into the row of the tab `at`, or with a `side`, to a new area next to it.
/// An area is named by a tab that stands in it. The side is `left`, `right`, `top` or `bottom`.
typedef Goal = ({String at, String? side});

const sides = ['left', 'right', 'top', 'bottom'];

String sideWords(String side) => switch (side) { 'left' => 'On the left', 'right' => 'On the right', 'top' => 'Above', _ => 'Below' };
String goalWords(Goal goal) => goal.side == null ? 'Together with ${goal.at}' : sideWords(goal.side!);

/// The tabs somewhere else.
Part moved(Part part, List<String> some, Goal goal) {
  final area = Part.tabs(_sorted(some));
  return _changed(part, (leaf) {
    final rest = leaf.isCards ? leaf : _with(leaf, [for (final tab in leaf.tabs) if (!some.contains(tab)) tab]);
    final hasGoal = rest.isCards ? goal.at == 'cards' : rest.tabs.contains(goal.at), side = goal.side;
    if (!hasGoal) return rest;
    if (side == null) return rest.isCards ? rest : Part.tabs(_sorted([...rest.tabs, ...some]));
    final isFirst = side == 'left' || side == 'top';
    return Part.split(
      side == 'left' || side == 'right' ? 'row' : 'column',
      isFirst ? [area, rest] : [rest, area],
      !rest.isCards ? const [1, 1] : isFirst ? _shares.reversed.toList() : _shares,
    );
  })!;
}

/// Between two parts, with the line in the middle of it.
const gap = 12.0;

/// The row with the tabs.
const row = 38.0;

/// The room is never lower. Less is only a part of what the board needs.
const lowest = 420.0;

/// Less would show nothing.
const _leastCards = Size(260, 172), _leastTabs = Size(220, 110);

/// What a part needs.
Size leastOf(Part part) {
  if (part.isFolded) return const Size(row, row);
  if (!part.isSplit) return part.isCards ? _leastCards : _leastTabs;
  final each = [for (final one in part.parts) leastOf(one)], gaps = gap * (each.length - 1);
  final wide = each.map((size) => size.width), high = each.map((size) => size.height);
  return part.way == 'row' ? Size(_sum(wide) + gaps, high.reduce(max)) : Size(wide.reduce(max), _sum(high) + gaps);
}

/// A line that can be moved. `path` says to which split it belongs, and `after` which part comes
/// before it. `size` is that of what comes before it, and `least` and `most` how small and large
/// that can be.
typedef Edge = ({Rect box, String way, List<int> path, int after, double size, double least, double most});

/// `tabs` is nothing for the cards. `fold` is nothing while it is open, and else what is left of it: a
/// `rail` as high as the room, or a `row`. `side` is where it stands, as the one who folds it sees it.
typedef Leaf = ({Rect box, List<String>? tabs, String? fold, String side});
typedef Laid = ({List<Leaf> leaves, List<Edge> edges});

/// The part of a box that begins there along its way.
Rect _along(String way, Rect box, double at, double size) =>
    way == 'row' ? Rect.fromLTWH(at, box.top, size, box.height) : Rect.fromLTWH(box.left, at, box.width, size);
double _startOf(String way, Rect box) => way == 'row' ? box.left : box.top;

/// What each part of a split needs, and what it gets in this box. One that is folded gets no more than it needs.
({List<double> leasts, List<double> sizes}) _sizesOf(Part split, List<Part> parts, Rect box) {
  final isRow = split.way == 'row', isAll = split.isFolded, folded = [for (final one in parts) !isAll && one.isFolded];
  final leasts = [for (final one in parts) isRow ? leastOf(one).width : leastOf(one).height];
  List<T> open<T>(List<T> all) => [for (final (i, one) in all.indexed) if (!folded[i]) one];
  final room = (isRow ? box.width : box.height) - gap * (parts.length - 1) - row * folded.where((is_) => is_).length;
  final shared = _shared(open(split.sizes), open(leasts), max(0, room)).iterator;
  return (leasts: leasts, sizes: [for (final is_ in folded) is_ ? row : (shared..moveNext()).current]);
}

/// Where everything is.
Laid laid(Part part, Rect box) => _laid(part, box, const [], 'column', 'bottom');

/// `foldWay` is the way of the split in which a part folds, and `side` where the part stands in it.
Laid _laid(Part part, Rect box, List<int> path, String foldWay, String side) {
  if (!part.isSplit) {
    final fold = !part.isFolded ? null : foldWay == 'row' ? 'rail' : 'row';
    return (leaves: [(box: box, tabs: part.isCards ? null : part.tabs, fold: fold, side: side)], edges: []);
  }
  final way = part.way, parts = part.parts, isAll = part.isFolded, own = max(0, parts.indexWhere((one) => one.hasCards));
  final (before, after) = way == 'row' ? ('left', 'right') : ('top', 'bottom');
  final (:leasts, :sizes) = _sizesOf(part, parts, box);
  final leaves = <Leaf>[], edges = <Edge>[];
  var at = _startOf(way, box);
  for (final (i, one) in parts.indexed) {
    final mine = sizes[i], inner = _laid(one, _along(way, box, at, mine), [...path, i], isAll ? foldWay : way, isAll ? side : i > own || (i == own && i > 0) ? after : before);
    leaves.addAll(inner.leaves);
    edges.addAll(inner.edges);
    at += mine;
    if (i == parts.length - 1) break;
    // What is folded has no size to change.
    if (!one.isFolded && !parts[i + 1].isFolded) edges.add((
      box: _along(way, box, at, gap), way: way, path: path, after: i, size: mine,
      least: min(mine, leasts[i]), most: max(mine, mine + sizes[i + 1] - leasts[i + 1]),
    ));
    at += gap;
  }
  return (leaves: leaves, edges: edges);
}

/// The largest area. A question stands there, because nobody should have to look for it.
Leaf? largestOf(Laid now) {
  double surface(Leaf leaf) => leaf.box.width * leaf.box.height;
  return now.leaves.where((leaf) => leaf.tabs != null && leaf.fold == null).fold(null, (best, leaf) => best == null || surface(leaf) > surface(best) ? leaf : best);
}

double _round(double size) => (size + 0.5).floorToDouble();

/// Whole pixels for each, with the least first and the rest as wished.
List<double> _shared(List<double> wishes, List<double> leasts, double room) {
  // Not even that much: then all of them are too small, and none is gone.
  if (_sum(leasts) >= room) return _rounded(leasts, room);
  final atLeast = <int>{};
  while (true) {
    final free = [for (var i = 0; i < wishes.length; i++) if (!atLeast.contains(i)) i];
    final left = room - _sum(atLeast.map((i) => leasts[i])), all = _sum(free.map((i) => wishes[i]));
    final sizes = [for (final (i, wish) in wishes.indexed) atLeast.contains(i) ? leasts[i] : left * wish / all];
    final small = [for (final i in free) if (sizes[i] < leasts[i]) i];
    if (small.isEmpty) return _rounded(sizes, room);
    atLeast.addAll(small);
  }
}

/// Together they are exactly the room.
List<double> _rounded(List<double> sizes, double room) {
  final all = _sum(sizes);
  var before = 0.0, end = 0.0;
  return [
    for (final size in sizes)
      () {
        end += size * max(room, 0) / all;
        final mine = _round(end) - before;
        before += mine;
        return mine;
      }(),
  ];
}

/// With the line somewhere else: `size` is what comes before it then.
Part resized(Part part, Edge edge, double size, Rect box) {
  final mine = _round(min(edge.most, max(edge.least, size)));
  return _atPath(part, box, edge.path, (split, sizes) => _withFirst(split, sizes, edge.after, mine));
}

/// With the line where it would be at first.
Part evened(Part part, Edge edge, Rect box) {
  final after = edge.after;
  var first = usual();
  final isFirst = isUsual(part);
  if (isFirst) edge.path.forEach((i) => first = first.parts[i]);
  double share(Part split, int i) => isFirst ? first.sizes[i] : _shares[split.parts[i].hasCards ? 0 : 1];
  return _atPath(part, box, edge.path, (split, sizes) {
    final one = share(split, after), other = share(split, after + 1);
    return _withFirst(split, sizes, after, _round((sizes[after] + sizes[after + 1]) * one / (one + other)));
  });
}

/// The two parts around a line share what they had.
Part _withFirst(Part split, List<double> sizes, int after, double mine) {
  final both = sizes[after] + sizes[after + 1];
  return Part.split(split.way, split.parts, [...sizes.take(after), mine, both - mine, ...sizes.skip(after + 2)]);
}

/// Changes one split, and gives it the sizes that it has on the screen now.
Part _atPath(Part part, Rect box, List<int> path, Part Function(Part split, List<double> sizes) how) {
  if (!part.isSplit) return part;
  final way = part.way, parts = part.parts, sizes = _sizesOf(part, parts, box).sizes;
  if (path.isEmpty) {
    // What is folded keeps the size that it has when it opens, measured as the others are now.
    var now = 0.0, wished = 0.0;
    for (final (i, one) in parts.indexed) {
      if (!one.isFolded) (now, wished) = (now + sizes[i], wished + part.sizes[i]);
    }
    return how(part, [for (final (i, one) in parts.indexed) one.isFolded ? part.sizes[i] * now / wished : sizes[i]]);
  }
  final first = path.first, at = _startOf(way, box) + _sum(sizes.take(first)) + gap * first;
  final inner = _along(way, box, at, sizes[first]);
  return Part.split(way, [for (final (i, one) in parts.indexed) i == first ? _atPath(one, inner, path.sublist(1), how) : one], part.sizes);
}

/// So near to an edge of an area, tabs go next to it and not into it. A part of its size.
const _near = 0.28;

/// Where the tabs go if they are let go there, and the box that shows it.
({Goal goal, Rect box})? goalAt(Laid now, List<String> some, Offset at) {
  Leaf? leaf;
  var least = double.infinity;
  for (final one in now.leaves) {
    final box = one.box;
    final outside = Offset(max(max(box.left - at.dx, 0), at.dx - box.right), max(max(box.top - at.dy, 0), at.dy - box.bottom)).distance;
    if (outside < least) (leaf, least) = (one, outside);
  }
  if (leaf == null) return null;
  final (:box, tabs: there, :fold, side: _) = leaf;
  final far = {
    'left': (at.dx - box.left) / box.width,
    'right': (box.right - at.dx) / box.width,
    'top': (at.dy - box.top) / box.height,
    'bottom': (box.bottom - at.dy) / box.height,
  };
  final side = sides.reduce((best, one) => far[one]! < far[best]! ? one : best);
  if (there == null) return (goal: (at: 'cards', side: side), box: _cutOf(box, side, _shares[1] / _sum(_shares)));
  // Nothing would stay there.
  final other = there.where((tab) => !some.contains(tab)).firstOrNull;
  if (other == null) return null;
  if (fold != null || at.dy < box.top + row || far[side]! > _near) return some.every(there.contains) ? null : (goal: (at: other, side: null), box: box);
  return (goal: (at: other, side: side), box: _cutOf(box, side, 1 / 2));
}

/// A part of a box, on one side of it.
Rect _cutOf(Rect box, String side, double part) {
  final wide = box.width * part, high = box.height * part;
  return switch (side) {
    'left' => Rect.fromLTWH(box.left, box.top, wide, box.height),
    'right' => Rect.fromLTWH(box.right - wide, box.top, wide, box.height),
    'top' => Rect.fromLTWH(box.left, box.top, box.width, high),
    _ => Rect.fromLTWH(box.left, box.bottom - high, box.width, high),
  };
}

/// What is open. `picked` is what the user opened since the step is shown, one for each area, and
/// `before` what was open until then.
typedef OpenTabs = ({List<String> picked, List<String> before});

/// With another tab open in the area of `area`.
OpenTabs picking(OpenTabs open, String tab, List<String> area) =>
    (picked: [tab, for (final other in open.picked) if (other != tab && !area.contains(other)) other], before: open.before);

/// Another step is there, and `first` is what to open for it. The terminal and the scratchpad are
/// not about the step, so whoever works in one keeps it.
OpenTabs nextStep(OpenTabs open, String? first) =>
    (picked: first != null ? [first] : [...open.picked.where(isOfProject)], before: orderOf(open, isFailed: false));

/// The user wants to see a step, also if something of the project stands there now.
OpenTabs onlyOfStep(OpenTabs open) => (picked: [for (final tab in open.picked) if (!isOfProject(tab)) tab], before: open.before);

/// What one looks for first. If it failed, that is the reason.
List<String> orderOf(OpenTabs open, {required bool isFailed}) => [...{...open.picked, if (isFailed) 'Output', 'Result', ...open.before}];

/// The one that is open in an area. Nothing if none of them is there.
String? openIn(List<String> area, List<String> order) => order.where(area.contains).firstOrNull ?? area.firstOrNull;

/// An area that shows `open`. What is in it stays the same for as long as `id` is.
typedef KnownArea = ({int id, List<String> tabs, String open});

/// The same areas as before get the same names, wherever they stand now. What shows is what can
/// have something half typed in it, so its name goes with it.
List<KnownArea> named(List<KnownArea> before, List<({List<String> tabs, String open})> now) {
  final left = [...before];
  int? take(bool Function(KnownArea old) fits) {
    final place = left.indexWhere(fits);
    return place < 0 ? null : left.removeAt(place).id;
  }

  final same = [for (final one in now) take((old) => old.open == one.open)];
  var newest = before.fold(0, (most, one) => max(most, one.id));
  return [
    for (final (i, one) in now.indexed)
      (id: same[i] ?? take((old) => old.tabs.any(one.tabs.contains)) ?? (newest += 1), tabs: one.tabs, open: one.open),
  ];
}
