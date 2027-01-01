// The start screen and the small window for a new project: what they show, what they ask the core for, and that the
// data is in the middle at once.

import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/start/new_project.dart';
import 'package:cakrawala_app/start/start_screen.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../running.dart';
import '../see.dart';
import '../whole.dart';

const _known = [
  {'id': 'a', 'name': 'sales-2026', 'folder': '/home/you/work/sales-2026'}, {'id': 'b', 'name': 'bird-songs', 'folder': '/home/you/data/bird-songs'},
  {'id': 'c', 'name': 'genome-check', 'folder': '/home/you/work/a folder with a very long name/genome-check'}, {'id': 'd', 'name': 'cafe', 'folder': '/home/you/Cakrawala/cafe'},
  {'id': 'e', 'name': 'the fifth', 'folder': '/home/you/the fifth'},
];

final _window = find.byType(NewProject), _start = find.byType(StartScreen);
Finder _act(String about) => find.byWidgetPredicate((one) => one is Button && one.about == about || one is SignButton && one.words == about);

extension on WidgetTester {
  /// The app without a project.
  Future<Running> begin({List<Object> known = const [], String theme = 'dark', Size size = const Size(1440, 900)}) async {
    final app = Running(this);
    app.starts.add(() => app.made()..door.answer = (path, _) => path == '/api/known' ? known : path == '/api/look' ? {'theme': theme} : null);
    await app.start();
    view.physicalSize = size;
    app.core.door.say('row', rowOf([]));
    await settle(this);
    return app;
  }

