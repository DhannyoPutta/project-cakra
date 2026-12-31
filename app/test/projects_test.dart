import 'dart:async';
import 'dart:convert';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/panel.dart';
import 'package:cakrawala_app/parts/press.dart' show RingPainter;
import 'package:cakrawala_app/projects.dart';
import 'package:cakrawala_app/tabs/look_menu.dart';
import 'package:cakrawala_app/tabs/row.dart';
import 'package:cakrawala_app/tabs/tab_row.dart' show TabRow;
import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'see.dart';

/// Says what the test says, also as news.
class _Core extends Door {
  _Core() : super('http://127.0.0.1:1/#key=abc');
  final asked = <(String, Object?)>[];
  final followed = <String>[];
  StreamController<({String name, String data})>? _news;
  List<Json> known = [];

  @override
  Stream<({String name, String data})> events(String path, {Signal? signal}) {
    followed.add(path);
    if (_hasEnded) return Stream.error(const Refusal('stranger', 'Cakrawala has ended. Start it again'));
    return (_news = StreamController()).stream;
  }

  /// The core ends, and whoever asks again hears that.
  Future<void> end() async {
    _hasEnded = true;
    await _news!.close();
  }

  bool _hasEnded = false;

  void say(String name, Object data) => _news!.add((name: name, data: jsonEncode(data)));

  @override
  Future<dynamic> get(String path, {Signal? signal}) async => path == '/api/known' ? known : const <String, Object>{};

  @override
  Future<dynamic> post(String path, Object body, {String? type, Signal? signal}) async {
    asked.add((path, body));
    return const <String, Object>{'at': 1};
  }
}

Json _tab(int at, String name, {String? is_, String? folder}) => {'at': at, 'name': name, 'folder': folder ?? '/home/you/$name', 'is': is_, 'mistakes': 2};
Json _row(List<Json> tabs, {int wanted = 1, int times = 1}) => {
  'tabs': tabs, 'wanted': {'at': wanted, 'times': times}, 'has_terminal': false,
  'arrangement': {'areas': {'is': 'tabs', 'tabs': <String>['cards']}, 'is_hidden': false},
};

