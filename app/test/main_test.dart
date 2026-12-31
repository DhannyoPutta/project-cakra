// The app from its start to its end, with a core that is made up, and two projects in it.

import 'dart:async';
import 'dart:ui';

import 'package:cakrawala_app/canvas/canvas.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/launch.dart';
import 'package:cakrawala_app/history/history_tab.dart' show HistoryTab;
import 'package:cakrawala_app/history/top.dart' show PastLine;
import 'package:cakrawala_app/look/wear.dart' show readLooks;
import 'package:cakrawala_app/main.dart' show Broken;
import 'package:cakrawala_app/parts/tabs.dart' show Tab;
import 'package:cakrawala_app/projects.dart' show Projects;
import 'package:cakrawala_app/tabs/closing.dart';
import 'package:cakrawala_app/tabs/leaving.dart';
import 'package:cakrawala_app/summary.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;
import 'package:flutter_test/flutter_test.dart';

import 'running.dart';
import 'see.dart';
import 'whole.dart';


/// Only the first of these has a square corner, on which the tab stands.
Future<void> cornersOf(List<Finder> all, WidgetTester tester) async {
  final boundary = tester.renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first);
  final places = [for (final one in all) tester.getTopLeft(one)];
  await tester.runAsync(() async {
    final image = await boundary.toImage(), points = (await image.toByteData())!;
    int at(Offset place) => points.getUint32((place.dy.round() * image.width + place.dx.round()) * 4);
    expect([for (final place in places) at(place) == at(place + const Offset(20, 6))], [for (final (i, _) in places.indexed) i == 0]);
    image.dispose();
  });
}

