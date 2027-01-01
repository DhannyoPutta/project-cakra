// JSON in the middle of the board. The core is made up, and does what the real one says it does,
// with the values in the memory: what stands for the byte of a value is its number in the file.

import 'dart:convert';

import 'package:cakrawala_app/closer/tree/nodes.dart';
import 'package:cakrawala_app/closer/tree/tree_lens.dart';
import 'package:cakrawala_app/closer/tree/tree_view.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../whole.dart';
import 'one_file.dart';

const _drinks = ['latte', 'espresso', 'cappuccino', 'tea', 'cold brew'];
final _orders = [for (var i = 0; i < 5000; i++) {
  'id': 'A-${10000 + i}', 'when': '2026-12-31 08:${(i % 60).toString().padLeft(2, '0')}',
  if (i % 5 != 0) 'guest': {'name': ['Sari', 'Budi', 'Jo'][i % 3], if (i % 3 == 0) 'email': i.isEven ? null : 'sari@example.org'},
  'items': [for (var n = 0; n <= i % 3; n++) {'drink': _drinks[(i * 7 + n) % 5], 'price': 2.5 + (i + n) % 4, if (i % 8 == 0) 'extra': 'oat milk'}],
  'paid': i % 100 == 99 ? 'yes' : true,
}];

class _One {
  _One(this.value, this.way, this.at);
  final Object? value;
  final List<int> way;
  final int at;
}

class _Core {
  _Core(this.top) {
    _walk(top, const [0]);
  }
  final Object? top;
  final all = <_One>[], asked = <Json>[];
  bool isHeavy = false;

  void _walk(Object? value, List<int> way) {
    all.add(_One(value, way, all.length));
    final inside = value is List ? value : value is Map ? value.values.toList() : const <Object?>[];
    for (final (i, one) in inside.indexed) {
      _walk(one, [...way, i]);
    }
  }

  late final _byWay = {for (final one in all) one.way.join('/'): one};

  static String kindOf(Object? value) => switch (value) { List() => 'list', Map() => 'object', String() => 'text', num() => 'number', bool() => 'yes_no', _ => 'null' };

  Json _child(int number, String? key, _One one) => {
    'number': number, 'key': key, 'at': one.at, 'end': one.at + 1, 'kind': kindOf(one.value), 'is_cut': false,
    'words': switch (one.value) { Map() || List() => '', final value => '$value' },
    'first': [
      for (final (key, value) in switch (one.value) {
        final Map<String, dynamic> map => [for (final one in map.entries) (one.key, one.value)],
        final List<Object?> list => [for (final one in list) (null, one)], _ => const <(String?, Object?)>[],
      }.take(8))
        {'key': key, 'kind': kindOf(value), 'words': value is Map || value is List ? '' : '$value', 'is_cut': false, 'count': switch (value) { Map() => value.length, List() => value.length, _ => 0 }},
    ],
    'count': switch (one.value) { final List<Object?> list => list.length, final Map<Object?, Object?> map => map.length, _ => 0 },
  };

  Json call(Json ask, bool knows) {
    asked.add(ask);
    if (isHeavy && !knows) return {'asks': {'grade': 'heavy', 'words': 'heavy', 'work': 'reads 40 GB'}};
    switch (ask['is']) {
      case 'children':
        if (ask['at'] == null) return {'children': [_child(0, null, all.first)], 'broken': null};
        final one = all[ask['at']], value = one.value, keys = value is Map<String, dynamic> ? value.keys.toList() : null, many = keys?.length ?? (value! as List).length;
        return {'children': [for (var i = ask['from'] as int; i < many && i < (ask['from'] as int) + (ask['most'] as int); i++) _child(i, keys?[i], _byWay[[...one.way, i].join('/')]!)], 'broken': null};
      case 'value': return {'text': switch (all[ask['at']].value) { final String text => text, final value => jsonEncode(value) }, 'is_cut': false};
      case 'find':
        final words = (ask['words'] ?? '') as String, from = ask['from'] as int? ?? -1;
        bool fits(_One one) => one.value is! Map && one.value is! List && '${one.value}'.toLowerCase().contains(words.toLowerCase());
        final found = ask['back'] == true ? all.where((one) => one.at < from && fits(one)).lastOrNull : all.where((one) => one.at > from && fits(one)).firstOrNull;
        return {'at': found?.at, 'way': found?.way};
    }
    return {'is_lines': false, 'count': 1, 'fields': _fields(), 'has_more_fields': false, 'broken': null, 'broken_lines': 0, 'first_broken': null};
  }

