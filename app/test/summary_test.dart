import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/mistakes.dart';
import 'package:cakrawala_app/run_button.dart';
import 'package:cakrawala_app/runs.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/summary.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'made_up.dart';
import 'see.dart';

void main() {
  final cafe = cafeState();
  for (final theme in ['dark', 'light']) {
    testWidgets('the top of a project says how heavy it is and why, $theme', (tester) async {
      final (server, _) = madeUp((_) => const <String, Object>{});
      final runs = Runs(server, cafe, save: () async => const []);
      addTearDown(runs.dispose);
      await show(tester, Column(children: [Summary(state: cafe, side: RunButton(state: cafe, runs: runs))]), size: const Size(1200, 260), theme: theme);
      expect(find.textContaining('Heaviest: ', findRichText: true), findsOneWidget);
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
      await show(tester, Summary(state: state, side: const SizedBox()), size: const Size(1200, 260));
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
}
