// JSON as branches: orders in a list, each with a guest and with items. On the left is every field
// that there is and how many have it, because in a large file nobody sees what is missing.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../../parts/button.dart';
import '../../parts/field.dart';
import '../../state.dart' show inGroups, listOf;
import '../around.dart';
import '../lens.dart';
import 'nodes.dart';
import 'tree_sides.dart';
import 'tree_view.dart';

/// One field, the same in all branches of the same kind.
extension type Field(Json json) {
  int get at => json['field'];

  /// The names on the way to it, and `null` for what stands in a list.
  List<String?> get way => (json['way'] as List).cast();

  /// How many there are of `object`, `list`, `text`, `number`, `yes_no` and `null`.
  Json get kinds => json['kinds'];
  int get times => json['times'];

  /// How many could have it.
  int get of => json['of'];
  int get bytes => json['bytes'];
  List<({String text, int count})> get values => listOf(json['values'], (one) => (text: one['text'] as String, count: one['count'] as int));
  int get different => json['different'];
  bool get hasMoreValues => json['has_more_values'];
  num? get low => json['low'];
  num? get high => json['high'];
  num? get mean => json['mean'];

  /// The kinds that it has, the most frequent one first. Nothing is no kind.
  List<String> get has => [for (final one in kinds.keys) if (one != 'null' && kinds[one] > 0) one]..sort((a, b) => (kinds[b] as int) - (kinds[a] as int));
  bool get isInList => way.isNotEmpty && way.last == null;
}

class TreeLens extends Lens {
  TreeLens(this.thing) {
    unawaited(_begin());
  }

  final OneThing thing;
  final _signal = Signal();

  /// The file itself, which has no row.
  final Node root = Node(null, 0);
  int get rows => root.rows - 1;

  List<Field> fields = const [];
  bool hasMoreFields = false;
  int brokenLines = 0;

  /// Where the file stops being JSON, and why.
  Json? broken;

  HeavyRead? asks;
  bool _knows = false;
  String? trouble, said;

  Node? node;

  /// The field that somebody clicked. It is marked in all branches.
  Field? field;

  /// All of the picked value, once it is here.
  ({int at, String text, bool isCut})? whole;

  String find = '';
  bool isLooking = false;

  /// A row that has to be seen. The view puts nothing in here once it did that.
  final bring = ValueNotifier<int?>(null);

  Future<Json> _ask(Json ask) => thing.ask(ask, knows: _knows, signal: _signal);

  Future<void> _begin() => _try(() async {
    final sum = await _ask({'is': 'sum'});
    if (sum['asks'] case final Json much) {
      asks = HeavyRead(much);
      return;
    }
    fields = listOf(sum['fields'], Field.new);
    hasMoreFields = sum['has_more_fields'];
    brokenLines = sum['broken_lines'];
    broken = sum['broken'];
    root
      ..count = sum['count']
      ..open(true);
    // So much is open that one sees how it is built.
    var first = root;
    for (var i = 0; i < 3 && first.count > 0; i++) {
      first = await _reach([...first.way, 0]);
      if (!first.isBranch || first.count == 0) break;
      first.open(true);
      if (first.kind == 'object') break;
    }
  });

  Future<void> _try(Future<void> Function() work) async {
    try {
      await work();
    } on Object catch (error) {
      if (isGone || _signal.isOver) return;
      trouble = wordsOf(error);
    }
    if (!isGone) tell();
  }

  void sayYes() {
    _knows = true;
    asks = null;
    tell();
    unawaited(_begin());
  }

  static const _page = 100;
  final _coming = <(Node, int)>{};

  /// Reads the part of a branch that has this child, if it is not here yet.
  Future<void> _load(Node branch, int number) async {
    final page = number ~/ _page;
    if (branch.known(number)?.isKnown ?? false) return;
    if (!_coming.add((branch, page))) return;
    try {
      final got = await _ask({'is': 'children', if (branch.parent != null) 'at': branch.at, 'from': page * _page, 'most': _page});
      for (final one in (got['children'] as List).cast<Json>()) {
        branch.child(one['number']).take(one);
      }
    } finally {
      _coming.remove((branch, page));
    }
  }

  /// These show. What is not known of them is read.
  void sees(Iterable<Node> seen) {
    final wanted = {for (final one in seen) if (!one.isKnown) (one.parent!, one.number ~/ _page)}..removeAll(_coming);
    if (wanted.isEmpty) return;
    unawaited(_try(() => Future.wait([for (final (branch, page) in wanted) _load(branch, page * _page)])));
  }

