import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/mistakes.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/run_button.dart';
import 'package:cakrawala_app/runs.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/summary.dart';
import 'package:cakrawala_app/weights.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'made_up.dart';
import 'see.dart';
import 'whole.dart' show cafeWith;

/// The café with a very heavy step, and what else is changed.
Project heavy([Json changed = const {}, Map<String, Json> steps = const {}]) {
  Json weight(String grade, num bytes, String work, {String? mostly}) => {'words': grade, 'grade': grade, 'bytes': bytes, 'work': work, 'mostly': mostly, 'by': 'guess', 'part': 0.1};
  return Project(cafeWith(steps: {
    'chart': {'weight': weight('heavy', 4.8e11, '480 GB', mostly: 'joining')}, 'forecast': {'weight': weight('medium', 2.4e10, '24 GB')}, ...steps,
  }, changed: {
    'overall': {
      ...cafeState().overall!.json, 'grade': 'heavy', 'words': 'Heavy', 'growth': 'O(n²)', 'would_run': 4,
      'heaviest': {'mostly': 'joining', 'step': 'chart', 'work': '480 GB'}, 'fastest': {'growth': 'O(n²)', 'more': 'twice the rows are four times the work.', 'step': 'chart'},
    },
    ...changed,
  }));
}

Json lastRun(String words, {bool isGood = false}) => {'step': null, 'words': words, 'is_good': isGood, 'was_stopped': false, 'notice': null};