  List<Json> _fields() {
    final fields = <Json>[];
    void field(List<String?> way, List<Object?> values, int of) {
      final counts = <String, int>{}, kinds = {for (final kind in const ['object', 'list', 'text', 'number', 'yes_no', 'null']) kind: 0};
      for (final one in values) {
        kinds[kindOf(one)] = kinds[kindOf(one)]! + 1;
        if (one is! Map && one is! List && one != null) counts['$one'] = (counts['$one'] ?? 0) + 1;
      }
      final numbers = values.whereType<num>();
      final sorted = counts.entries.toList()..sort((a, b) => b.value - a.value);
      fields.add({
        'field': fields.length, 'way': way, 'kinds': kinds, 'times': values.length, 'of': of, 'bytes': utf8.encode(jsonEncode(values)).length,
        'values': [for (final one in sorted.take(12)) {'text': one.key, 'count': one.value}], 'different': counts.length, 'has_more_values': false,
        'low': numbers.isEmpty ? null : numbers.reduce((a, b) => a < b ? a : b), 'high': numbers.isEmpty ? null : numbers.reduce((a, b) => a > b ? a : b), 'mean': numbers.isEmpty ? null : 4,
      });
      final maps = values.whereType<Map<String, dynamic>>().toList(), lists = values.whereType<List<dynamic>>().toList();
      for (final key in {for (final one in maps) ...one.keys}) {
        field([...way, key], [for (final one in maps) if (one.containsKey(key)) one[key]], maps.length);
      }
      if (lists.isNotEmpty) field([...way, null], [for (final one in lists) ...one], lists.length);
    }

    field(const [], [top], 1);
    return fields;
  }
}

Future<(OneBoard, TreeLens)> _open(WidgetTester tester, _Core core, {String theme = 'dark'}) async {
  final board = await lookingAt(tester, about: {'kind': 'tree', 'words': 'JSON', 'shape': 'tree', 'bytes': 38000000}, part: core.call, theme: theme);
  return (board, lensAt<TreeLens>(tester));
}

