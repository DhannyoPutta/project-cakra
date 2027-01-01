// How many files stand on a wall: in which groups, in which order, and where each one is. Knows
// nothing of widgets.

import 'dart:math';
import 'dart:typed_data';

import 'told.dart';

/// What somebody chose.
class Order {
  const Order({this.group, this.by = byName, this.isDown = false, this.only, this.isOnlyWrong = false, this.isOnlyTold = false, this.find = ''});

  /// The column that makes the groups, `pairs` for what it is and what the guess is, or nothing for one group.
  final String? group;
  static const pairs = 'pairs ';

  /// The column with the numbers, `byName`, or `byMistake` for the surest wrong ones first.
  final String by;
  static const byName = 'name ', byMistake = 'mistake ';
  final bool isDown;

  /// Only this group.
  final String? only;
  final bool isOnlyWrong;

  /// Only files that have a row in the table.
  final bool isOnlyTold;

  /// Only files with these words in their name, or in what is said about them.
  final String find;

  Order copy({String? Function()? group, String? by, bool? isDown, String? Function()? only, bool? isOnlyWrong, bool? isOnlyTold, String? find}) => Order(
    group: group == null ? this.group : group(), by: by ?? this.by, isDown: isDown ?? this.isDown, only: only == null ? this.only : only(),
    isOnlyWrong: isOnlyWrong ?? this.isOnlyWrong, isOnlyTold: isOnlyTold ?? this.isOnlyTold, find: find ?? this.find,
  );
}

/// One group: its files by their places in the list.
class Group {
  Group(this.name, this.members, this.wrong);

  /// Nothing for files that belong to none.
  final String? name;
  final Int32List members;

  /// How many of them have a wrong guess.
  final int wrong;
}

class Plan {
  Plan._(this.groups, this.pair, this.sure) {
    var before = 0;
    for (final group in groups) {
      _before.add(before);
      before += group.members.length;
    }
    many = before;
  }

  /// All groups are counted, also those that do not show because of `only`.
  factory Plan(List<String> names, List<Column> columns, Order order, {Told? told}) {
    final byName = {for (final one in columns) one.name: one}, pair = pairIn(columns), numbers = byName[order.by]?.numbers;
    final sure = numbers ?? (pair == null ? null : sureIn(columns)?.numbers), find = order.find.trim().toLowerCase();
    bool has(int thing) => names[thing].toLowerCase().contains(find) || columns.any((one) => !one.isNumber && (one.wordOf(thing)?.toLowerCase().contains(find) ?? false));

    final group = byName[order.group], isPairs = order.group == Order.pairs && pair != null;
    final all = <String?, List<int>>{}, wrong = <String?, int>{};
    for (var thing = 0; thing < names.length; thing++) {
      final isIt = pair == null ? null : isWrong(pair, thing);
      if (order.isOnlyWrong && isIt != true) continue;
      if (order.isOnlyTold && told != null && !told.has(thing)) continue;
      if (find.isNotEmpty && !has(thing)) continue;
      final name = isPairs ? _pairName(pair, thing) : group?.shownOf(thing);
      (all[name] ??= []).add(thing);
      if (isIt ?? false) wrong[name] = (wrong[name] ?? 0) + 1;
    }
    int compare(int a, int b) {
      final by = switch (order.by) {
        Order.byMistake when pair != null => _mistakes(pair, sure, a, b),
        Order.byName => 0,
        _ when numbers != null => _numbers(numbers[a], numbers[b], isDown: order.isDown),
        _ => 0,
      };
      // The list has them in the order of their names.
      return by != 0 ? by : order.by == Order.byName && order.isDown ? b - a : a - b;
    }

    final made = [for (final MapEntry(:key, :value) in all.entries) Group(key, Int32List.fromList(value..sort(compare)), wrong[key] ?? 0)];
    // Those with most mistakes come first, and what belongs nowhere comes last.
    made.sort((a, b) {
      if ((a.name == null) != (b.name == null)) return a.name == null ? 1 : -1;
      if (isPairs || order.by == Order.byMistake) {
        final by = b.wrong - a.wrong;
        if (by != 0) return by;
      }
      return _words(a.name ?? '', b.name ?? '');
    });
    return Plan._(made, pair, sure);
  }

  final List<Group> groups;
  final Pair? pair;

  /// How sure the model is of each guess, or the numbers of the order.
  final List<double?>? sure;

  /// How many files come before each group.
  final _before = <int>[];
  late final int many;

  int get wrong => groups.fold(0, (all, one) => all + one.wrong);

  int beforeOf(int group) => _before[group];

  /// The group in which this place is, with the first ones first, and the place in it.
  ({int group, int at}) find(int place) {
    var low = 0, high = groups.length - 1;
    while (low < high) {
      final middle = (low + high + 1) >> 1;
      _before[middle] <= place ? low = middle : high = middle - 1;
    }
    return (group: low, at: place - _before[low]);
  }

  int thingAt(int place) {
    final (:group, :at) = find(place);
    return groups[group].members[at];
  }

  /// Only one of its groups, for a wall that shows no others.
  Plan only(String? name) => Plan._([for (final one in groups) if (one.name == name) one], pair, sure);
}

String _pairName(Pair pair, int thing) => '${lastOf(pair.truth.wordOf(thing) ?? 'not known')} → ${lastOf(pair.guess.wordOf(thing) ?? 'no guess')}';