void main() {
  final cafe = cafeState();

  Runs runsOf(Project state) {
    final runs = Runs(madeUp((_) => const <String, Object>{}).$1, state, save: () async => const []);
    addTearDown(runs.dispose);
    return runs;
  }

  Future<void> top(WidgetTester tester, Project state, {double wide = 1200, double high = 420, String theme = 'dark'}) =>
      show(tester, Column(children: [Summary(state: state, runs: runsOf(state))]), size: Size(wide, high), theme: theme);
  final grade = find.byType(Meter);
  const title = 'How heavy this project is';

  for (final theme in ['dark', 'light']) {
    testWidgets('the top of a project says how heavy it is and why, $theme', (tester) async {
      await top(tester, cafe, high: 160, theme: theme);
      expect(find.textContaining('192 MB in chart. daily grows fastest, as O(n log n)', findRichText: true), findsOneWidget);
      expect(tester.getSize(find.byType(Summary)).height, 42);
      expect(find.text(runAllWords(cafe).words), findsOneWidget);
      await see(tester, 'summary $theme');
    });
  }

  testWidgets('a click runs everything that is out of date', (tester) async {
    final (server, core) = madeUp((_) => const {'started': true});
    final state = cafeState({'question': null, 'overall': {...cafe.overall!.json, 'would_run': 3}}), runs = Runs(server, state, save: () async => const []);
    addTearDown(runs.dispose);
    await show(tester, RunButton(state: state, runs: runs), size: const Size(600, 200));
    await tester.tap(find.text(runAllWords(state).words));
    await tester.pump();
    expect(core.paths, ['/run']);
  });

  testWidgets('no words about a run take no room', (tester) async {
    final (server, _) = madeUp((_) => const <String, Object>{});
    final state = cafeState({'last_run': null}), runs = Runs(server, state, save: () async => const []);
    addTearDown(runs.dispose);
    await show(tester, RunButton(state: state, runs: runs), size: const Size(600, 200));
    expect(runs.words, '');
    expect(find.text(''), findsNothing);
  });

  testWidgets('"At least" stands out only if something is not known', (tester) async {
    Future<Color?> colour(List<String> unknown) async {
      final state = cafeState({'overall': {...cafe.overall!.json, 'words': 'At least Medium', 'unknown': unknown}});
      await show(tester, Summary(state: state, runs: runsOf(state)), size: const Size(1200, 260));
      Color? found;
      for (final text in tester.widgetList<RichText>(find.byType(RichText))) {
        text.text.visitChildren((part) {
          if (part is TextSpan && (part.text ?? '').startsWith('At least')) found = part.style?.color;
          return found == null;
        });
      }
      return found;
    }

    final colours = themes['dark']!.colours;
    expect(await colour(const []), colours.soft);
    // Nothing says that a run would tell.
    expect(await colour(const ['daily']), colours.note);
  });

  testWidgets('the place of a mistake is as large as what is said about it', (tester) async {
    final wrong = Mistake(const {'file': 'cakrawala.toml', 'line': 20, 'message': 'node `forecast` needs `dayly`, but no node has that name'});
    await show(tester, Mistakes(mistakes: [wrong], hasCards: false, hasTerminal: true), size: const Size(900, 200));
    final line = tester.widget<RichText>(find.textContaining('cakrawala.toml:20 Step', findRichText: true));
    final sizes = <double?>{};
    line.text.visitChildren((part) {
      if (part is TextSpan && part.text != null) sizes.add(part.style?.fontSize ?? line.text.style?.fontSize);
      return true;
    });
    expect(sizes, {Fonts.size});
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('a click on the grade shows all steps, the heaviest first, $theme', (tester) async {
      await top(tester, heavy(), theme: theme);
      expect(find.textContaining('480 GB in chart, grows as O(n²).', findRichText: true), findsOneWidget);
      expect(find.text(title), findsNothing);
      await tester.tap(grade, warnIfMissed: false);
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.text(title), findsOneWidget);
      expect([for (final name in ['chart', 'forecast', 'daily', 'shopping']) tester.getTopLeft(find.text(name)).dy], isSorted);
      expect(find.text('heaviest, mostly joining'), findsOneWidget);
      expect(find.textContaining('Twice the rows are four times the work.', findRichText: true), findsOneWidget);
      await see(tester, 'weights $theme');
      await tester.tap(grade, warnIfMissed: false);
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.text(title), findsNothing);
    });
  }

  testWidgets('the weights open with the keyboard and go away with Escape', (tester) async {
    await top(tester, heavy());
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump(const Duration(milliseconds: 200));
    expect(find.text(title), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump(const Duration(milliseconds: 200));
    expect(find.text(title), findsNothing);
  });

  testWidgets('the keyboard stays on the run button while a run comes and goes', (tester) async {
    final still = cafeState({'question': null, 'overall': {...cafe.overall!.json, 'would_run': 3}}), runs = runsOf(still);
    final runsNow = cafeState({'question': null, 'run': {'step': null, 'seconds': 1, 'has_started': true, 'is_stopping': false, 'is_light': false}});
    Future<void> put(Project state) async {
      runs.state = state;
      await show(tester, RunButton(state: state, runs: runs), size: const Size(600, 200));
      await tester.pump();
    }
    String? here() => FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<Button>()?.words;
    await put(still);
    // Past Auto-run, which must not get the keyboard back.
    for (var i = 0; i < 2; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    }
    expect(here(), 'Run 3 steps');
    await put(runsNow);
    expect((find.text('Stop').evaluate().length, here()), (1, 'Running'));
    await put(still);
    expect((find.text('Stop').evaluate().length, here()), (0, 'Run 3 steps'));
  });

  testWidgets('a screen reader hears the whole words of what is short on the screen', (tester) async {
    await top(tester, cafe);
    expect(find.bySemanticsLabel('Light. $title'), findsOneWidget);
    expect(find.bySemanticsLabel('Auto-run: run light SQL by itself after each change'), findsOneWidget);
    expect(find.bySemanticsLabel('4 steps done in 27.3 s'), findsOneWidget);
  });

  testWidgets('mistakes and warnings have lines of their own, and are whole', (tester) async {
    const why = 'warning: this message is much too long for one line, and it has to be read to its end by whoever wants to know what is wrong with the project and how to repair it, so it may never be cut';
    final state = heavy({'warnings': [{'file': 'cakrawala.toml', 'line': 3, 'message': why}], 'last_run': lastRun('1 step failed, 2 not run, 1 done')}, {
      'shopping': {'weight': null, 'unknown': null, 'mistake': {'short': 'no table `cupz`', 'message': 'no table'}},
    });
    await top(tester, state, wide: 1100);
    expect(find.textContaining('it may never be cut', findRichText: true), findsOneWidget);
    expect(find.textContaining('Mistake in ', findRichText: true), findsOneWidget);
    expect(find.text('1 step failed, 2 not run, 1 done'), findsOneWidget);
    await see(tester, 'summary wrong');
  });

  testWidgets('what nobody knows is named, with its reason in the weights', (tester) async {
    const why = 'It is a command, and nobody knows what it reads or writes, so its weight cannot be told before it runs.';
    final state = heavy({'overall': {...heavy().overall!.json, 'words': 'At least Heavy', 'unknown': ['shopping']}}, {
      'shopping': {'weight': null, 'unknown': {'why': why, 'place': null, 'until': null}},
    });
    await top(tester, state);
    expect(find.textContaining('Unknown: shopping.', findRichText: true), findsOneWidget);
    await tester.tap(grade, warnIfMissed: false);
    await tester.pump(const Duration(milliseconds: 200));
    expect(tester.renderObject<RenderParagraph>(find.descendant(of: find.text(why), matching: find.byType(RichText))).didExceedMaxLines, isFalse);
    expect(find.text('Unknown'), findsOneWidget);
    await see(tester, 'weights unknown');
  });

  testWidgets('all that the top says is in the weights too, because a narrow window has no room for it', (tester) async {
    final state = heavy(const {}, {
      'shopping': {'weight': null, 'unknown': {'why': 'It reads a result that is not there yet.', 'place': null, 'until': 'run'}},
      'chart': {
        'weight': {...heavy().overall!.json['heaviest'] as Json, 'words': 'heavy', 'grade': 'heavy', 'bytes': 4.8e11, 'by': 'guess', 'part': 0.1},
        'unknown': {'why': 'It loops over a list that nobody knows.', 'place': null, 'until': null}, 'old': 'yes', 'standing': {'is': 'would_run'},
      },
    });
    await top(tester, state, wide: 420, high: 700);
    await tester.tap(grade, warnIfMissed: false);
    await tester.pump(const Duration(milliseconds: 200));
    final inside = find.byType(Weights);
    final notes = notesOnTop(state);
    expect(notes.map((one) => one.kind), containsAll(['open', 'aged']));
    for (final words in ['It loops over a list that nobody knows.', notes.firstWhere((one) => one.kind == 'aged').text]) {
      expect(find.descendant(of: inside, matching: find.textContaining(words, findRichText: true)), findsOneWidget, reason: words);
    }
    await see(tester, 'weights narrow');
  });

  testWidgets('in a narrow window the last run is left out, but never that it failed', (tester) async {
    const failed = '1 step failed, 2 not run, 1 done';
    await top(tester, heavy(), wide: 860, high: 160);
    expect(find.text('4 steps done in 27.3 s'), findsNothing);
    expect(tester.getSize(find.byType(Summary)).height, 42);
    await see(tester, 'summary narrow');
    await top(tester, heavy({'last_run': lastRun(failed)}), wide: 860, high: 160);
    expect(find.text(failed), findsOneWidget);
    expect(tester.getSize(find.byType(Summary)).height, greaterThan(42));
  });

  testWidgets('it fits beside a second project while it runs', (tester) async {
    final run = {'step': null, 'is_light': false, 'seconds': 1, 'is_stopping': false, 'has_started': true};
    await top(tester, heavy({'run': run}), wide: 480, high: 160);
    expect(find.text('Stop'), findsOneWidget);
    expect(tester.takeException(), null);
    // Half a number would say something else.
    expect(find.textContaining('480', findRichText: true).hitTestable(), findsNothing);
    await see(tester, 'summary slim');
  });

  testWidgets('without steps there is only what went wrong', (tester) async {
    await top(tester, Project({...cafe.json, 'steps': null, 'overall': null, 'trouble': 'The folder is gone.'}), high: 160);
    expect(find.text('The folder is gone.'), findsOneWidget);
    expect(find.text('Auto-run'), findsNothing);
    expect(tester.takeException(), null);
  });
}

final isSorted = predicate((List<double> all) => [for (var i = 1; i < all.length; i++) all[i] >= all[i - 1]].every((one) => one), 'is sorted');
