import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/choice.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/section.dart';
import 'package:cakrawala_app/proposals/proposals.dart';
import 'package:cakrawala_app/proposals/proposals_tab.dart';
import 'package:cakrawala_app/proposals/proposing.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/views/view_panel.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';
import '../see.dart';
import 'said.dart';

void main() {
  final all = allSaid(), offers = all['offers'] as Json, louder = (offers['all'] as List).first as Json, robust = (offers['all'] as List).last as Json;
  final now = DateTime.fromMillisecondsSinceEpoch(((robust['at'] as int) + 5 * 60) * 1000);

  Future<(Proposing, Bed, FocusNode)> placed(WidgetTester tester, {
    String? pick, Json changed = const {}, FutureOr<Object?> Function(Asked asked)? answer, Object? proposals, Size size = const Size(1000, 1400), String? unsaved,
  }) async {
    final bed = bedWith({...all, ...changed}, answer: answer), proposing = proposingOf(bed, proposals ?? offers, unsaved: unsaved), body = FocusNode(skipTraversal: true);
    addTearDown(body.dispose);
    if (pick != null) proposing.pick(pick);
    await show(tester, size: Size(size.width + 40, size.height + 40), TabBody(
      server: bed.server, size: size, focus: body, child: ProposalsTab(
        proposing: proposing, state: Project(all['offerState'] as Json), cardOf: wordsOnCard, body: body, now: () => now,
      ),
    ));
    await tester.pumpAndSettle();
    await tester.pump(pause);
    return (proposing, bed, body);
  }

  Finder boxOf(String about) => find.byWidgetPredicate((one) => one is Box && one.about == about);
  Future<void> tick(WidgetTester tester, String about) async {
    final box = find.descendant(of: boxOf(about), matching: find.byType(Tick)).first;
    await tester.ensureVisible(box);
    await tester.pump();
    await tester.tap(find.descendant(of: box, matching: find.byType(Press)).first);
    await tester.pumpAndSettle();
    await tester.pump(pause);
  }

  List<Asked> posts(Bed bed) => [for (final asked in bed.door.asked) if (asked.body != null) asked];

  testWidgets('the board tells about proposals', (tester) async {
    var looked = 0;
    await show(tester, ProposalsLine(Proposals(offers).all, onLook: () => looked += 1));
    expect(wordsIn(tester), startsWith('Your agent proposes 2 changes: louder and robust.'));
    await tester.tap(find.text('Look at them'));
    expect(looked, 1);
    await show(tester, ProposalsLine(const [], onLook: () {}));
    expect(wordsIn(tester), '');
    await show(tester, ProposalsLine(Proposals({'all': [{...robust, 'name': hostile}]}).all, onLook: () {}));
    expect(wordsIn(tester), contains(hostile));
  });

  testWidgets('what did not get to its end is said', (tester) async {
    await show(tester, Halves(listOf(all['halves'], Half.new)));
    expect(wordsIn(tester), contains('Taking robust did not get to its end: a.sql and b.sql changed, but not c.sql.'));
    expect(wordsIn(tester), contains('/home/somebody/projects/demo/.cakrawala/before/robust'));
  });

  testWidgets('what it would do is shown, and all of it is plain text', (tester) async {
    await placed(tester, pick: 'robust');
    final words = wordsIn(tester);
    for (final part in [
      '“The median is calmer. $hostile”', 'Only this sentence is from the agent.', 'Light before, light after', '9 → 4', 'It starts no new program and reads no new file.',
      'SELECT avg(cups)', 'SELECT median(cups)', "min(day) AS day, '$hostile'", 'Take 2 steps', 'from your agent, 5 minutes ago',
    ]) {
      expect(words, contains(part));
    }
  });

  testWidgets('a new program is named before anybody takes it', (tester) async {
    await placed(tester, pick: 'louder');
    final words = wordsIn(tester);
    for (final part in ['1 new thing that it would do on your computer', 'What it would do newly', 'echo hello', 'a new step', '[nodes.said]']) {
      expect(words, contains(part));
    }
  });

  testWidgets('a view shows its cards before and with the proposal, and a story its lines', (tester) async {
    final (_, bed, _) = await placed(tester, pick: 'louder');
    final week = boxOf('The view week');
    expect(wordsIn(tester, week), contains('view, 2 new cards, 1 card changed'));
    final sides = [for (final side in tester.widgetList<ViewPanel>(find.descendant(of: week, matching: find.byType(ViewPanel)))) '${side.about}: ${wordsIn(tester, find.byWidget(side))}'];
    expect(sides, [
      'Before: Before\nCups: total, All cups (now)', 'With this: With this\nCups: total, Cups on average (now)', 'Before: Before\nNo such card.',
      startsWith('With this: With this\nEach day $hostile'), 'Before: Before\nNo such card.', startsWith('With this: With this\nReady-made'),
    ]);
    // Its lines show only if somebody wants to see them.
    expect(wordsIn(tester, week), isNot(contains('note = "All cups"')));
    await tester.ensureVisible(find.textContaining('Lines of views/week.toml', findRichText: true));
    await tester.tap(find.textContaining('Lines of views/week.toml', findRichText: true));
    await tester.pump();
    expect(wordsIn(tester, week), contains('note = "All cups"'));
    expect(wordsIn(tester, boxOf('The view words')), contains('a new view with 1 card'));
    expect(wordsIn(tester, boxOf('The story total')), allOf(contains('story changed'), contains('All days together.'), contains(hostile)));
    expect(wordsIn(tester), contains('A view and a story run nothing, so they add no weight and no rights. Without the tick, they stay as they are.'));

    expect(buttonOf('Take 1 step, 2 views and 1 story'), findsOneWidget);
    await tick(tester, 'said');
    expect(bed.door.paths.last, '/proposals/louder?take=stories%2Ftotal.md%2Cviews%2Fweek.toml%2Cviews%2Fwords.toml');
    await tick(tester, 'The view words');
    expect(bed.door.paths.last, '/proposals/louder?take=stories%2Ftotal.md%2Cviews%2Fweek.toml');
    expect(buttonOf('Take 1 view and 1 story'), findsOneWidget);
    expect(wordsIn(tester), contains('It starts no new program and reads no new file.'));
  });

  testWidgets('what comes along with another one says so', (tester) async {
    final whole = Json.of(all['louder'] as Json), steps = [for (final step in whole['steps'] as List) {...step as Json, if (step['name'] == 'said') 'needed_by': ['views/words.toml']}];
    await placed(tester, pick: 'louder', changed: {'louder': {...whole, 'steps': steps}});
    expect(wordsIn(tester, boxOf('said')), contains('It comes along, because the view words needs it.'));
    expect(tester.widget<Tick>(find.descendant(of: boxOf('said'), matching: find.byType(Tick))).isOff, isTrue);
  });

  testWidgets('choosing another proposal leaves the keyboard where it is', (tester) async {
    final (proposing, _, _) = await placed(tester);
    expect(proposing.shown!.name, 'louder');
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    final before = FocusManager.instance.primaryFocus!;
    expect(before.context!.findAncestorWidgetOfExactType<PickList>(), isNotNull);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.pumpAndSettle();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(proposing.shown!.name, 'robust');
    expect(wordsIn(tester), contains('The median is calmer.'));
    expect(FocusManager.instance.primaryFocus!.context!.findAncestorWidgetOfExactType<PickList>(), isNotNull);
  });

  testWidgets('it fits in little room, also with all there is to say', (tester) async {
    for (final wide in [500.0, 320.0]) {
      for (final pick in ['robust', 'louder']) {
        await placed(tester, pick: pick, changed: {'robust': all['most']}, size: Size(wide, 900));
        expect(tester.takeException(), null, reason: '$pick, $wide');
      }
    }
  });

  testWidgets('only what is ticked is taken, and the way back is shown', (tester) async {
    final (proposing, bed, body) = await placed(tester, pick: 'robust', changed: {'taken': {...all['taken'] as Json, 'earlier': all['earlier'], 'is_other': true}}, answer: (asked) {
      if (!asked.path.contains('?take=')) return null;
      final whole = all['robust'] as Json;
      return {...whole, 'steps': [for (final step in whole['steps'] as List) {...step as Json, 'is_picked': step['name'] == 'total'}]};
    });
    await tick(tester, 'best');
    expect(bed.door.paths.last, '/proposals/robust?take=total');
    await press(tester, 'Take 1 step');
    expect(body.hasPrimaryFocus, isTrue);
    await tester.pumpAndSettle();
    expect(posts(bed).single.path, '/proposals/robust/take');
    expect(posts(bed).single.body, {'steps': ['total'], 'id': (all['robust'] as Json)['id']});
    final words = wordsIn(tester);
    for (final part in [
      'Taken from robust', 'total.sql changed.', 'cp /home/somebody/projects/offer/.cakrawala/before/robust/total.sql', 'cp -r .cakrawala/before/robust/. .',
      'Your agent has proposed something else under this name in the meantime.',
    ]) {
      expect(words, contains(part));
    }
    await press(tester, 'Close');
    await tester.pumpAndSettle();
    expect(proposing.done, null);
    expect(find.textContaining('Taken from', findRichText: true), findsNothing);
  });

  testWidgets('a click on a command picks all of it', (tester) async {
    final copied = <Object?>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add((call.arguments as Map)['text']);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final (proposing, _, _) = await placed(tester, pick: 'robust');
    await proposing.take(About(all['robust'] as Json), proposing.what);
    await tester.pumpAndSettle();
    await tester.tap(find.textContaining('cp /home', findRichText: true).last);
    await tester.pumpAndSettle();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pumpAndSettle();
    expect(copied, [((all['taken'] as Json)['before'] as Json)['command']]);
  });

  testWidgets('nothing can be answered in its first moment', (tester) async {
    final (proposing, bed, _) = await placed(tester, pick: 'robust');
    proposing.pick('louder');
    await tester.pumpAndSettle(const Duration(milliseconds: 10));
    expect(isOff(tester, 'Take 1 step, 2 views and 1 story') && isOff(tester, 'Refuse…'), isTrue);
    await press(tester, 'Take 1 step, 2 views and 1 story');
    expect(posts(bed), isEmpty);
    await tester.pump(pause);
    expect(isOff(tester, 'Take 1 step, 2 views and 1 story'), isFalse);
  });

  testWidgets('what was read for other ticks cannot be taken', (tester) async {
    final slow = Completer<Object?>();
    final (_, bed, _) = await placed(tester, pick: 'robust', answer: (asked) => asked.path.contains('?take=') ? slow.future : null);
    await tick(tester, 'best');
    // The old one still shows.
    expect(isOff(tester, 'Take 2 steps'), isTrue);
    await press(tester, 'Take 2 steps');
    expect(posts(bed), isEmpty);
    slow.complete(all['robust']);
    await tester.pumpAndSettle();
  });

  testWidgets('a click on a proposal that is drawn, but changed, answers nothing', (tester) async {
    final (proposing, bed, _) = await placed(tester, pick: 'robust');
    proposing.proposals = Proposals({...offers, 'all': [louder, {...robust, 'id': 'newer'}]});
    await tester.tap(buttonOf('Take 2 steps'));
    await tester.pumpAndSettle();
    expect(posts(bed), isEmpty);
    expect(wordsIn(tester), contains('Your agent changed this proposal since you looked at it.'));
  });

  testWidgets('a reason that is typed stays when another tab shows, and Escape closes it', (tester) async {
    final (proposing, bed, body) = await placed(tester, pick: 'robust');
    await press(tester, 'Refuse…');
    await tester.pumpAndSettle();
    expect(wordsIn(tester), contains('Refuse robust for good?'));
    expect(tester.widget<EditableText>(find.byType(EditableText)).focusNode.hasFocus, isTrue);
    await tester.enterText(find.byType(EditableText), 'The last day');
    await tester.pump();
    await show(tester, const SizedBox());
    await show(tester, size: const Size(1040, 1440), TabBody(
      server: bed.server, size: const Size(1000, 1400), focus: body, child: ProposalsTab(proposing: proposing, state: Project(all['offerState'] as Json), cardOf: wordsOnCard, body: body),
    ));
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(find.byType(TextField)).value, 'The last day');
    await tester.pump(pause);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byType(TextField), findsNothing);
    expect(body.hasPrimaryFocus, isTrue);
    expect(posts(bed), isEmpty);
  });

  testWidgets('a refused one is gone, and the agent reads why', (tester) async {
    final (proposing, bed, _) = await placed(tester, pick: 'robust');
    await press(tester, 'Refuse…');
    await tester.enterText(find.byType(EditableText), 'The last day is right.');
    // Enter by accident, before anybody could read what it does.
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(posts(bed), isEmpty);
    await tester.pump(pause);
    await press(tester, 'Refuse it');
    await tester.pumpAndSettle();
    expect(posts(bed).single.path, '/proposals/robust/refuse');
    expect(posts(bed).single.body, {'id': (all['robust'] as Json)['proposal'], 'why': 'The last day is right.'});
    expect(bed.said.single, contains('is refused. Your agent reads your reason when it looks again.'));
    proposing.proposals = Proposals({...offers, 'all': [louder]});
    await tester.pumpAndSettle();
    expect(wordsIn(tester), contains('It says more.'));
    // There is nothing to choose if only one is left.
    expect(find.byType(PickList), findsNothing);
  });

  testWidgets('what the agent changes is read again before anybody answers it', (tester) async {
    final (proposing, bed, body) = await placed(tester, pick: 'robust', size: const Size(700, 500));
    proposing.proposals = Proposals({...offers, 'all': [louder, {...robust, 'id': 'newer'}]});
    await tester.pumpAndSettle();
    await tester.pump(pause);
    expect(wordsIn(tester), contains('Your agent changed this proposal since you looked at it.'));
    expect(find.textContaining('Take '), findsNothing);
    expect(find.text('Refuse…'), findsNothing);
    await press(tester, 'Look at it again');
    await tester.pumpAndSettle();
    expect(isOff(tester, 'Take 2 steps'), isTrue);
    expect(tester.state<ScrollableState>(find.byType(Scrollable).first).position.pixels, 0);
    expect(body.hasPrimaryFocus, isTrue);
    await tester.pump(pause);
    expect(isOff(tester, 'Take 2 steps'), isFalse);
    expect(posts(bed), isEmpty);
  });

  testWidgets('one that is damaged, that does not come, and none', (tester) async {
    await placed(tester, proposals: {...offers, 'all': [{...robust, 'is_damaged': true}]});
    expect(wordsIn(tester), contains('This proposal is damaged, so nobody can see what it would change.'));
    expect(find.byType(Button), findsNothing);
    await placed(tester, pick: 'robust', answer: (_) => throw const Refusal('trouble', 'It is gone'));
    expect(wordsIn(tester), contains('It is gone.'));
    expect(find.text('Refuse…'), findsNothing);
    await placed(tester, proposals: {'all': <Json>[], 'halves': <Json>[], 'trouble': null});
    expect(wordsIn(tester), startsWith('No proposal is waiting.'));
    await placed(tester, proposals: {'all': <Json>[], 'halves': <Json>[], 'trouble': 'the folder cannot be read'});
    expect(wordsIn(tester), 'the folder cannot be read.');
  });
}