void main() {
  testWidgets('a part that breaks says that it is our bug, what is safe and what to do', (tester) async {
    for (final place in [
      const SizedBox(width: 300, child: Broken()),
      // It can be anywhere, also where nothing says how wide it may be, or where there is hardly any place.
      const Row(textDirection: TextDirection.ltr, children: [Broken()]), const SizedBox(width: 20, height: 10, child: Broken()),
    ]) {
      await tester.pumpWidget(Center(child: place));
      expect(find.text('This part cannot be shown. This is a bug on our side. Your files are as they were. Open another tab, or start the app again.'), findsOne);
      expect(tester.takeException(), null);
    }
  });

  testWidgets('it says that it starts, and then shows the project', (tester) async {
    final app = Running(tester), waiting = Completer<Core>();
    app.starts.add(() => waiting.future);
    await app.start(folder: '/home/you/cafe');
    expect(app.asked, ['/home/you/cafe']);
    expect(allWords(tester), 'Starting…');
    waiting.complete(app.made());
    await settle(tester);
    expect(allWords(tester), 'Looking at the project…');
    app.core.door.say('row', rowOf([tabOf(1, 'cafe')]));
    await settle(tester);
    expect(app.fake.title, 'cafe · Cakrawala');
    app.core.door.say('state', cafeWith());
    await settle(tester);
    expect(find.byType(Canvas), findsOneWidget);
    await see(tester, 'main');
    await app.close();
  });

  testWidgets('a core that does not start says why, and can be tried again', (tester) async {
    final app = Running(tester);
    app.starts.add(() => throw const Refusal('no_core', 'Cakrawala could not be started: no such file'));
    await app.start();
    expect(allWords(tester), contains('Cakrawala could not be started: no such file'));
    await see(tester, 'main no core');
    await tester.hitWords('Try again');
    expect(allWords(tester), 'Looking at the project…');
    expect(app.asked.length, 2);
    await app.close();
  });

  testWidgets('windows calls out why the core did not start', (tester) async {
    final hears = tester.ensureSemantics(), app = Running(tester)..starts.add(() => throw Exception('it is not here'));
    await app.start();
    await tester.pump();
    expect([for (final one in tester.takeAnnouncements()) one.message], [contains('it is not here')]);
    await app.close();
    hears.dispose();
  }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

  testWidgets('a core that does not answer at first is stopped before another one starts', (tester) async {
    final app = Running(tester);
    app.starts.add(() => app.made()..door.answer = (_, _) => throw const Refusal('trouble', 'Cakrawala does not answer'));
    await app.start();
    expect(allWords(tester), contains('Cakrawala does not answer'));
    expect(app.core.door.isClosed, isTrue);
    await tester.hitWords('Try again');
    expect(app.cores.length, 2);
    expect(app.core.door.isClosed, isFalse);
    await app.close();
  });

  testWidgets('a project that opened in the other window is no mistake', (tester) async {
    final app = Running(tester);
    app.starts.add(() => throw const Elsewhere('cafe is now a tab in the Cakrawala that you have open.'));
    await app.start();
    expect(allWords(tester), 'cafe is now a tab in the Cakrawala that you have open.');
    await app.close();
  });

  testWidgets('when the core ends, all that was typed stays', (tester) async {
    final app = Running(tester);
    await app.open();
    await app.clash(1);
    app.core.die();
    app.core.door.end();
    await settle(tester);
    expect(app.core.door.isClosed, isTrue, reason: 'another program can have its address now');
    expect(allWords(tester), contains('Cakrawala does not answer. It may have ended; then start it again.'));
    expect(find.byType(Canvas), findsOneWidget);
    expect(app.deskOf(1).edits.undecided().keys, ['daily']);
    await see(tester, 'main ended');
    await app.close();
  });

  testWidgets('the window closes only when nothing is lost with it', (tester) async {
    final app = Running(tester);
    await app.open();
    await app.clash(1);
    await app.chooseTab('taxi');
    expect(app.fake.title, 'taxi · Cakrawala');
    // It shows the project that has a question, and closes nothing until there is an answer.
    final first = tester.binding.handleRequestAppExit();
    await settle(tester);
    expect(app.fake.title, 'cafe · Cakrawala');
    expect(find.byType(Closing).hitTestable(), findsOneWidget);
    await see(tester, 'main closing');
    await cornersOf([find.byType(Closing), find.byType(Summary).hitTestable()], tester);
    expect(await app.exit(), AppExitResponse.cancel, reason: 'it asks already');
    expect(app.core.before, isNull);
    await tester.hitWords('Do not close');
    expect(await first, AppExitResponse.cancel);
    expect(app.core.before, isNull);
    // Now without a question.
    app.deskOf(1).edits.forget('daily');
    expect(await app.exit(), AppExitResponse.exit);
    expect(app.core.before, isNotNull);
    await app.close();
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('the window asks before it closes while something runs, $theme', (tester) async {
      final app = Running(tester);
      app.starts.add(() => app.made()..door.answer = (path, body) => path == '/api/look' && body == null ? {'theme': theme} : null);
      await app.open();
      final tabs = [{...tabOf(1, 'cafe'), 'is': 'running'}, tabOf(2, 'taxi')];
      Future<void> runs(List<String> names) async {
        app.core.door.say('row', {...rowOf(tabs), 'running': [for (final name in names) {'name': name, 'folder': '/home/you/$name'}]});
        await settle(tester);
      }
      app.core.door.say('state', cafeWith(changed: {'run': {'step': null, 'is_light': false, 'seconds': 700, 'is_stopping': false, 'has_started': true}}));
      await runs(['cafe']);
      AppExitResponse? said;
      unawaited(tester.binding.handleRequestAppExit().then((answer) => said = answer));
      await settle(tester);
      expect(allWords(tester), contains('cafe is still running'));
      await see(tester, 'leaving a run $theme');
      await tester.hitWords('Keep it open');
      expect(said, AppExitResponse.cancel);
      expect(find.byType(LeavingRun), findsNothing);
      await app.close();
    });
  }

  testWidgets('it also asks for a run whose tab is closed, and no longer than something runs', (tester) async {
    final app = Running(tester);
    await app.open();
    Future<void> runs(List<String> names) async {
      app.core.door.say('row', {...rowOf([tabOf(1, 'cafe')]), 'running': [for (final name in names) {'name': name, 'folder': '/home/you/$name'}]});
      await settle(tester);
    }
    AppExitResponse? said;
    Future<void> leave() async {
      said = null;
      unawaited(tester.binding.handleRequestAppExit().then((answer) => said = answer));
      await settle(tester);
    }
    await runs(['cafe', 'old']);
    await leave();
    expect(allWords(tester), contains('cafe and old are still running'));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(said, AppExitResponse.cancel);
    // While it asks, all of it is done. Then the window stays.
    await leave();
    expect(said, null);
    await runs([]);
    expect([find.byType(LeavingRun).evaluate().length, said], [0, AppExitResponse.cancel]);
    expect(app.core.before, isNull);
    await runs(['cafe']);
    await leave();
    await tester.hitWords('Stop the run and close');
    expect(said, AppExitResponse.exit);
    expect(app.core.before, isNotNull);
    await app.close();
  });

  testWidgets('it also asks for a program in a terminal of the app', (tester) async {
    final app = Running(tester);
    var busy = <String>[];
    List<Json> named(List<String> names) => [for (final name in names) {'name': name, 'folder': '/home/you/$name'}];
    app.starts.add(() => app.made()..door.answer = (path, body) => path == '/api/terminals' ? {'busy': named(busy)} : null);
    await app.open();
    Future<void> runs(List<String> names, {bool hasTerminal = true}) async {
      app.core.door.say('row', {...rowOf([tabOf(1, 'cafe'), tabOf(2, 'taxi')]), 'has_terminal': hasTerminal, 'running': named(names)});
      await settle(tester);
    }
    AppExitResponse? said;
    Future<void> leave() async {
      said = null;
      unawaited(tester.binding.handleRequestAppExit().then((answer) => said = answer));
      await settle(tester);
    }
    await runs([]);
    busy = ['cafe'];
    await leave();
    expect(allWords(tester), contains('A program still runs in the terminal of cafe'));
    expect(allWords(tester), contains('It stops if Cakrawala closes now, and what it has not saved is lost.'));
    await see(tester, 'leaving a program');
    // News about something else changes nothing.
    app.core.door.say('state', cafeWith());
    await settle(tester);
    await tester.hitWords('Keep it open');
    expect([find.byType(LeavingRun).evaluate().length, said], [0, AppExitResponse.cancel]);

    busy = ['cafe', 'taxi'];
    await leave();
    expect(allWords(tester), contains('Programs still run in the terminals of cafe and taxi'));
    await tester.hitWords('Keep it open');

    // The run is done, and the program is not.
    await runs(['cafe']);
    busy = ['cafe'];
    await leave();
    expect(allWords(tester), contains('What runs there stops if Cakrawala closes now, also in the terminal. Steps that are done stay done, but what a program has not saved is lost.'));
    await see(tester, 'leaving a run and a program');
    await runs([]);
    expect(allWords(tester), contains('A program still runs in the terminal of cafe'));
    await tester.hitWords('Stop it and close');
    expect(said, AppExitResponse.exit);
    await app.close();
  });

  testWidgets('a core that does not say what its terminals do is no reason to stay', (tester) async {
    for (final answer in [() => throw const Refusal('nothing', 'There is nothing.'), () => Completer<Object?>().future]) {
      final app = Running(tester);
      app.starts.add(() => app.made()..door.answer = (path, body) => path == '/api/terminals' ? answer() : null);
      await app.open();
      app.core.door.say('row', {...rowOf([tabOf(1, 'cafe')]), 'has_terminal': true});
      await settle(tester);
      AppExitResponse? said;
      unawaited(tester.binding.handleRequestAppExit().then((answer) => said = answer));
      await tester.pump(const Duration(seconds: 3));
      await settle(tester);
      expect(said, AppExitResponse.exit);
      await app.close();
    }
  });

  testWidgets('a core that does not answer any more is no reason to ask', (tester) async {
    final app = Running(tester);
    await app.open();
    app.core.door.say('row', {...rowOf([tabOf(1, 'cafe')]), 'running': [{'name': 'cafe', 'folder': '/home/you/cafe'}]});
    await settle(tester);
    app.core.door.end();
    await settle(tester);
    expect(await app.exit(), AppExitResponse.exit);
    await app.close();
  });

  testWidgets('where the areas are arrives before the core ends', (tester) async {
    final app = Running(tester);
    await app.open();
    final sent = Completer<void>();
    app.core.door.answer = (path, _) => path == '/api/areas' ? sent.future.then((_) => const {}) : null;
    await tester.sendKeyEvent(LogicalKeyboardKey.keyP);
    await tester.pump();
    final said = tester.binding.handleRequestAppExit();
    await tester.pump(const Duration(milliseconds: 50));
    expect([for (final (path, _) in app.core.door.sent) path], contains('/api/areas'));
    expect(app.core.before, isNull);
    sent.complete();
    await settle(tester);
    expect(await said, AppExitResponse.exit);
    await app.close();
  });

  testWidgets('a look that was just chosen arrives before the core ends, together with the areas', (tester) async {
    final app = Running(tester);
    await app.open();
    final areas = Completer<void>(), look = Completer<void>();
    app.core.door.answer = (path, _) => path == '/api/areas' ? areas.future.then((_) => const {}) : path == '/api/look' ? look.future.then((_) => const {}) : null;
    await tester.sendKeyEvent(LogicalKeyboardKey.keyP);
    tester.widget<Projects>(find.byType(Projects)).wearing.looks = readLooks({'theme': 'light'});
    await tester.pump();
    final said = tester.binding.handleRequestAppExit();
    await tester.pump(const Duration(milliseconds: 50));
    expect(app.core.door.to('/api/look'), [{'theme': 'light'}]);
    expect(app.core.door.to('/api/areas').length, 1, reason: 'not after the look');
    areas.complete();
    await tester.pump(const Duration(milliseconds: 50));
    expect(app.core.before, isNull);
    look.complete();
    await settle(tester);
    expect(await said, AppExitResponse.exit);
    await app.close();
  });

  testWidgets('what was sent just now arrives before the core ends, also what waits for it', (tester) async {
    final app = Running(tester);
    await app.open();
    final waiting = <String, List<Completer<void>>>{};
    app.core.door.answer = (path, _) => !path.endsWith('/places') && !path.endsWith('/cards') ? null
        : ((waiting[path.split('/').last] ??= [])..add(Completer())).last.future.then((_) => const {'placed': 99});
    final desk = app.deskOf(1);
    desk.placing.put('daily', const Offset(50, 60));
    desk.placing.put('daily', const Offset(80, 90));
    desk.opened
      ..turn('daily')
      ..turn('forecast');
    await tester.pump();
    final said = tester.binding.handleRequestAppExit();
    await tester.pump(const Duration(milliseconds: 20));
    for (final way in ['places', 'cards', 'places', 'cards']) {
      expect(app.core.before, isNull);
      waiting[way]!.lastWhere((one) => !one.isCompleted).complete();
      await tester.pump(const Duration(milliseconds: 20));
    }
    expect(app.core.door.to('/places').length, 2);
    expect(app.core.door.to('/cards').last, {'open': ['daily', 'forecast']});
    await settle(tester);
    expect(await said, AppExitResponse.exit);
    await app.close();
  });

  testWidgets('nobody waits longer than a second for that, whatever is on its way', (tester) async {
    final app = Running(tester);
    await app.open();
    app.core.door.answer = (path, _) => const ['look', 'areas', 'places'].contains(path.split('/').last) ? Completer<Object>().future : null;
    await tester.sendKeyEvent(LogicalKeyboardKey.keyP);
    tester.widget<Projects>(find.byType(Projects)).wearing.looks = readLooks({'theme': 'light'});
    app.deskOf(1).placing.put('daily', const Offset(50, 60));
    await tester.pump();
    final said = tester.binding.handleRequestAppExit();
    await tester.pump(const Duration(milliseconds: 900));
    expect(app.core.before, isNull);
    await tester.pump(const Duration(milliseconds: 200));
    expect(app.core.before, isNotNull);
    expect(await said, AppExitResponse.exit);
    await app.close();
  });

  testWidgets('nothing is called out any more once the window closes', (tester) async {
    final hears = tester.ensureSemantics(), app = Running(tester);
    await app.open();
    tester.takeAnnouncements();
    expect(await app.exit(), AppExitResponse.exit);
    // It ends because the app wanted that. A screen reader that asks about it holds the window for seconds.
    app.core.door.end();
    await settle(tester);
    expect(allWords(tester), contains('Cakrawala does not answer'));
    expect([for (final one in tester.takeAnnouncements()) one.message], isEmpty);
    await app.close();
    hears.dispose();
  }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

  testWidgets('trouble at the end does not hold the window open', (tester) async {
    final app = Running(tester);
    await app.open();
    app.core.wrongAtEnd = StateError('no pipe');
    app.core.door.answer = (path, _) => path == '/api/areas' ? Completer<Object>().future : null;
    await tester.sendKeyEvent(LogicalKeyboardKey.keyP);
    final said = tester.binding.handleRequestAppExit();
    await tester.pump(const Duration(seconds: 3));
    expect(await said, AppExitResponse.exit);
    await app.close();
  });

  testWidgets('a core that comes after the window was closed ends at once', (tester) async {
    final app = Running(tester), waiting = Completer<Core>();
    app.starts.add(() => waiting.future);
    await app.start();
    expect(await app.exit(), AppExitResponse.exit);
    waiting.complete(app.made());
    await settle(tester);
    expect(app.core.door.isClosed, isTrue);
    await app.close();
  });

  testWidgets('a project is as it was left when its tab shows again', (tester) async {
    final app = Running(tester);
    await app.open();
    await tester.clickCard('forecast');
    await tester.hit(tab('Setup'));
    final desk = app.deskOf(1);
    await app.chooseTab('taxi');
    expect(app.core.door.followed.last, '/api/changes?at=2');
    expect(app.deskOf(2).chosen, isNot('forecast'));
    // What is asked in the second one goes to the second one.
    app.core.door.looked.clear();
    await tester.clickCard('daily');
    expect(app.core.door.looked, isNotEmpty);
    expect(app.core.door.looked, everyElement(startsWith('/api/at/2/')));
    await app.chooseTab('cafe');
    expect(app.deskOf(1), same(desk));
    // The line of an earlier run stands under the tab too.
    await tester.hit(tab('History'));
    await tester.hit(find.descendant(of: find.byType(HistoryTab), matching: find.byKey(const ValueKey(2))).hitTestable());
    await cornersOf([find.byType(PastLine)], tester);
    await tester.hitWords('Back to now');
    await tester.hit(tab('Setup'));
    expect(desk.chosen, 'forecast');
    expect(tester.widget<Tab>(tab('Setup').hitTestable()).isOn, isTrue);
    await app.close();
  });

  testWidgets('two projects next to each other work on their own, with the same areas', (tester) async {
    final app = Running(tester);
    await app.open();
    await tester.clickCard('forecast');
    final desk = app.deskOf(1), hand = await tester.startGesture(tester.getCenter(find.text('cafe').hitTestable().first), kind: PointerDeviceKind.mouse);
    await hand.moveTo(const Offset(1100, 300));
    await tester.pump();
    await hand.up();
    await settle(tester);
    expect(app.core.door.followed.last, '/api/changes?at=2&beside=1');
    app.core.door.say('state', cafeWith(changed: {'name': 'taxi'}, without: ['shopping']));
    app.core.door.say('state beside', cafeWith());
    await settle(tester);
    expect(find.byType(Canvas).hitTestable(), findsNWidgets(2));
    expect(app.deskOf(1), same(desk), reason: 'it only moved');
    expect(desk.chosen, 'forecast');
    expect(app.deskOf(2).shown.steps!.map((step) => step.name), isNot(contains('shopping')));
    await see(tester, 'main two');
    // One key hides the panels of both.
    await tester.sendKeyEvent(LogicalKeyboardKey.keyP);
    await settle(tester);
    expect(tab('Result').hitTestable(), findsNothing);
    await see(tester, 'main two hidden');
    // The title is that of the project in use.
    expect(app.fake.title, 'cafe · Cakrawala');
    await tester.tapAt(const Offset(200, 500), kind: PointerDeviceKind.mouse);
    await settle(tester);
    expect(app.fake.title, 'taxi · Cakrawala');
    expect(desk.chosen, 'forecast');
    await app.close();
  });

  testWidgets('a tab with a question stays until there is an answer', (tester) async {
    final app = Running(tester);
    await app.open();
    await app.clash(1);
    await app.chooseTab('taxi');
    await tester.hit(find.bySemanticsLabel('Close cafe'));
    expect(app.fake.title, 'cafe · Cakrawala');
    expect(find.byType(Closing).hitTestable(), findsOneWidget);
    expect(app.core.door.to('/close'), isEmpty);
    await tester.hitWords('Keep mine and close');
    expect(app.core.door.to('/close'), [{'at': 1}]);
    await app.close();
  });
}