  Future<void> type(String name) async {
    await enterText(find.descendant(of: find.byWidgetPredicate((one) => one is TextField && one.words == 'Name'), matching: find.byType(EditableText)), name);
    await settle(this);
  }
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('the first time there are three ways to begin and three examples, in $theme', (tester) async {
      final app = await tester.begin(theme: theme);
      final said = allWords(tester);
      for (final words in ['Begin with a file', 'New project', 'Open a project', 'Examples', 'Café', 'Restock', 'Taxi']) {
        expect(said, contains(words));
      }
      expect(said, isNot(contains('Earlier')));
      await see(tester, 'start first $theme');
      await app.close();
    });
  }

  for (final theme in ['dark', 'light']) {
    testWidgets('later the projects from before stand beside them, in $theme', (tester) async {
      final app = await tester.begin(known: _known, theme: theme);
      expect(find.text('Earlier'), findsOne);
      expect(find.text('the fifth'), findsNothing);
      await see(tester, 'start later $theme');
      await tester.hitWords('bird-songs');
      expect(app.core.door.sent.last.$1, '/api/open');
      expect(app.core.door.sent.last.$2, {'id': 'b'});
      await app.close();
    });
  }

  testWidgets('in a small window all of it is below each other', (tester) async {
    final app = await tester.begin(known: _known, size: const Size(620, 700));
    expect(tester.takeException(), null);
    await see(tester, 'start small');
    await app.close();
  });

  testWidgets('a file becomes a project, and its data fills the middle at once', (tester) async {
    final app = await tester.begin();
    await tester.hitWords('Begin with a file');
    expect(app.core.asked, isEmpty, reason: 'the dialog was cancelled');
    app.fake.choice = '/home/you/Sales 2027.csv';
    app.core
      ..gives = (at: 1, name: 'cafe', folder: '/home/you/Cakrawala/cafe', step: 'sales', leftOut: 0)
      ..slow = Completer();
    await tester.tap(find.text('Begin with a file'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(app.core.asked, ['Sales 2027 in /home/you/Cakrawala/Sales-2027 with /home/you/Sales 2027.csv']);
    expect(find.text('The file is copied into a new project…'), findsOne);
    // The others wait.
    await tester.tap(find.text('New project'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(_window, findsNothing);
    app.core.door.answer = null;
    app.core.door.say('row', rowOf([tabOf(1, 'cafe')]));
    await tester.pump(const Duration(milliseconds: 100));
    app.core.door.say('state', cafeWith());
    await tester.pump(const Duration(milliseconds: 100));
    app.core.slow!.complete();
    await settle(tester);
    expect(_start, findsNothing);
    expect(app.deskOf(1).closer.step, 'sales');
    await app.close();
  });

  testWidgets('it does not matter whether the answer or the tab comes first', (tester) async {
    final app = await tester.begin();
    app.fake.choice = '/home/you/sales.csv';
    app.core.gives = (at: 1, name: 'cafe', folder: '/home/you/Cakrawala/cafe', step: 'sales', leftOut: 0);
    await tester.hitWords('Begin with a file');
    app.core.door.answer = null;
    app.core.door.say('row', rowOf([tabOf(1, 'cafe')]));
    await settle(tester);
    app.core.door.say('state', cafeWith());
    await settle(tester);
    expect(app.deskOf(1).closer.step, 'sales');
    await app.close();
  });

  testWidgets('an example opens as a copy, and what goes wrong is said there', (tester) async {
    final app = await tester.begin();
    app.core.wrongMade = const Refusal('trouble', 'Could not make /home/you/Cakrawala: no room');
    await tester.hit(_act('Open the example Café'));
    expect(app.core.asked, ['example cafe']);
    expect(find.text('Could not make /home/you/Cakrawala: no room'), findsOne);
    await see(tester, 'start wrong');
    app.core.wrongMade = null;
    await tester.hit(_act('Open the example Taxi'));
    expect(app.core.asked.last, 'example taxi');
    expect(find.text('Could not make /home/you/Cakrawala: no room'), findsNothing);
    await app.close();
  });

  testWidgets('another folder opens as before', (tester) async {
    final app = await tester.begin();
    await tester.hitWords('Open a project');
    expect(app.fake.asked, contains('folder Open a project'));
    await app.close();
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('a new project gets a name, a place and data, in $theme', (tester) async {
      final app = await tester.begin(theme: theme);
      await tester.hitWords('New project');
      expect(_window, findsOne);
      await see(tester, 'new empty $theme');
      // Without a name there is none.
      await tester.hitWords('Create');
      expect(find.text('The project needs a name'), findsOne);
      expect(app.core.asked, isEmpty);

      // It is called as its data, until somebody types a name.
      app.fake.choice = '/home/you/Bird songs.zip';
      await tester.hit(_act('Choose a file with data'));
      expect(find.text('/home/you/Cakrawala/Bird-songs'), findsOne);
      expect(find.text('Bird songs.zip'), findsOne);
      await tester.type('Songs 2027');
      expect(find.text('/home/you/Cakrawala/Songs-2027'), findsOne);
      app.fake.choice = '/mnt/large';
      await tester.hit(_act('Change where it goes'));
      expect(find.text('/mnt/large/Songs-2027'), findsOne);
      app.fake.choice = '/home/you/songs';
      await tester.hit(_act('Choose a folder with data'));
      expect(find.text('songs'), findsOne);
      await see(tester, 'new filled $theme');

      app.core.wrongMade = const Refusal('trouble', '/mnt/large/Songs-2027 has something in it already. Choose another folder');
      await tester.hitWords('Create');
      expect(_window, findsOne);
      await see(tester, 'new wrong $theme');
      app.core
        ..wrongMade = null
        ..gives = (at: 1, name: 'Songs 2027', folder: '/mnt/large/Songs-2027', step: 'songs', leftOut: 3);
      await tester.hitWords('Create');
      expect(_window, findsNothing);
      expect(app.core.asked.last, 'Songs 2027 in /mnt/large/Songs-2027 with /home/you/songs');
      expect(allWords(tester), contains('3 files were not copied'));
      await app.close();
    });
  }

  testWidgets('the + of the tabs makes one too, Enter creates it, and Escape closes the window', (tester) async {
    final app = Running(tester);
    await app.open();
    await tester.hit(_act('Open another project'));
    await tester.hitWords('New project…');
    expect(_window, findsOne);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(_window, findsNothing);
    await tester.hit(_act('Open another project'));
    await tester.hitWords('New project…');
    await tester.type('tries');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(app.core.asked, ['tries in /home/you/Cakrawala/tries with null']);
    expect(_window, findsNothing);
    await app.close();
  });

  testWidgets('copying a file can be cancelled', (tester) async {
    final app = await tester.begin();
    app.fake.choice = '/home/you/Sales 2027.csv';
    app.core.slow = Completer();
    await tester.tap(find.text('Begin with a file'));
    await tester.pump(const Duration(milliseconds: 100));
    await see(tester, 'start copying');
    await tester.tap(find.text('Cancel'));
    await settle(tester);
    expect(app.core.asked.last, 'cancel');
    expect(allWords(tester), isNot(contains('cancelled')));
    expect(find.text('Cancel'), findsNothing);
    await app.close();
  });

  testWidgets('Enter waits until it is known where the project goes', (tester) async {
    final app = await tester.begin();
    await tester.hitWords('New project');
    await tester.type('Sales 202');
    app.core.slowPlace = Completer();
    await tester.type('Sales 2027');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(app.core.asked, isEmpty);
    app.core.slowPlace!.complete();
    await settle(tester);
    expect(app.core.asked, ['Sales 2027 in /home/you/Cakrawala/Sales-2027 with null']);
    await app.close();
  });

  testWidgets('data can be taken away again, and who cancels hears no more of it', (tester) async {
    final app = Running(tester);
    await app.open();
    await tester.hit(_act('Open another project'));
    await tester.hitWords('New project…');
    app.fake.choice = '/home/you/a.csv';
    await tester.hit(_act('Choose a file with data'));
    await tester.hit(_act('Without data'));
    expect(find.text('None'), findsOne);
    await tester.type('b');
    app.core.slow = Completer();
    await tester.tap(find.text('Create'));
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(find.text('Cancel'));
    await settle(tester);
    expect(_window, findsNothing);
    expect(app.core.asked, ['b in /home/you/Cakrawala/b with null', 'cancel']);
    expect(allWords(tester), isNot(contains('cancelled')));
    await app.close();
  });
}
