// What a tab says about its project, and how the look of the app is kept.

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/tabs/row.dart';
import 'package:cakrawala_app/tabs/tab_row.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';
import '../see.dart';

ProjectTab tab(int at, {String? name = 'cafe', String folder = '/cafe', String? is_, int mistakes = 0}) =>
    ProjectTab({'at': at, 'name': name, 'folder': folder, 'is': is_, 'mistakes': mistakes});

void main() {
  test('a tab says in words what goes on', () {
    expect(markOf(tab(1)), null);
    final words = [for (final is_ in ['running', 'asks', 'failed', 'mistakes']) markOf(tab(1, is_: is_, mistakes: 1))!.word];
    expect(words, ['running', 'asks you', 'failed', '1 mistake']);
    expect(markOf(tab(1, is_: 'mistakes', mistakes: 3))!.word, '3 mistakes');
  });

  test('projects with the same name show the end of their folder, as much as tells them apart', () {
    List<String?> ends(List<(String?, String)> tabs) {
      final all = [for (final (at, (name, folder)) in tabs.indexed) tab(at, name: name, folder: folder)], found = endsOf(all);
      return [for (final one in all) found[one.at]];
    }

    final three = ends([('cafe', '/home/you/work/cafe'), ('cafe', '/home/you/downloads/cafe'), ('restock', '/home/you/work/restock')]);
    expect(three, ['work/cafe', 'downloads/cafe', null]);
    // The folders have other names already.
    expect(ends([('cafe', '/you/old'), ('cafe', '/you/new')]), ['old', 'new']);
    expect(ends([('cafe', '/a/x/cafe'), ('cafe', '/b/x/cafe'), ('cafe', '/b/y/cafe')]), ['a/x/cafe', 'b/x/cafe', 'y/cafe']);
    expect(ends([('cafe', '/cafe'), ('cafe', '/you/cafe')]), ['/cafe', 'you/cafe']);
    expect(ends([('cafe', r'C:\work\cafe'), ('cafe', r'D:\work\cafe')]), [r'C:\work\cafe', r'D:\work\cafe']);
    // Nobody sees how many spaces there are.
    expect(ends([('my cafe', '/a/one'), ('my  cafe ', '/a/two')]), ['one', 'two']);
    // One that cannot be read is called by its folder.
    expect(ends([(null, '/a/cafe'), ('cafe', '/b/cafe')]), ['a/cafe', 'b/cafe']);
  });

  test('the × says which project it closes', () {
    final all = [tab(1, folder: '/a/cafe'), tab(2, folder: '/b/cafe'), tab(3, name: 'other')], ends = endsOf(all);
    expect([closeWords(all[0], ends), closeWords(all[2], ends)], ['Close cafe a/cafe', 'Close other']);
  });

  test('a look shows at once and is kept once, without what stayed', () async {
    final (_, door) = madeUp((_) => null);
    final wearing = Wearing(door, readLooks(const {}), say: (_) {}), ear = Ear(wearing);
    wearing.looks = wearing.looks.copy(theme: 'light');
    for (final colour in ['#101010', '#202020', '#303030']) {
      wearing.canvas('light', colour);
    }
    expect([wearing.looks.canvas['light'], ear.times, door.asked.length], ['#303030', 4, 0]);
    await Future<void>.delayed(const Duration(milliseconds: 350));
    expect([door.paths, door.asked.single.body], [['/api/look'], {'theme': 'light', 'light': '#303030'}]);
    // Also if the app closes at once, and nothing if all is as before.
    wearing.looks = wearing.looks.copy(theme: 'dark');
    wearing.dispose();
    expect(door.asked.last.body, {'theme': 'dark'});
    Wearing(door, readLooks(const {}), say: (_) {}).dispose();
    expect(door.asked, hasLength(2));
  });

  test('it is said if a look could not be kept', () async {
    final said = <String>[];
    final (_, door) = madeUp((_) => throw const Refusal('trouble', 'No room.'));
    final wearing = Wearing(door, readLooks(const {}), say: said.add)..looks = readLooks(const {'theme': 'light'});
    addTearDown(wearing.dispose);
    await Future<void>.delayed(const Duration(milliseconds: 350));
    expect(said, ['No room.']);
  });

  testWidgets('the × of a short tab stands at its right end', (tester) async {
    final (_, door) = madeUp((_) => const <String, Object>{});
    final wearing = Wearing(door, readLooks(const {}), say: (_) {}), focus = FocusNode();
    addTearDown(focus.dispose);
    addTearDown(wearing.dispose);
    await show(tester, TabRow(
      tabs: [tab(1, name: 'a')], ends: const {}, at: 1, isFirst: true, isLast: true, opening: (door: door, say: (_) {}, wearing: wearing, chooseFolder: null, onNew: null),
      onChoose: (_) {}, onClose: (_) {}, onTake: (_, _) {}, onMenu: (_, _, _) {}, focusOf: (_) => focus,
    ), size: const Size(600, 60));
    final whole = tester.getRect(find.byKey(const ValueKey(1))), cross = tester.getRect(find.descendant(of: find.byKey(const ValueKey(1)), matching: find.byType(SignButton)));
    expect(whole.right - cross.right, Gaps.xs);
  });

  testWidgets('all words of a tab stand on the same line', (tester) async {
    final (_, door) = madeUp((_) => const <String, Object>{});
    final wearing = Wearing(door, readLooks(const {}), say: (_) {}), focus = FocusNode();
    addTearDown(focus.dispose);
    addTearDown(wearing.dispose);
    await show(tester, TabRow(
      tabs: [tab(1, is_: 'running')], ends: const {1: 'work'}, at: 1, isFirst: true, isLast: true, opening: (door: door, say: (_) {}, wearing: wearing, chooseFolder: null, onNew: null),
      onChoose: (_) {}, onClose: (_) {}, onTake: (_, _) {}, onMenu: (_, _, _) {}, focusOf: (_) => focus,
    ), size: const Size(600, 60));
    final boxes = [for (final words in ['cafe', 'work', 'running']) tester.getRect(find.text(words))];
    expect({for (final box in boxes) (box.top, box.height)}, hasLength(1));
  });
}