void main() {
  test('each row of what is open has its branch, and each branch its row', () {
    final top = Node(null, 0)
      ..count = 1000000
      ..open(true);
    void give(Node node, String kind, int count) => node.take({'kind': kind, 'count': count, 'key': null, 'at': 0, 'end': 0, 'words': ''});
    final third = top.child(3), far = top.child(900000);
    give(third, 'list', 10);
    give(far, 'object', 5);
    far.open(true);
    third.open(true);
    give(third.child(2), 'list', 4);
    third.child(2).open(true);
    expect(top.rows, 1 + 1000000 + 10 + 4 + 5);
    expect((third.row, third.child(2).row, third.child(9).row, top.child(4).row), (4, 7, 18, 19));
    for (final row in [1, 4, 5, 7, 8, 11, 12, 18, 19, 900015, 900016, 900020, 900021, 1000019]) {
      expect(top.inRow(row).row, row);
    }
    expect(top.inRow(8), same(third.child(2).child(0)));
    third.open(false);
    expect((top.rows, far.row), (1 + 1000000 + 5, 900001));
    third.open(true);
    expect(third.child(2).child(1).row, 9, reason: 'what was open in it is still open');
  });

  test('a value is named as in a program', () {
    final top = Node(null, 0)..count = 1, list = top.child(0);
    Node named(Node parent, int number, String? key) => parent.child(number)..take({'key': key, 'kind': 'object', 'count': 1, 'at': 0, 'end': 0, 'words': ''});
    final one = named(list, 3, null), items = named(one, 2, 'items'), drink = named(named(items, 0, null), 1, 'drink');
    expect(drink.path, '[3].items[0].drink');
    expect(drink.field, [null, 'items', null, 'drink']);
    expect(named(one, 1, 'first name').path, '[3]["first name"]');
    expect(fieldName(drink.field), '[].items[].drink');
  });

  test('a closed branch says what is in it', () {
    final core = _Core({'id': 'A-1', 'items': [1, 2], 'guest': {'name': 'x'}, 'paid': true, 'note': null}), node = Node(null, 0);
    node.take(core._child(0, null, core.all.first));
    expect(wordsFor(node), 'id: A-1, items: [2], guest: {1}, paid: yes, note: nothing');
    node.open(true);
    expect(wordsFor(node), '5 fields');
    final list = Node(null, 0)..take(core._child(0, null, _One(List.generate(12, (i) => i * 3), const [0], 0)));
    expect(wordsFor(list), '12 in a list: 0, 3, 6, 9, 12, 15, 18, 21, …');
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('JSON shows its branches, and all fields with how many have them ($theme)', (tester) async {
      final (board, lens) = await _open(tester, _Core(_orders), theme: theme);
      await see(tester, 'tree-$theme');
      final words = allWords(tester);
      for (final said in ['5,000 in a list, 38 MB', 'guest.name', '80%', 'yes or no or text', 'Which field needs the room']) {
        expect(words, contains(said));
      }
      expect(lens.rows, 1 + 5000 + 4, reason: 'the first order is open');
      await tester.hitWords('items[].drink');
      lens.open(lens.root.child(0).child(0).child(2), true);
      await settle(tester);
      lens.open(lens.root.child(0).child(0).child(2).child(0), true);
      await settle(tester);
      lens.pick(lens.root.child(0).child(0).child(2).child(0).child(0));
      await settle(tester);
      expect(allWords(tester), contains('Most frequent'));
      await see(tester, 'tree-field-$theme');
      await board.close();
    });
  }

  testWidgets('the search opens the way to what it finds', (tester) async {
    final (board, lens) = await _open(tester, _Core(_orders));
    lens.find = 'A-14321';
    await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: 'n');
    await settle(tester);
    expect(lens.node!.path, '[4321].id');
    expect(lens.whole!.text, 'A-14321');
    expect(allWords(tester), contains('[4321].id'));
    await see(tester, 'tree-found');
    await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: 'n');
    await settle(tester);
    expect(allWords(tester), contains('No more of them below.'));
    await board.close();
  });

  testWidgets('the keyboard goes from branch to branch', (tester) async {
    final (board, lens) = await _open(tester, _Core(_orders));
    for (final (key, path) in const [
      (LogicalKeyboardKey.home, ''), (LogicalKeyboardKey.arrowDown, '[0]'), (LogicalKeyboardKey.arrowDown, '[0].id'), (LogicalKeyboardKey.arrowLeft, '[0]'),
      (LogicalKeyboardKey.arrowLeft, '[0]'), (LogicalKeyboardKey.arrowDown, '[1]'), (LogicalKeyboardKey.arrowRight, '[1]'), (LogicalKeyboardKey.arrowRight, '[1].id'),
      (LogicalKeyboardKey.end, '[4999]'),
    ]) {
      await tester.keyOf(key);
      await settle(tester);
      expect(lens.node!.path, path, reason: '$key');
    }
    await board.close();
  });

  testWidgets('a click on the arrow opens, and one on the value picks', (tester) async {
    final (board, lens) = await _open(tester, _Core(_orders));
    final at = tester.getTopLeft(find.byType(TreeView));
    // The list is row 0, the first order row 1, and its fields come below it.
    await tester.tapAt(at + const Offset(12 + 18 + 18 - 10, 22 * 1.5), kind: PointerDeviceKind.mouse);
    await settle(tester);
    expect((lens.root.child(0).child(0).isOpen, lens.node), (false, null));
    await tester.tapAt(at + const Offset(120, 22 * 2.5), kind: PointerDeviceKind.mouse);
    await settle(tester);
    expect(lens.node!.path, '[1]');
    final mouse = TestPointer(1, PointerDeviceKind.mouse)..hover(at + const Offset(100, 100));
    await tester.sendEventToBinding(mouse.scroll(const Offset(0, 22 * 3000)));
    await settle(tester);
    expect(lens.root.child(0).known(3010)?.isKnown, true, reason: 'what shows is read');
    expect(lens.root.child(0).known(1500), isNull, reason: 'and nothing on the way');
    await board.close();
  });

  testWidgets('a very large file asks before it is read', (tester) async {
    final (board, lens) = await _open(tester, _Core(_orders)..isHeavy = true);
    expect(allWords(tester), contains('That reads all of it: Heavy'));
    await tester.hitWords('Look through it');
    await settle(tester);
    expect(lens.rows, greaterThan(5000));
    await board.close();
  });
}
