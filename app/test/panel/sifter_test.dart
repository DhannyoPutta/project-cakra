// What a table asks the core for, and when. The core is made up.

import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/panel/seen.dart';
import 'package:cakrawala_app/panel/sift.dart';
import 'package:cakrawala_app/panel/sifter.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../made_up.dart';

Seen seen(String times, {Json changed = const {}}) =>
    Seen.of(Step({...stepOf(cafeState(), 'daily').json, ...changed}), times: times, timesOfCode: 1);

Json page(int many, {String has = 'x', int? all = 9}) => {
  'columns': [{'name': 'a', 'type': 'VARCHAR'}], 'more_columns': 0,
  'rows': [for (var i = 0; i < many; i++) [has]], 'has_more': true, 'all_rows': all, 'fits': all,
};

const heavy = {'asks': {'words': 'It reads 2 GB', 'grade': 'heavy', 'work': '8 GB'}};
const byName = Sift(sort: (column: 'a', isDown: false));

/// What came along with a question that is not plain.
Json bodyOf(Asked asked) => asked.body! as Json;

void main() {
  test('a table is read as it is, then as somebody wants to see it', () async {
    final (server, door) = madeUp((asked) => page(2, has: asked.body == null ? 'plain' : 'sorted'));
    final sifter = Sifter(server, seen('1'), 'output');
    addTearDown(sifter.dispose);
    expect(sifter.table, null);
    await turns();
    expect(sifter.table!.rows.first, ['plain']);
    expect(door.paths, ['/steps/daily/rows?result=output&from=0']);
    sifter.change(byName);
    // What was there stays until the next ones come.
    expect(sifter.table!.rows.first, ['plain']);
    await turns();
    expect(sifter.table!.rows.first, ['sorted']);
    expect(bodyOf(door.asked.last), {
      'result': 'output', 'from': 0, 'sift': {'sort': {'column': 'a', 'down': false}, 'search': '', 'filters': <Json>[]}, 'knows': false,
    });
    // Nothing is asked for what says nothing, such as an end that is only half typed.
    sifter.change(byName.copy(filters: const [Filter('a', 'BIGINT', from: '-')]));
    await turns();
    expect(door.asked, hasLength(2));
  });

  test('the core is asked once somebody stops typing', () async {
    final (server, door) = madeUp((asked) => page(1));
    final sifter = Sifter(server, seen('1'), 'output');
    addTearDown(sifter.dispose);
    await turns();
    for (final text in ['r', 'ra', 'rain']) {
      sifter.change(Sift(search: text), isTyped: true);
      await turns();
    }
    expect(door.asked, hasLength(1));
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect(door.asked, hasLength(2));
    expect((bodyOf(door.asked.last)['sift'] as Json)['search'], 'rain');
  });

  test('a late answer never takes the place of what was asked last', () async {
    final late = Completer<Json>();
    final (server, door) = madeUp((asked) => asked.body == null ? page(1) : (bodyOf(asked)['sift'] as Json)['search'] == 'a' ? late.future : page(1, has: 'b'));
    final sifter = Sifter(server, seen('1'), 'output');
    addTearDown(sifter.dispose);
    await turns();
    sifter.change(const Sift(search: 'a'));
    await turns();
    sifter.change(const Sift(search: 'b'));
    await turns();
    expect(door.asked[1].signal!.isOver, true);
    late.complete(page(1, has: 'a'));
    await turns();
    expect([sifter.table!.rows.single, sifter.problem], [['b'], null]);
  });

  test('the next rows go below, one page at a time', () async {
    final (server, door) = madeUp((asked) => asked.path.contains('from=0') ? page(2) : page(1, all: null));
    final sifter = Sifter(server, seen('1'), 'output');
    addTearDown(sifter.dispose);
    sifter.more();
    await turns();
    expect(door.asked, hasLength(1));
    sifter..more()..more();
    await turns();
    expect(door.paths.last, '/steps/daily/rows?result=output&from=2');
    expect([door.asked.length, sifter.table!.rows.length, sifter.table!.allRows], [2, 3, 9]);
    // After something changed, one still reads at the same place.
    sifter.step = seen('2');
    await turns();
    expect(door.paths.last, '/steps/daily/rows?result=output&from=0&most=3');
    // The same news again asks nothing.
    final ear = Ear(sifter);
    sifter.step = seen('2');
    await turns();
    expect([door.asked.length, ear.times], [3, 0]);
  });

  test('a large table says how heavy it is before all of it is read, and only once', () async {
    final (server, door) = madeUp((asked) => asked.body == null || bodyOf(asked)['knows'] == true ? page(1, has: 'read') : heavy);
    final sifter = Sifter(server, seen('1'), 'output');
    await turns();
    sifter.change(byName);
    await turns();
    final (:asks, :deed, :go) = sifter.before!;
    expect([asks.words, asks.grade, asks.work, deed.words, deed.column], ['It reads 2 GB', 'heavy', '8 GB', 'Sorting by', 'a']);
    expect(sifter.knows, false);
    // Not while it asks.
    sifter.more();
    expect(door.asked, hasLength(2));
    go();
    await turns();
    expect([sifter.before, sifter.knows, sifter.table!.rows.single[0]], [null, true, 'read']);
    sifter.change(const Sift(search: 'b'));
    await turns();
    expect([sifter.before, door.asked.length], [null, 4]);
    sifter.dispose();
    // It is seen the same way when one comes back, but another result is another table.
    final again = Sifter(server, seen('1'), 'output'), other = Sifter(server, seen('1'), 'other');
    addTearDown(again.dispose);
    addTearDown(other.dispose);
    expect([again.sift.search, again.knows, other.sift.isNothing, other.knows], ['b', true, true, false]);
    // Now it can be longer.
    again.step = seen('2', changed: {'rows': 5});
    expect(again.knows, false);
    await turns();
  });

  test('somebody who does not want to wait gets back what was there', () async {
    final (server, door) = madeUp((asked) => asked.body == null ? page(1) : heavy);
    final sifter = Sifter(server, seen('1'), 'output');
    addTearDown(sifter.dispose);
    await turns();
    sifter.change(byName);
    await turns();
    expect(sifter.before, isNotNull);
    sifter.stop();
    await turns();
    expect([sifter.before, sifter.sift.isNothing, sifter.table!.rows.length, door.asked.length], [null, true, 1, 2]);
  });

  test('what takes long can be stopped, and what goes wrong is said', () async {
    final (server, door) = madeUp((asked) => asked.body == null ? page(1) : Completer<Json>().future);
    final sifter = Sifter(server, seen('1'), 'output');
    addTearDown(sifter.dispose);
    await turns();
    sifter.change(byName);
    expect(sifter.isSlow, false);
    await Future<void>.delayed(const Duration(milliseconds: 750));
    expect(sifter.isSlow, true);
    sifter.stop();
    expect([sifter.isSlow, door.asked.last.signal!.isOver], [false, true]);
    door.answer = (_) => throw const Refusal('trouble', 'The file is gone.');
    sifter.change(byName);
    await turns();
    expect(sifter.problem, 'The file is gone.');
    sifter.stop();
    expect(sifter.problem, null);
  });

  test('something else can ask before it reads all of a table', () async {
    final (server, _) = madeUp((asked) => page(1));
    final sifter = Sifter(server, seen('1'), 'output');
    addTearDown(sifter.dispose);
    var times = 0;
    sifter.askFirst(HeavyRead(heavy['asks']!), filtering('a'), () => times += 1);
    expect([sifter.before!.deed.button, sifter.knows], ['Filter', false]);
    sifter.before!.go();
    expect([sifter.before, sifter.knows, times], [null, true, 1]);
  });

  test('nothing is on its way any more once the table is gone', () async {
    final (server, door) = madeUp((asked) => Completer<Json>().future);
    Sifter(server, seen('1'), 'output').dispose();
    await turns();
    expect(door.asked.every((one) => one.signal!.isOver), true);
  });
}
