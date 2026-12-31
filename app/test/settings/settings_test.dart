// The settings: what they show, what they change, and that nothing below them hears the keys meanwhile.

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/choice.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/projects.dart';
import 'package:cakrawala_app/settings/settings.dart';
import 'package:cakrawala_app/settings/settings_window.dart';
import 'package:cakrawala_app/system/larger.dart';
import 'package:cakrawala_app/tabs/window_row.dart';
import 'package:cakrawala_app/terminal/terminal.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../running.dart';
import '../see.dart';
import '../whole.dart';

final _window = find.byType(SettingsWindow);
Finder _button(String words) => find.byWidgetPredicate((one) => one is WindowButton && one.words == words);
Finder _list(String words) => find.byWidgetPredicate((one) => one is PickList && one.words == words);
Finder _field(String words) => find.byWidgetPredicate((one) => one is TextField && one.words == words);

extension on WidgetTester {
  Future<void> withCtrl(LogicalKeyboardKey key) async {
    await sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await sendKeyEvent(key);
    await sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await settle(this);
  }

  Future<Running> settings(String page) async {
    final app = Running(this);
    await app.open();
    await hit(_button('Settings'));
    if (page != 'Look') await hitWords(page);
    return app;
  }

  Future<void> pick(String list, String line) async {
    await hit(_list(list));
    await hitWords(line);
  }
}