  /// Opens all on the way to this one.
  Future<Node> _reach(List<int> way) async {
    var now = root;
    for (final number in way) {
      now.open(true);
      await _load(now, number);
      now = now.child(number);
    }
    return now;
  }

  void open(Node one, bool isOpen) {
    if (!one.isBranch || one.count == 0) return;
    one.open(isOpen);
    tell();
  }

  void closeAll() {
    void close(Node one) {
      for (var i = 0; i < min(one.count, 100000); i++) {
        final inside = one.known(i);
        if (inside == null || !inside.isOpen) continue;
        close(inside);
        inside.open(false);
      }
    }

    // A file that is one value keeps that open.
    final top = root.count == 1 ? root.child(0) : root;
    close(top);
    bring.value = 0;
    tell();
  }

  void pick(Node? next, {bool isShown = false}) {
    node = next;
    said = whole = null;
    if (isShown && next != null) bring.value = next.row - 1;
    tell();
    if (next == null || !next.isKnown || next.kind == 'broken') return;
    unawaited(_try(() async {
      final at = next.at, got = await _ask({'is': 'value', 'at': at});
      if (node == next) whole = (at: at, text: got['text'], isCut: got['is_cut']);
    }));
  }

  void pickField(Field? next) {
    field = next?.at == field?.at ? null : next;
    said = null;
    tell();
  }

  /// The field that a value belongs to.
  Field? fieldOf(Node node) {
    final way = _wordOf(node.field);
    return fields.where((one) => _wordOf(one.way) == way).firstOrNull;
  }

  static String _wordOf(List<String?> way) => way.map((one) => one ?? '\u0000').join('\u0001');
  late String? _marked;

  /// Asks for the way of the field once, and then for many rows.
  bool Function(Node node) get isMarked {
    _marked = field == null ? null : _wordOf(field!.way);
    return (node) => _marked != null && _wordOf(node.field) == _marked;
  }

  /// The next one that fits, from what is picked. Without anything, what the search and the picked
  /// field say.
  Future<void> next(int by, [Json? wanted]) async {
    final what = wanted ?? {if (find.isNotEmpty) 'words': find, if (field != null) 'field': field!.at, if (find.isEmpty && field == null && brokenLines > 0) 'kind': 'broken'};
    if (isLooking || what.isEmpty) return;
    isLooking = true;
    said = null;
    tell();
    await _try(() async {
      final got = await _ask({'is': 'find', ...what, 'back': by < 0, 'from': node?.at});
      if (got['at'] == null) {
        said = 'No more of them ${by > 0 ? 'below' : 'above'}.';
      } else {
        pick(await _reach([for (final one in got['way'] as List) one as int]), isShown: true);
      }
    });
    isLooking = false;
    if (!isGone) tell();
  }

  bool get hasNext => find.isNotEmpty || field != null || brokenLines > 0;

  @override
  String get words {
    if (said case final said?) return said;
    if (fields.isEmpty) return sizeWords(thing.about.bytes);
    final top = root.count == 1 ? root.child(0) : root, many = top.count;
    return ['${inGroups(many)} ${top.kind == 'object' ? (many == 1 ? 'field' : 'fields') : root == top ? 'lines' : 'in a list'}', sizeWords(thing.about.bytes)].join(', ');
  }

  @override
  Widget stage(BuildContext context) => TreeView(this);
  @override
  Widget groups(BuildContext context) => TreeGroups(this);
  @override
  Widget overview(BuildContext context) => TreeOverview(this);
  @override
  Widget picked(BuildContext context) => TreePicked(this);

  @override
  List<Widget> tools(BuildContext context) => [
    TextField(
      words: 'Find a name or a value', hint: 'Find', value: find, isSearch: true, isLow: true, width: 160,
      onType: (words) {
        find = words;
        tell();
      },
      onEnter: () => unawaited(next(1)),
    ),
    if (hasNext) ...[
      Button('Before', isLow: true, hint: 'Shift and N', isOff: isLooking, onPress: () => unawaited(next(-1))),
      Button('Next', isLow: true, hint: 'N', isOff: isLooking, onPress: () => unawaited(next(1))),
    ],
    Button('Close all', isLow: true, onPress: closeAll),
  ];

  @override
  bool onKey(KeyEvent event) {
    final letter = event.character;
    if (letter != 'n' && letter != 'N' || !hasNext) return false;
    unawaited(next(letter == 'n' ? 1 : -1));
    return true;
  }

  @override
  void dispose() {
    _signal.abort();
    bring.dispose();
    super.dispose();
  }
}
