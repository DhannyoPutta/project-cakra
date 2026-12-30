import 'dart:async';

import 'package:cakrawala_app/asking.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/runs.dart';
import 'package:cakrawala_app/scratch/tries.dart';
import 'package:cakrawala_app/scratch/trying.dart' show Trying;
import 'package:cakrawala_app/state.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../made_up.dart';
import '../see.dart';
import 'said.dart';

Project given({Json? first, Json? heavy}) => cafeState({'question': first, 'asks': heavy, 'run': null, 'last_run': null, 'is_running_elsewhere': false});

/// A button that starts all, and the question in its place below, as in the app.
class _Place extends StatelessWidget {
  const _Place(this.runs, {this.size = const Size(800, 400)});
  final Runs runs;
  final Size size;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: runs, builder: (context, _) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
    Button('Run', onPress: runs.start),
    if (runs.open != null) SizedBox.fromSize(size: size, child: Asking.ofRun(runs)),
  ]));
}

Future<(Runs, MadeUp)> placed(WidgetTester tester, Project state, {FutureOr<Object?> Function(Asked asked)? answer, Size size = const Size(800, 400)}) async {
  final (server, door) = madeUp(answer ?? (_) => {'started': true});
  final runs = Runs(server, state, save: () async => []);
  addTearDown(runs.dispose);
  await show(tester, _Place(runs, size: size));
  // With the keyboard, so that it is on the button.
  await tester.sendKeyEvent(LogicalKeyboardKey.tab);
  await tester.sendKeyEvent(LogicalKeyboardKey.enter);
  await tester.pump();
  await tester.pump();
  return (runs, door);
}

bool _isOnButton(String words) => FocusManager.instance.primaryFocus!.context!.findAncestorWidgetOfExactType<Button>()?.words == words;

