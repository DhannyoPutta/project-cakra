// What the tabs of a step show besides tables. The core is made up.

import 'dart:convert';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/panel/said.dart';
import 'package:cakrawala_app/panel/setup_then.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/message.dart';
import 'package:cakrawala_app/parts/scrolled.dart';
import 'package:cakrawala_app/parts/tabs.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../see.dart';
import 'screen.dart';

const hostile = "<img src=x onerror='go()'><script>x</script>";
final png = base64Decode('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==');

/// The café, with something else in one of its steps.
Project having(String step, Json changed) {
  final state = cafeState();
  stepOf(state, step).json.addAll(changed);
  return state;
}

Json result(String shows, String type, {String name = 'output', bool isThere = true}) =>
    {'name': name, 'type': type, 'shows': shows, 'is_there': isThere, 'is_old': !isThere};
Json standing(String is_, {String word = 'x', String more = '', String? message, Json? progress}) =>
    {'is': is_, 'word': word, 'more': more, 'message': ?message, 'progress': ?progress};

void main() {
  testWidgets('a value is said in a line, and a table stands below it', (tester) async {
    await showScreen(tester, Screen(step: 'forecast',
        answer: (asked) => asked.path.contains('/text') ? {'text': hostile, 'has_more': false} : usualAnswer(asked)));
    expect(says('busiest: $hostile'), findsOne);
    expect(says('cups'), findsWidgets);
    expect(tester.takeException(), null);
  });

  testWidgets('only the lines of a long text that show are drawn', (tester) async {
    final long = [for (var i = 0; i < 50000; i++) 'line $i'].join('\n');
    await showScreen(tester, Screen(
      state: having('daily', {'results': [result('text', 'txt')]}),
      answer: (asked) => asked.path.contains('/text') ? {'text': long, 'has_more': true} : usualAnswer(asked),
    ));
    final parts = find.byWidgetPredicate((one) => one is Text && (one.data ?? '').startsWith('line '));
    expect(parts.evaluate().length, lessThan(12));
    await toKeys(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    await wait(tester);
    await wait(tester);
    expect(find.textContaining('line 49999'), findsOne);
    expect(find.text('Only the start of it.'), findsOne);
  });

  testWidgets('a picture is not higher than the area', (tester) async {
    await showScreen(tester, Screen(step: 'chart', answer: (asked) => asked.path.contains('/file') ? png : usualAnswer(asked)));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await tester.pump();
    final image = tester.widget<Image>(find.byType(Image));
    expect(image.semanticLabel, 'picture of chart');
    expect(tester.getSize(find.byType(Image)), const Size(2, 2));
    expect(tester.takeException(), null);
  });

  testWidgets('a picture that is none says so', (tester) async {
    await showScreen(tester, Screen(step: 'chart', answer: (asked) => asked.path.contains('/file') ? Uint8List.fromList([1, 2, 3]) : usualAnswer(asked)));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await wait(tester);
    expect(find.text('This picture is broken.'), findsOne);
  });

  testWidgets('a page and a drawing are shown by somebody else, and what nobody can show is named', (tester) async {
    await showScreen(tester, Screen(state: having('daily', {'results': [
      result('page', 'html', name: 'report'), result('picture', 'svg', name: 'plan'), result('file', 'bin', name: 'model'),
      result('nothing', 'folder', name: 'all'),
    ]})), size: const Size(1200, 1600));
    expect(find.text('A page: report of daily'), findsOne);
    await toKeys(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.pageDown);
    await wait(tester);
    expect(find.text('A page: plan of daily'), findsOne);
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    await wait(tester);
    await wait(tester);
    expect(find.text('A file that the board cannot show (bin).'), findsOne);
    expect(find.text('A folder. The board cannot show it yet.'), findsOne);
  });

  testWidgets('without a result it says why, and the button runs it', (tester) async {
    var runs = 0;
    final screen = Screen(
      step: 'forecast', state: having('forecast', {
        'results': [result('rows', 'parquet', isThere: false)..['is_old'] = false], 'standing': standing('would_run', word: 'would run'), 'old': null,
      }),
      runThis: (words: 'Run forecast', isOff: false, start: () => runs += 1),
    );
    await showScreen(tester, screen);
    expect(find.byType(Empty), findsOne);
    expect(find.text('No result yet. Python steps start only when you click Run.'), findsOne);
    // Each sentence keeps some room below it, as every one in a panel.
    final button = tester.getRect(find.ancestor(of: find.text('Run forecast'), matching: find.byType(Button)));
    expect(button.top - tester.getRect(find.text('No result yet. Python steps start only when you click Run.')).bottom, 16);
    await tap(tester, find.text('Run forecast'));
    expect(runs, 1);
    // The button goes away, and the keyboard is on what comes in its place.
    expect(FocusManager.instance.primaryFocus!.context!.findAncestorStateOfType<ScrolledState>(), isNotNull);
  });

  testWidgets('an old result stays below the reason, and is paler', (tester) async {
    await showScreen(tester, Screen(
      state: having('daily', {'results': [result('rows', 'table', isThere: false)],
          'standing': standing('failed', word: 'failed', message: 'No such column: cups')}),
      runThis: (words: 'Run daily', isOff: false, start: () {}),
    )..pick('Result'));
    expect(tester.widget<Message>(find.byType(Message)).kind, 'wrong');
    expect(find.text('It failed. Output says why. This is the result from before.'), findsOne);
    expect(tester.widget<SliverOpacity>(find.byType(SliverOpacity)).opacity, 0.6);
    expect(find.text('Run daily'), findsOne);
  });

  testWidgets('what a step printed is not said twice', (tester) async {
    final screen = Screen(
      state: having('daily', {'standing': standing('failed', word: 'failed', message: 'It broke.\nNo such column')}),
      answer: (asked) => asked.path.contains('/log') ? {'when': 'today 10:00, took 1 s', 'text': 'No such column\n', 'has_more': true, 'instead': null}
          : usualAnswer(asked),
    );
    await showScreen(tester, screen);
    // It is what one looks for first then.
    expect(find.byType(Output), findsOne);
    expect(find.textContaining('No such column'), findsOne);
    expect(find.text('today 10:00, took 1 s'), findsOne);
    expect(find.text('Only the end of it:'), findsOne);
  });

  testWidgets('why says what is unknown and what makes it heavy', (tester) async {
    final screen = Screen(state: having('daily', {
      'unknown': {'why': 'Its input has no size yet.', 'place': {'at': 'daily.sql:4', 'code': 'from $hostile'}}, 'trouble': 'the file is locked',
      'slow': {'why': 'It compares every row with every other one.', 'places': [{'at': 'daily.sql:2', 'code': 'cross join x'}]},
    }))..pick('Why');
    await showScreen(tester, screen);
    for (final words in [
      'So it is.', 'The file is locked.', 'Its weight is unknown. Its input has no size yet.',
      'What makes it heavy: It compares every row with every other one.',
      'daily.sql:2 cross join x', 'daily.sql:4 from $hostile',
    ]) {
      expect(find.textContaining(words.substring(1), findRichText: true), findsOne, reason: words);
    }
  });

  testWidgets('an earlier run is asked for its own parts, and nothing can be changed', (tester) async {
    final state = Project({
      ...cafeState().json, 'past': {'id': 7, 'at': 1767225600, 'took': '4 s', 'grade': 'light', 'has_star': false, 'is_kept': false},
    });
    final screen = Screen(step: 'forecast', state: state, runThis: (words: 'Run forecast', isOff: false, start: () {})),
        view = await showScreen(tester, screen);
    expect(screen.door.paths, everyElement(contains('past=7')));
    expect(find.text('Run forecast'), findsNothing);
    view.again(() => screen.pick('Setup'));
    await wait(tester);
    expect(find.byType(SetupThen), findsOne);
    expect(find.text('Saved'), findsNothing);
    view.again(() => screen.pick('Output'));
    await wait(tester);
    expect(find.text('The history keeps what a step gave, and not what it printed.'), findsOne);
  });

  testWidgets('a project without steps has only its own tabs', (tester) async {
    final screen = Screen(step: null);
    await show(tester, ScreenView(screen), size: const Size(1200, 700));
    addTearDown(screen.dispose);
    await tap(tester, tabOf('Views'));
    expect(find.text('The views.'), findsOne);
  });

  testWidgets('where the row has little room, a line below it says the rest', (tester) async {
    double below(String words) => tester.getRect(find.text(words)).top - tester.getRect(find.byType(Bar)).bottom;
    await showScreen(tester, Screen());
    expect(below('58 MB of work'), lessThan(0));
    await showScreen(tester, Screen(), size: const Size(500, 900));
    expect(below('58 MB of work'), greaterThan(0));
    expect(find.text('Saved'), findsNothing);
    await tap(tester, tabOf('Setup'));
    expect(below('58 MB of work'), greaterThan(0));
    expect(below('Saved'), greaterThan(0));
    // In very little room, the words end early.
    await showScreen(tester, Screen(), size: const Size(230, 900));
    expect(tester.takeException(), null);
    await showScreen(tester, Screen(), size: const Size(500, 900));
    // What stands at the end is at the right also below.
    final row = tester.getRect(find.byType(Bar)), last = tester.getRect(press('Fold the bottom (P)'));
    expect(row.right - last.right, 8);
    expect(tester.takeException(), null);
  });
}
