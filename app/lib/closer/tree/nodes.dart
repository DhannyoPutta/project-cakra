// The branches that somebody opened, and which row each of them has. A list can have a million
// things in it, and only those that show are here. Knows nothing of widgets.

import 'dart:math';

import '../../core/door.dart';
import '../../state.dart' show listOf;

/// One value. Before the core said what it is, it has only its number.
class Node {
  Node(this.parent, this.number);
  final Node? parent;
  final int number;

  Json? json;
  bool get isKnown => json != null;
  String? get key => json?['key'];
  int get at => json!['at'];
  int get end => json!['end'];

  /// `object`, `list`, `text`, `number`, `yes_no`, `null` or `broken`.
  String get kind => json?['kind'] ?? '';

  /// Its value. Nothing for a branch.
  String get words => json?['words'] ?? '';
  bool get isCut => json?['is_cut'] ?? false;
  bool get isBranch => kind == 'object' || kind == 'list';
  int count = 0;

  /// The first ones in it.
  List<({String? key, String kind, String words, bool isCut, int count})> get first => [
    for (final one in listOf(json?['first'], (Json one) => one)) (key: one['key'], kind: one['kind'], words: one['words'], isCut: one['is_cut'], count: one['count']),
  ];

  bool isOpen = false;
  final _inside = <int, Node>{};

  /// Those that are open, in their order.
  List<Node> _opened = const [];

  Node child(int number) => _inside[number] ??= Node(this, number);
  Node? known(int number) => _inside[number];

  /// How many rows it needs, with what is open in it.
  int rows = 1;

  int get deep => parent == null ? -1 : parent!.deep + 1;

  void take(Json said) {
    json = said;
    count = said['count'];
  }

  void open(bool isOpen) {
    if (this.isOpen == isOpen) return;
    this.isOpen = isOpen;
    final parent = this.parent;
    if (parent != null) {
      parent._opened = [for (final one in parent._inside.values) if (one.isOpen) one]..sort((a, b) => a.number - b.number);
    }
    for (Node? up = this; up != null; up = up.parent) {
      up.rows = 1 + (up.isOpen ? up._opened.fold(up.count, (all, one) => all + one.rows - 1) : 0);
    }
  }

  /// The one in this row, where 0 is this one itself.
  Node inRow(int row) {
    if (row <= 0 || !isOpen) return this;
    var left = row - 1, next = 0;
    for (final one in _opened) {
      if (left < one.number - next) return child(next + left);
      left -= one.number - next;
      if (left < one.rows) return one.inRow(left);
      left -= one.rows;
      next = one.number + 1;
    }
    return child(min(next + left, max(0, count - 1)));
  }

  /// The row of one of those in it.
  int rowOf(int number) {
    var row = 1 + number;
    for (final one in _opened) {
      if (one.number >= number) break;
      row += one.rows - 1;
    }
    return row;
  }

  /// Its row, counted from the first one.
  int get row => parent == null ? 0 : parent!.row + parent!.rowOf(number);

  /// The numbers that lead to it.
  List<int> get way => parent == null ? const [] : [...parent!.way, number];

  /// What field it is: the names on the way to it, and `null` for what stands in a list. `isLines`
  /// says that the file has a value in each line, and those are no list for the core.
  List<String?> get field => parent == null || parent!.parent == null ? const [] : [...parent!.field, key];

  /// As somebody would write it in a program, such as `[3].items[0].drink`.
  String get path {
    if (parent == null) return '';
    if (parent!.parent == null) return isInLines ? '[$number]' : '';
    final before = parent!.path, name = key;
    return name == null ? '$before[$number]' : RegExp(r'^[A-Za-z_]\w*$').hasMatch(name) ? (before.isEmpty ? name : '$before.$name') : '$before["$name"]';
  }

  /// The file has a value in each line, and this is one of them.
  bool get isInLines => parent != null && parent!.parent == null && parent!.count > 1;
}

/// The name of a field from the core, such as `items[].drink`.
String fieldName(List<String?> way) {
  final words = StringBuffer();
  for (final name in way) {
    words.write(name == null ? '[]' : words.isEmpty ? name : '.$name');
  }
  return words.isEmpty ? 'all of it' : '$words';
}