void main() {
  final said = allSaid(), rich = said['rich'] as Json, heavy = said['heavy'] as Json;

  testWidgets('all of a question can be read, as plain text', (tester) async {
    // Hidden signs are written out by the core, and stay as they are.
    final asked = {...rich, 'name': hostile, 'rows': [...rich['rows'] as List, {
      'step': hostile, 'is_command': true, 'words': [{'text': 'echo', 'is': 'command'}, {'text': hostile, 'is': 'plain'}], 'below': ['`$hostile`'], 'notes': [[{'text': hostile, 'is': 'notice'}]],
    }]};
    for (final wide in [900.0, 420.0]) {
      await show(tester, SizedBox(width: wide, height: 700, child: Asking(open: FirstOpen(FirstQuestion(asked), null), onAllow: (_) {}, onAnswer: (_, _) {}, onLeave: () {})));
      final words = wordsIn(tester);
      final parts = <String>[
        asked['folder']! as String, hostile, ' wants to do this on your computer:',
        for (final row in asked['rows']! as List) ...[
          row['step'], (row['words'] as List).map((word) => word['text']).join(row['is_command'] == true ? ' ' : ''), ...(row['below'] as List).cast(),
          for (final note in row['notes'] as List) (note as List).map((word) => word['text']).join(),
        ],
        for (final line in asked['rest']! as List) (line as List).map((word) => word['text']).join(),
      ];
      for (final part in parts) {
        expect(words, contains(part), reason: '$wide');
      }
      expect(words, contains(r'\u{202e}'));
      expect(tester.takeException(), null, reason: '$wide');
    }
  });

  testWidgets('what is dangerous stands out, and letters from right to left stay in their place', (tester) async {
    await show(tester, SizedBox(width: 900, height: 500, child: Asking(open: FirstOpen(FirstQuestion(rich), null), onAllow: (_) {}, onAnswer: (_, _) {}, onLeave: () {})));
    final colours = Look.of(tester.element(find.byType(WantRows))).colours;
    final pieces = <String, TextStyle?>{};
    for (final text in tester.widgetList<RichText>(find.byType(RichText))) {
      text.text.visitChildren((span) {
        if (span case TextSpan(:final text?, :final style)) pieces[text] = style;
        return true;
      });
    }
    expect(pieces['curl']!.color, colours.command);
    expect(pieces['-s']!.color, colours.option);
    expect(pieces['uses the network, also other programs here']!.color, colours.note);
    expect(pieces['sees only its own files']!.color, colours.soft);
    final hebrew = pieces.keys.singleWhere((text) => text.contains('.py') && text.contains(RegExp('[\u0590-\u05ff]')));
    expect(hebrew.startsWith('\u2066') && hebrew.endsWith('\u2069'), isTrue);
  });

  testWidgets('nothing runs before the yes, and then it runs', (tester) async {
    final (runs, door) = await placed(tester, given(first: said['question'] as Json));
    expect(wordsIn(tester), contains('slow.sh'));
    expect(tester.widgetList<Button>(find.descendant(of: find.byType(Asking), matching: find.byType(Button))).map((one) => (one.words, one.kind)), [('Allow', 'main'), ('Do not allow', 'plain')]);
    await tester.pump(pause);

    // Neither Enter nor Space by accident is a yes. Escape is a no, and one is back where one was.
    for (final key in [LogicalKeyboardKey.enter, LogicalKeyboardKey.space, LogicalKeyboardKey.numpadEnter]) {
      await tester.sendKeyEvent(key);
    }
    await tester.pump();
    expect(find.byType(Asking), findsOneWidget);
    expect(door.asked, isEmpty);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(find.byType(Asking), findsNothing);
    expect(door.asked, isEmpty);
    await tester.pump();
    expect(_isOnButton('Run'), isTrue);

    await runs.start();
    await tester.pump();
    await tester.pump(pause);
    await tester.tap(find.text('Allow'));
    await tester.pumpAndSettle();
    expect(door.paths, ['/allow', '/run']);
    expect(find.byType(Asking), findsNothing);
  });

  testWidgets('a question cannot be answered in its first moment, and another one not either', (tester) async {
    final (runs, door) = await placed(tester, given(first: {...rich, 'id': 'q1'}), answer: (_) => throw const Refusal('question_changed', 'another one'));
    expect(isOff(tester, 'Allow') && isOff(tester, 'Do not allow'), isTrue);
    await tester.pump(pause);
    // The first half of a double click, with the keyboard.
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    expect(_isOnButton('Allow'), isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(door.paths, ['/allow']);
    expect(door.asked.single.body, {'id': 'q1'});
    runs.state = given(first: {...rich, 'id': 'q2'});
    await tester.pump();
    expect(wordsIn(tester), contains('The project changed just before your yes, so nothing ran.'));
    // The second half must not say yes to what nobody has read, and the button that had the keyboard
    // is gone.
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump(pause);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(door.paths, ['/allow']);
    // And now it can be answered.
    await tester.tap(find.text('Allow'));
    await tester.pump();
    expect(door.asked.last.body, {'id': 'q2'});
    // The same with the pointer, and Escape is a no also when the button with the keyboard is gone.
    runs.state = given(first: {...rich, 'id': 'q3'});
    await tester.pump();
    await tester.tap(find.text('Allow'));
    await tester.pump(const Duration(milliseconds: 300));
    await tester.tap(find.text('Allow'));
    await tester.pump();
    expect(door.paths, ['/allow', '/allow']);
    await tester.pump(pause);
    // Those clicks did not bring the keyboard to the yes.
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(door.paths, ['/allow', '/allow']);
    await tester.tap(find.text('Allow'));
    await tester.pump();
    runs.state = given(first: {...rich, 'id': 'q4'});
    await tester.pump();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(find.byType(Asking), findsNothing);
    expect(door.paths, ['/allow', '/allow', '/allow']);
  });

  testWidgets('a click on a question that is drawn, but gone, answers nothing', (tester) async {
    final (runs, door) = await placed(tester, given(first: {...rich, 'id': 'q1'}));
    await tester.pump(pause);
    // Before the next frame, so the button is still the one of the first question.
    runs.state = given(first: {...rich, 'id': 'q2'});
    await tester.tap(find.text('Allow'));
    await tester.pumpAndSettle();
    expect(door.asked, isEmpty);
    expect(wordsIn(tester), contains('The project changed and now asks for something else.'));
    runs.state = given(heavy: heavy);
    await tester.pump();
    await tester.pump(pause);
    runs.state = given(heavy: {...heavy, 'id': 'other'});
    await tester.tap(find.text('Run pairs too'));
    await tester.pumpAndSettle();
    expect(door.asked, isEmpty);
    expect(runs.open!.key, 'other');
  });

  testWidgets('another question shows from its beginning, and says so', (tester) async {
    final (runs, _) = await placed(tester, given(first: {...rich, 'id': 'q1'}), size: const Size(420, 260));
    final scroll = tester.state<ScrollableState>(find.descendant(of: find.byType(Asking), matching: find.byType(Scrollable))).position;
    // There is more to read, and one can see that.
    expect(scroll.maxScrollExtent, greaterThan(100));
    expect(tester.widget<RawScrollbar>(find.byType(RawScrollbar)).thumbVisibility, true);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    await tester.pump();
    expect(scroll.pixels, scroll.maxScrollExtent);
    runs.state = given(first: {...rich, 'id': 'q2'});
    await tester.pump();
    expect(scroll.pixels, 0);
    expect(wordsIn(tester), contains('The project changed and now asks for something else.'));
  });

  testWidgets('the answers about heavy work, and the careful one is the main one', (tester) async {
    Iterable<(String, String)> buttons() => tester.widgetList<Button>(find.descendant(of: find.byType(Asking), matching: find.byType(Button))).map((one) => (one.words, one.kind));
    final (runs, door) = await placed(tester, given(heavy: heavy));
    expect(buttons(), [('Run only the rest', 'main'), ('Run pairs too', 'plain'), ('Run nothing', 'plain')]);
    expect(wordsIn(tester), contains(heavy['text']));
    door.asked.clear();
    await tester.pump(pause);
    await tester.tap(find.text('Run nothing'));
    await tester.pumpAndSettle();
    expect(door.paths, ['/dismiss']);
    expect(find.byType(Asking), findsNothing);
    door.asked.clear();
    runs.state = given(heavy: {...heavy, 'id': 'other', 'has_rest': false});
    await tester.pump();
    expect(buttons(), [('Run nothing', 'main'), ('Run pairs', 'plain')]);
    // What was off for the question before is off for this one too.
    expect(isOff(tester, 'Run pairs'), isTrue);
    await tester.pump(pause);
    await tester.tap(find.text('Run pairs'));
    await tester.pumpAndSettle();
    expect(door.asked.single.body, containsPair('heavy', containsPair('id', 'other')));
  });

  testWidgets('why it did not start', (tester) async {
    final (_, door) = await placed(tester, given(), answer: (_) => throw const Refusal('trouble', 'the disk is full'));
    expect(wordsIn(tester), contains('disk is full'));
    await tester.pump(pause);
    await tester.tap(find.text('Close'));
    await tester.pump();
    expect(find.byType(Asking), findsNothing);
    expect(door.paths, ['/run']);
  });

  testWidgets('a try asks in the same way', (tester) async {
    final (server, door) = madeUp((_) => <String, Object>{});
    Try trial(Json changed) => Try({'id': 7, 'language': 'python', 'text': 'print(1)', 'edit': 1, 'is_running': false, 'run': null, 'question': null, 'asks': null, ...changed});
    final trying = Trying(server, [trial({'question': {...rich, 'id': 'q1'}})], say: (_) {});
    addTearDown(trying.dispose);
    await show(tester, ListenableBuilder(listenable: trying, builder: (context, _) => trying.open == null ? const SizedBox() : Asking.ofTry(trying)));
    await trying.run(7);
    await tester.pumpAndSettle();
    door.asked.clear();
    expect(find.text('Allow'), findsOneWidget);
    await tester.tap(find.text('Allow'));
    expect(door.asked, isEmpty);
    await tester.pump(pause);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(find.byType(Asking), findsNothing);
    expect(door.asked, isEmpty);
    await trying.run(7);
    await tester.pumpAndSettle();
    door.asked.clear();
    await tester.pump(pause);
    await tester.tap(find.text('Allow'));
    await tester.pumpAndSettle();
    expect(door.paths, ['/tries/7/allow', '/tries/7/run']);
    trying.tries = [trial({'asks': {...heavy, 'has_rest': false}})];
    await tester.pump();
    expect(find.text('Run nothing'), findsOneWidget);
  });
}