void main() {
  late _Core core;
  late Following following;
  final kept = <String>[];

  Future<GlobalKey<ProjectsState>> begin(WidgetTester tester, List<Json> tabs, {String theme = 'dark', Map<int, Leave> leaving = const {}, Size size = const Size(1200, 400)}) async {
    core = _Core();
    kept.clear();
    following = Following(core, keep: kept.add);
    final wearing = Wearing(core, readLooks({'theme': theme}), say: (_) {}), key = GlobalKey<ProjectsState>();
    addTearDown(following.dispose);
    addTearDown(wearing.dispose);
    // The window has the button for how it looks (`App.window`).
    await show(tester, Stack(fit: StackFit.expand, children: [Projects(
      key: key, following: following, wearing: wearing, leaving: leaving,
      build: (at, state, {required isUnderTab, required isShown}) => Panel(isUnderTab: isUnderTab, child: Text('inside $at')),
    ), Align(alignment: Alignment.topRight, child: LookMenu(wearing))]), size: size, theme: theme);
    core.say('row', _row(tabs));
    await tester.pump();
    await tester.pump();
    if (tabs.isEmpty) return key;
    core.say('state', cafeState().json);
    await tester.pump();
    await tester.pump();
    return key;
  }

  Finder tab(String title) => find.descendant(of: find.byType(DefaultTextStyle), matching: find.text(title)).first;

  for (final theme in ['dark', 'light']) {
    testWidgets('a tab for each project, with what goes on in it, $theme', (tester) async {
      await begin(tester, [_tab(1, 'cafe'), _tab(2, 'taxi', is_: 'running'), _tab(3, 'taxi', is_: 'mistakes', folder: '/home/you/old/taxi')], theme: theme);
      expect(find.text('inside 1'), findsOneWidget);
      expect(find.text('running'), findsOneWidget);
      expect(find.text('2 mistakes'), findsOneWidget);
      expect(find.text('old/taxi'), findsOneWidget);
      await see(tester, 'tabs $theme');
    });
  }

  testWidgets('a click shows another project, and the app listens to that one', (tester) async {
    await begin(tester, [_tab(1, 'cafe'), _tab(2, 'taxi')]);
    expect(core.followed.last, '/api/changes?at=1');
    await tester.tap(tab('taxi'));
    await tester.pump();
    expect(core.followed.last, '/api/changes?at=2');
    expect(find.text('inside 1'), findsNothing);
    expect(kept.last, contains('"on":2'));
  });

  testWidgets('a tab that is pulled to the right shows there, and nothing in it begins anew', (tester) async {
    await begin(tester, [_tab(1, 'cafe'), _tab(2, 'taxi')]);
    final hand = await tester.startGesture(tester.getCenter(tab('cafe')), kind: PointerDeviceKind.mouse);
    await hand.moveTo(const Offset(900, 200));
    await tester.pump();
    expect(find.text('On the right'), findsOneWidget);
    await see(tester, 'tab in the hand');
    await hand.up();
    await tester.pump();
    await tester.pump();
    expect([for (final side in following.sides.all) side.on], [2, 1]);
    expect(core.followed.last, '/api/changes?at=2&beside=1');
    core.say('state', cafeState().json);
    core.say('state beside', cafeState().json);
    await tester.pump();
    await tester.pump();
    expect(find.text('inside 1'), findsOneWidget);
    expect(find.text('inside 2'), findsOneWidget);
    await see(tester, 'two projects');
  });

  testWidgets('Escape takes a pulled tab back', (tester) async {
    await begin(tester, [_tab(1, 'cafe'), _tab(2, 'taxi')]);
    final hand = await tester.startGesture(tester.getCenter(tab('cafe')), kind: PointerDeviceKind.mouse);
    await hand.moveTo(const Offset(900, 200));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await hand.up();
    await tester.pump();
    expect(following.sides.all.length, 1);
  });

  testWidgets('the right button offers the other side', (tester) async {
    await begin(tester, [_tab(1, 'cafe'), _tab(2, 'taxi')]);
    await tester.tap(tab('taxi'), buttons: kSecondaryButton, kind: PointerDeviceKind.mouse);
    await tester.pump();
    await tester.tap(find.text('Show on the left'));
    await tester.pump();
    await tester.pump();
    expect([for (final side in following.sides.all) side.on], [2, 1]);
  });

  testWidgets('a tab closes only if nothing is lost with it', (tester) async {
    var canGo = false, times = 0;
    await begin(tester, [_tab(1, 'cafe'), _tab(2, 'taxi')], leaving: {1: (_) async => (times += 1) > 0 && canGo});
    final close = find.bySemanticsLabel('Close cafe');
    await tester.tap(close);
    await tester.pump();
    expect(times, 1);
    expect(core.asked, isEmpty);
    canGo = true;
    await tester.tap(close);
    await tester.pump();
    expect(core.asked.single.$1, '/api/close');
  });

  testWidgets('the + lists what was open before', (tester) async {
    await begin(tester, [_tab(1, 'cafe')]);
    core.known = [{'id': 'x', 'name': 'taxi', 'folder': '/home/you/taxi'}];
    await tester.tap(find.bySemanticsLabel('Open another project'));
    await tester.pump();
    await tester.pump();
    expect(find.text('/home/you/taxi'), findsOneWidget);
    await see(tester, 'open another');
    await tester.tap(find.text('/home/you/taxi'));
    await tester.pump();
    expect(core.asked.single.$1, '/api/open');
  });

  testWidgets('how the app looks can be chosen', (tester) async {
    await begin(tester, [_tab(1, 'cafe')]);
    await tester.tap(find.bySemanticsLabel('How the board looks'));
    await tester.pump();
    await see(tester, 'look menu');
    await tester.tap(find.text('Light'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(core.asked.single.$1, '/api/look');
    expect(core.asked.single.$2, {'theme': 'light'});
  });

  testWidgets('without a project, the + is still there', (tester) async {
    await begin(tester, []);
    expect(find.text('No project is open. Press + to open one.'), findsOneWidget);
    expect(find.bySemanticsLabel('Open another project'), findsOneWidget);
    await see(tester, 'no project');
  });

  testWidgets('many tabs stay in one row that scrolls', (tester) async {
    await begin(tester, [for (var i = 1; i <= 20; i++) _tab(i, 'project number $i')], size: const Size(900, 300));
    expect(tester.takeException(), isNull);
    await see(tester, 'many tabs');
  });

  testWidgets('when the core has ended, nothing runs any more', (tester) async {
    await begin(tester, [_tab(1, 'cafe', is_: 'running')]);
    Json standing(String is_) => {'is': is_, 'word': is_, 'more': '', 'progress': {'part': 0.5}};
    final state = cafeState(), run = {'step': null, 'is_light': false, 'seconds': 1, 'is_stopping': false, 'has_started': true};
    core.say('state', {...state.json, 'run': run, 'steps': [
      for (final step in state.steps!) {...step.json, if (step.name == 'forecast') 'standing': standing('running'), if (step.name == 'chart') 'standing': standing('waiting')},
    ]});
    await tester.pump();
    expect(following.stateOf(1)!.run, isNotNull);
    expect(find.text('running'), findsOneWidget);
    await core.end();
    await tester.pump();
    await tester.pump();
    final now = following.stateOf(1)!;
    expect(following.lost, contains('It may have ended'));
    expect(now.run, isNull);
    expect({for (final step in now.steps!) step.name: step.standing.is_}, {'sales': 'data', 'daily': 'up_to_date', 'forecast': 'stopped', 'chart': 'stopped', 'shopping': 'up_to_date'});
    expect(find.text('running'), findsNothing);
    // It asks once more, and hears that there is nobody.
    await tester.pump(const Duration(seconds: 1));
    expect(following.lost, contains('has ended'));
  });

  testWidgets('the ring of the keyboard lies around the words of a tab, and none is cut off', (tester) async {
    await begin(tester, [_tab(1, 'cafe'), _tab(2, 'taxi')], theme: 'light', size: const Size(600, 200));
    Rect ring() {
      final all = tester.renderObjectList<RenderCustomPaint>(find.byType(CustomPaint)).where((one) => one.foregroundPainter is RingPainter);
      return (all.single.foregroundPainter! as RingPainter).around(all.single.localToGlobal(Offset.zero) & all.single.size);
    }

    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    await see(tester, 'ring tab');
    final words = tester.getRect(find.text('cafe').first), row = tester.getRect(find.byType(TabRow));
    expect(ring().bottom + 1, lessThanOrEqualTo(row.bottom));
    expect(ring().deflate(2).contains(words.topLeft) && ring().deflate(2).contains(words.bottomRight), isTrue, reason: '${ring()} around $words');
    for (final button in ['Open another project', 'How the board looks']) {
      final place = tester.getRect(find.bySemanticsLabel(button));
      for (var i = 0; i < 6 && !ring().overlaps(place); i++) {
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump();
      }
      expect(ring().overlaps(place), isTrue);
      await see(tester, 'ring $button');
      expect(ring().bottom + 1, lessThanOrEqualTo(row.bottom));
    }
  });
}
