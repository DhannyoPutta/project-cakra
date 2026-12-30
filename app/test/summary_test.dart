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
}