/// What is not there comes last, whichever way it goes.
int _numbers(double? a, double? b, {required bool isDown}) {
  if (a == null || b == null) return a == b ? 0 : a == null ? 1 : -1;
  return isDown ? b.compareTo(a) : a.compareTo(b);
}

/// First the wrong ones, with the surest first, and then the right ones, with the least sure first.
int _mistakes(Pair pair, List<double?>? sure, int a, int b) {
  final wrongA = isWrong(pair, a) ?? false, wrongB = isWrong(pair, b) ?? false;
  if (wrongA != wrongB) return wrongA ? -1 : 1;
  return sure == null ? 0 : _numbers(sure[a], sure[b], isDown: wrongA);
}

/// Words with numbers in them go by these: `room 2` before `room 10`.
int _words(String a, String b) {
  final parts = RegExp(r'\d+|\D+');
  final all = [parts.allMatches(a).toList(), parts.allMatches(b).toList()];
  for (var i = 0; i < min(all[0].length, all[1].length); i++) {
    final one = all[0][i][0]!, other = all[1][i][0]!, first = int.tryParse(one), second = int.tryParse(other);
    final by = first != null && second != null ? first.compareTo(second) : one.toLowerCase().compareTo(other.toLowerCase());
    if (by != 0) return by;
  }
  return all[0].length - all[1].length;
}

final _sure = RegExp('sure|conf|score|prob|certain', caseSensitive: false);

/// The column that says how sure a guess is.
Column? sureIn(List<Column> columns) {
  final numbers = [for (final one in columns) if (one.isNumber) one];
  return numbers.where((one) => _sure.hasMatch(one.name)).firstOrNull;
}

/// Where each file of a plan is, on a wall this wide with tiles this large. All that is asked is
/// worked out, so that half a million of them need no list.
class Wall {
  Wall(this.plan, {required this.wide, required double tile, required this.hasHeads}) {
    // As many as fit, and then as large as it takes to fill the row.
    across = max(1, ((wide + gap) / (tile + gap)).floor());
    size = (wide - gap * (across - 1)) / across;
    var top = 0.0;
    for (final group in plan.groups) {
      _tops.add(top);
      top += (hasHeads ? head : 0) + rowsOf(group) * (size + gap) - gap + (hasHeads ? below : 0);
    }
    high = max(0, top - (hasHeads ? below : 0));
  }

  final Plan plan;
  final double wide;
  final bool hasHeads;
  static const gap = 2.0, head = 28.0, below = 12.0;

  late final int across;
  late final double size, high;
  final _tops = <double>[];

  int rowsOf(Group group) => (group.members.length / across).ceil();
  double topOf(int group) => _tops[group];

  double get _heads => hasHeads ? head : 0;

  /// The left upper corner of a place.
  ({double x, double y}) spotOf(int place) {
    final (:group, :at) = plan.find(place);
    return (x: at % across * (size + gap), y: _tops[group] + _heads + (at ~/ across) * (size + gap));
  }

  /// The groups that show between two heights.
  Iterable<int> groupsIn(double from, double to) sync* {
    for (var i = _groupAt(from); i < plan.groups.length && _tops[i] <= to; i++) {
      yield i;
    }
  }

  int _groupAt(double y) {
    var low = 0, high = plan.groups.length - 1;
    while (low < high) {
      final middle = (low + high + 1) >> 1;
      _tops[middle] <= y ? low = middle : high = middle - 1;
    }
    return max(0, low);
  }

  /// The places of a group that show between two heights: the first one, and the one after the last.
  ({int from, int to}) placesIn(int group, double from, double to) {
    final many = plan.groups[group].members.length, top = _tops[group] + _heads, first = plan.beforeOf(group);
    int rowAt(double y) => ((y - top) / (size + gap)).floor();
    final low = max(0, rowAt(from)) * across, high = (rowAt(to) + 1) * across;
    return (from: first + min(many, low), to: first + min(many, max(low, high)));
  }

  /// The place that is there, or nothing.
  int? placeAt(double x, double y) {
    if (plan.many == 0 || x < 0 || x >= wide || y < 0) return null;
    final group = _groupAt(y), row = ((y - _tops[group] - _heads) / (size + gap)).floor(), column = min(across - 1, x ~/ (size + gap));
    if (row < 0) return null;
    final at = row * across + column;
    return at < plan.groups[group].members.length ? plan.beforeOf(group) + at : null;
  }

  /// About which places show between two heights, for the box in the strip below.
  ({int from, int to}) seenIn(double from, double to) {
    int? first, last;
    for (final group in groupsIn(from, to)) {
      final seen = placesIn(group, from, to);
      if (seen.from < seen.to) (first, last) = (first ?? seen.from, seen.to);
    }
    return (from: first ?? 0, to: last ?? 0);
  }

  /// One place further in a direction. Up and down go to the next row, also into another group.
  int step(int place, {int across = 0, int down = 0}) {
    if (down == 0) return (place + across).clamp(0, plan.many - 1);
    final (:group, :at) = plan.find(place);
    final column = at % this.across;
    final next = at + down * this.across, many = plan.groups[group].members.length;
    if (next >= 0 && next < many) return place + down * this.across;
    // The last row can be shorter.
    if (down > 0 && at ~/ this.across < (many - 1) ~/ this.across) return plan.beforeOf(group) + many - 1;
    final other = group + down;
    if (other < 0 || other >= plan.groups.length) return place;
    final its = plan.groups[other].members.length, row = down > 0 ? 0 : (its - 1) ~/ this.across;
    return plan.beforeOf(other) + min(its - 1, row * this.across + column);
  }
}