void main() {
  tearDown(() => larger.value = 1);

  test('an amount is read as people write it', () {
    expect(readMost('2 h'), (number: '2', unit: 'h'));
    expect(readMost('10 minutes'), (number: '10', unit: 'min'));
    expect(readMost('1 day'), (number: '1', unit: 'day'));
    expect(readMost('1.5 TB'), (number: '1.5', unit: 'TB'));
    expect(readMost('8GB'), (number: '8', unit: 'GB'));
    expect([readMost('none'), readMost(null), readMost('')], [null, null, null]);
    expect([for (final one in ['2', '0', '', '1.5', '-1', '2 h']) isAmount(one, isWhole: true)], [true, false, false, false, false, false]);
    expect([for (final one in ['1.5', '0.0', '.5', '1,5']) isAmount(one, isWhole: false)], [true, false, false, false]);
  });

  testWidgets('the gear opens the settings, and Escape, the cross, a click beside them or the gear closes them', (tester) async {
    final app = await tester.settings('Look');
    expect(_window, findsOne);
    await see(tester, 'settings look');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(_window, findsNothing);
    await tester.withCtrl(LogicalKeyboardKey.comma);
    expect(_window, findsOne);
    await tester.withCtrl(LogicalKeyboardKey.comma);
    expect(_window, findsNothing);
    await tester.hit(_button('Settings'));
    await tester.tapAt(const Offset(40, 500));
    await settle(tester);
    expect(_window, findsNothing);
    await tester.hit(_button('Settings'));
    await tester.hit(_button('Settings'));
    expect(_window, findsNothing);
    await app.close();
  });

  testWidgets('keys in the settings do nothing to the board below', (tester) async {
    final app = await tester.settings('Look'), areas = tester.widget<Projects>(find.byType(Projects)).following;
    final before = allWords(tester);
    for (final (key, letter) in [(LogicalKeyboardKey.keyP, 'p'), (LogicalKeyboardKey.bracketLeft, '['), (LogicalKeyboardKey.keyF, 'f')]) {
      await tester.sendKeyEvent(key, character: letter);
    }
    await settle(tester);
    expect(allWords(tester), before);
    expect(areas.lost, null);
    // Tab stays in it.
    for (var i = 0; i < 20; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      expect(FocusManager.instance.primaryFocus!.context!.findAncestorWidgetOfExactType<SettingsWindow>(), isNotNull);
    }
    await app.close();
  });

  testWidgets('the theme and the size count at once and are kept', (tester) async {
    final app = await tester.settings('Look');
    await tester.hitWords('Light');
    await tester.hitWords('+');
    expect(larger.percent, 110);
    expect(find.text('110%'), findsOne);
    await tester.pump(const Duration(seconds: 1));
    expect(app.core.door.sent.where((one) => one.$1 == '/api/look').map((one) => one.$2), [{'theme': 'light'}, {'size': 110}]);
    await see(tester, 'settings look light');
    // With the keys, too.
    await tester.withCtrl(LogicalKeyboardKey.digit0);
    await tester.pump(const Duration(seconds: 1));
    expect(app.core.door.sent.last.$2, {'size': 100});
    await app.close();
  });

  testWidgets('the size of the last time is there from the beginning', (tester) async {
    final app = Running(tester);
    app.starts.add(() => app.made()..door.answer = (path, body) => path == '/api/look' && body == null ? {'theme': 'dark', 'size': 125} : null);
    await app.start();
    expect(larger.value, 1.25);
    await tester.pump(const Duration(seconds: 1));
    expect(app.core.door.sent, isEmpty);
    await app.close();
  });

  testWidgets('areas that were folded come back', (tester) async {
    final app = await tester.settings('Look');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    final open = allWords(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.bracketLeft, character: '[');
    await settle(tester);
    expect(allWords(tester), isNot(open));
    await tester.hit(_button('Settings'));
    await tester.hitWords('Put back');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(allWords(tester), open);
    await app.close();
  });

  testWidgets('what a run asks about and may take goes to the core', (tester) async {
    final app = await tester.settings('Running'), core = app.core;
    await see(tester, 'settings running');
    await tester.pick('Ask before a step runs', 'Heavy and extreme');
    await tester.pick('Longest time for a step', 'Stop after');
    await tester.pick('Most memory for a program', 'No limit');
    expect(core.changes, [{'ask_from': 'heavy'}, {'time': '2 h'}, {'memory': 'none'}]);
    core.changes.clear();
    await tester.enterText(find.descendant(of: _field('Longest time for a step, how much'), matching: find.byType(EditableText)), '90');
    await tester.pump(const Duration(seconds: 1));
    await tester.pick('Longest time for a step, the unit', 'min');
    expect(core.changes, [{'time': '90 h'}, {'time': '90 min'}]);
    core.changes.clear();
    await see(tester, 'settings running changed');

    // What cannot be is not sent, and says why.
    await tester.enterText(find.descendant(of: _field('Longest time for a step, how much'), matching: find.byType(EditableText)), '0');
    await tester.pump(const Duration(seconds: 1));
    expect(core.changes, isEmpty);
    expect(allWords(tester), contains('Write a whole number above 0'));
    await tester.pick('Longest time for a step', 'No limit');
    expect(core.changes, [{'time': null}]);

    // What was typed just before it closes still counts.
    await tester.pick('Most disk for a step', 'Stop above');
    core.changes.clear();
    await tester.enterText(find.descendant(of: _field('Most disk for a step, how much'), matching: find.byType(EditableText)), '5.5');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(_window, findsNothing);
    expect(core.changes, [{'disk': '5.5 GB'}]);
    await app.close();
  });

  testWidgets('a mistake that somebody wrote into the file is told, and can be looked at again', (tester) async {
    final app = Running(tester);
    await app.open();
    app.core.wrong = const Refusal('trouble', '/home/you/settings.toml:1: there is no setting `ask`');
    await tester.hit(_button('Settings'));
    await tester.hitWords('Running');
    expect(allWords(tester), contains('settings.toml:1: there is no setting'));
    expect(_list('Ask before a step runs'), findsNothing);
    await see(tester, 'settings broken');
    app.core.wrong = null;
    await tester.hitWords('Try again');
    expect(_list('Ask before a step runs'), findsOne);
    // A change that fails leaves what was.
    app.core.wrong = const Refusal('trouble', 'could not write it');
    await tester.pick('Ask before a step runs', 'Never ask');
    expect(allWords(tester), contains('could not write it'));
    expect(tester.widget<PickList>(_list('Ask before a step runs')).value, 'extreme');
    await app.close();
  });

  testWidgets('the terminal is switched on after a yes, and off at once if nothing runs in it', (tester) async {
    final app = await tester.settings('Terminal'), core = app.core;
    Future<void> turn() => tester.hit(find.byType(Switch).hitTestable());
    void row({required bool isOn}) => core.door.say('row', {...rowOf([tabOf(1, 'cafe'), tabOf(2, 'taxi')]), 'has_terminal': isOn});
    await turn();
    expect(core.changes, isEmpty);
    expect(allWords(tester), contains('A terminal can do everything that you can do'));
    await see(tester, 'settings terminal asks');
    await tester.hitWords('Cancel');
    expect(core.changes, isEmpty);
    await turn();
    await tester.hitWords('Turn it on');
    expect(core.changes, [{'terminal': true}]);
    row(isOn: true);
    await settle(tester);
    await see(tester, 'settings terminal on');
    expect(app.deskOf(1).shell, isNotNull);
    expect(find.byType(Terminal), findsOne, reason: 'whoever wants it sees it');
    expect(FocusManager.instance.primaryFocus!.context!.findAncestorWidgetOfExactType<SettingsWindow>(), isNotNull);

    // Something runs in it.
    core.changes.clear();
    core.door.answer = (path, body) => path == '/api/terminals' ? {'busy': [{'name': 'taxi', 'folder': '/home/you/taxi'}]} : null;
    await turn();
    expect(core.changes, isEmpty);
    expect(allWords(tester), contains('It stops, and what it has not saved is lost.'));
    await see(tester, 'settings terminal busy');
    await tester.hitWords('Keep it on');
    // Nobody knows whether something does.
    core.door.answer = (path, body) => path == '/api/terminals' ? throw const Refusal('trouble', 'no') : null;
    await turn();
    expect(core.changes, isEmpty);
    expect(allWords(tester), contains('Nobody could find out whether a program still runs in the terminal.'));
    await tester.hitWords('Keep it on');
    core.door.answer = (path, body) => path == '/api/terminals' ? {'busy': <Object>[]} : null;
    await turn();
    expect(core.changes, [{'terminal': false}]);
    row(isOn: false);
    await settle(tester);
    await tester.pump(const Duration(seconds: 1));
    expect(app.deskOf(1).shell, null);
    expect(tester.takeException(), null);
    await app.close();
  });

  testWidgets('it says which version it is, and where the settings are', (tester) async {
    final app = await tester.settings('About');
    expect(allWords(tester), contains('Version 0.1.0'));
    await see(tester, 'settings about');
    await tester.hitWords('Show in its folder');
    expect(app.fake.asked, contains('show /home/you/.local/share/cakrawala'));
    app.fake.problem = const Refusal('no_program', 'Nothing here shows folders');
    await tester.hitWords('Show in its folder');
    expect(allWords(tester), contains('Nothing here shows folders'));
    await app.close();
  });

  testWidgets('in a small window everything can be reached', (tester) async {
    final app = await tester.settings('Running');
    tester.view.physicalSize = const Size(640, 420);
    await settle(tester);
    await see(tester, 'settings small');
    expect(tester.takeException(), null);
    await tester.pick('Ask before a step runs', 'Never ask');
    expect(app.core.changes, [{'ask_from': 'never'}]);
    await app.close();
  });
}
