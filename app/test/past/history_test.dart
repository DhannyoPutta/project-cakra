import 'dart:async';
import 'dart:ui' show Tristate;

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/history/history_tab.dart';
import 'package:cakrawala_app/history/looking.dart';
import 'package:cakrawala_app/history/top.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';
import '../see.dart';
import 'said.dart';

/// The line at the top, the canvas or the question in its place, and the tab. As in the app.
class _Board extends StatelessWidget {
  const _Board(this.bed, this.history, this.state, this.canvas);
  final Bed bed;
  final History history;
  final Project state;
  final FocusNode canvas;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: history, builder: (context, _) => Column(children: [
    PastLine(history: history, onCompare: () {}, onLeave: canvas.requestFocus),
    Focus(focusNode: canvas, child: SizedBox(height: 200, child: history.asked == null ? null : AskBack(history: history, onNowhere: canvas.requestFocus))),
    Expanded(child: TabBody(server: bed.server, size: const Size(900, 560), child: HistoryTab(
      history: history, state: state, pictureOf: (context, picture) => Text('picture of ${picture.about} from ${Here.of(context).past ?? 'now'}'),
    ))),
  ]));
}

void main() {
  Future<(History, Bed, FocusNode)> placed(WidgetTester tester, {Json changed = const {}, FutureOr<Object?> Function(Asked asked)? answer, String? unsaved}) async {
    final all = allSaid(), bed = bedWith({...all, ...changed}, answer: answer), history = historyOf(bed, unsaved: unsaved), canvas = FocusNode();
    addTearDown(canvas.dispose);
    await show(tester, _Board(bed, history, Project(all['offerState'] as Json), canvas), size: const Size(1000, 900));
    await tester.pumpAndSettle();
    return (history, bed, canvas);
  }

  /// What a click on it hears: the whole line of a run.
  Finder lineOf(String words) => find.ancestor(of: find.textContaining(words, findRichText: true).first, matching: find.byType(Press)).first;
  List<Asked> posts(Bed bed) => [for (final asked in bed.door.asked) if (asked.body != null) asked];

  testWidgets('every run says what changed and how its values moved', (tester) async {
    final all = allSaid();
    await placed(tester, changed: {'runs': all['list']});
    final words = wordsIn(tester, find.byType(HistoryTab));
    for (final part in ['daily.sql changed', 'total 12 → 120', '2.0 s, light', 'First run', '2 runs, 74 kB of 5 GB']) {
      expect(words, contains(part));
    }
    expect(find.text('Show older runs'), findsNothing);
  });

  testWidgets('names of a project are plain text', (tester) async {
    await placed(tester, changed: {'runs': {...allSaid()['list'] as Json, 'runs': [{
      'id': 1, 'at': 1000, 'took': null, 'grade': null, 'has_star': false, 'is_kept': false, 'is_now': false, 'changes': [[{'text': hostile, 'is': 'name'}]], 'bad': ['$hostile failed'],
      'values': [{'name': hostile, 'before': hostile, 'now': hostile}],
    }]}});
    final words = wordsIn(tester, find.byType(HistoryTab));
    expect(words, contains('$hostile failed'));
    expect(words, contains('$hostile $hostile → $hostile'));
    expect(tester.takeException(), null);
  });

  testWidgets('a click shows the project as it was, and Back to now leaves it', (tester) async {
    final semantics = tester.ensureSemantics();
    final (history, _, canvas) = await placed(tester, changed: {'runs': allSaid()['list']});
    expect(find.text('Back to now'), findsNothing);
    await tester.tap(lineOf('First run'));
    await tester.pump();
    expect(history.then!.past.id, 1);
    expect(wordsIn(tester, find.byType(PastLine)), contains('You are looking at 20:00 yesterday. Nothing here can change.'));
    expect(tester.getSemantics(lineOf('First run')).flagsCollection.isSelected, Tristate.isTrue);
    expect(tester.getSemantics(lineOf('daily.sql')).flagsCollection.isSelected, isNot(Tristate.isTrue));
    await tester.tap(find.text('Back to now'));
    await tester.pumpAndSettle();
    expect(history.then, null);
    expect(find.text('Back to now'), findsNothing);
    // The button is gone, and the keyboard is on the canvas.
    expect(canvas.hasPrimaryFocus, isTrue);
    semantics.dispose();
  });

  testWidgets('two runs are compared, and others can be picked', (tester) async {
    var isSame = false;
    final all = allSaid();
    final (history, bed, _) = await placed(tester, changed: {'runs': all['list']}, answer: (asked) => isSame && asked.path.startsWith('/history/compare') ? all['same'] : null);
    await tester.tap(lineOf('First run'));
    await tester.pump();
    await tester.tap(find.text('Compare with now'));
    await tester.pumpAndSettle();
    expect(history.pair, (one: 1, other: null));
    var words = wordsIn(tester, find.byType(HistoryTab));
    for (final part in ['daily.sql', 'SELECT day, cups, \'$hostile', 'SELECT day, cups * 10 AS cups', '3 of 3 rows are different.', 'total\n12\n120']) {
      expect(words, contains(part));
    }
    // Each picture from its own time.
    expect(words, contains(RegExp(r'picture of drawn, .* from 1')));
    expect(words, contains('picture of drawn, Now from now'));
    isSame = true;
    final picks = tester.widgetList<PickList>(find.byType(PickList)).toList();
    expect([for (final pick in picks) (pick.words, pick.all.map((one) => one.value).join(' '))], [('The first run', '2 1'), ('The second run', 'null 2 1')]);
    picks.first.onPick('2');
    await tester.pumpAndSettle();
    expect(bed.door.paths.last, '/history/compare?one=2');
    expect(wordsIn(tester, find.byType(HistoryTab)), contains('Nothing is different'));
    await tester.tap(find.text('All runs'));
    await tester.pumpAndSettle();
    words = wordsIn(tester, find.byType(HistoryTab));
    expect(words, contains('First run'));
  });

  testWidgets('only files are compared while the project has mistakes', (tester) async {
    final all = allSaid();
    final (history, _, _) = await placed(tester, changed: {'compare': {...all['compare'] as Json, 'has_mistakes': true, 'results': <Json>[], 'values': <Json>[]}});
    history.compare((one: 11, other: null));
    await tester.pumpAndSettle();
    final words = wordsIn(tester, find.byType(HistoryTab));
    expect(words, contains('The project has mistakes now, so only its files are compared.'));
    expect(words, contains('daily.sql'));
    expect(words, isNot(contains('No result is different.')));
  });

  testWidgets('a star and the limit are kept', (tester) async {
    final (_, bed, _) = await placed(tester, changed: {'runs': allSaid()['list']}, answer: (asked) => switch (asked) {
      (path: '/history/limit', body: {'limit': 'much'}, signal: _) => throw const Refusal('trouble', '`much` is no size such as 20 GB'),
      (path: '/history/limit', body: _, signal: _) => {'taken': '74 kB', 'stars': null, 'limit': '7 GB', 'is_over': false},
      _ => null,
    });
    final star = find.byWidgetPredicate((one) => one is SignButton && (one.about ?? '').startsWith('Keep this run for good: '));
    expect(star, findsNWidgets(2));
    await tester.tap(star.last);
    await tester.pumpAndSettle();
    expect(posts(bed).single.path, '/history/1/star');
    expect(posts(bed).single.body, {'on': true});
    expect(star, findsOneWidget);
    // The star opens nothing.
    expect(find.text('Back to now'), findsNothing);

    await press(tester, 'Change the limit');
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(find.byType(TextField)).value, '5 GB');
    await tester.enterText(find.byType(EditableText), 'much');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(wordsIn(tester), contains('`much` is no size such as 20 GB.'));
    await tester.enterText(find.byType(EditableText), '7GB');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(posts(bed).last.body, {'limit': '7GB'});
    expect(find.byType(TextField), findsNothing);
    expect(wordsIn(tester), contains('of 7 GB'));
    // Escape leaves it as it is.
    await press(tester, 'Change the limit');
    await tester.pumpAndSettle();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byType(TextField), findsNothing);
    expect(posts(bed), hasLength(3));
  });

  testWidgets('older runs come below', (tester) async {
    final all = allSaid(), runs = all['runs'] as Json;
    final (_, bed, _) = await placed(tester, answer: (asked) => asked.path.startsWith('/history?')
        ? {...runs, 'has_more': false, 'runs': [{...(runs['runs'] as List).last as Json, 'id': 1, 'changes': [[{'text': 'The very first', 'is': 'plain'}]]}]}
        : null);
    await press(tester, 'Show older runs');
    await tester.pumpAndSettle();
    expect(bed.door.paths.last, startsWith('/history?before='));
    expect(wordsIn(tester), contains('The very first'));
    expect(find.text('Show older runs'), findsNothing);
  });

  testWidgets('a run comes back only after a yes', (tester) async {
    final (history, bed, _) = await placed(tester);
    await history.look(1);
    await tester.pumpAndSettle();
    final before = FocusManager.instance.primaryFocus;
    await tester.tap(find.text('Bring it back'));
    await tester.pumpAndSettle();
    final words = wordsIn(tester, find.byType(AskBack));
    for (final part in [
      'Bring back the project of 20:00 yesterday?', 'daily.sql and total.sql get their old texts.', '3 saved results fit again, so nothing has to run.', 'new.py is newer than this run and stays.',
      'Your version of now is kept in the history.',
    ]) {
      expect(words, contains(part));
    }
    // The keyboard is on the question and on no button. Escape is a no.
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await tester.pumpAndSettle();
    expect(find.byType(AskBack), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byType(AskBack), findsNothing);
    expect(posts(bed), isEmpty);
    expect(FocusManager.instance.primaryFocus, isNot(before));

    await tester.tap(find.text('Bring it back'));
    await tester.pumpAndSettle();
    final yes = find.descendant(of: find.byType(AskBack), matching: find.text('Bring it back'));
    // A second click does not answer what nobody has read.
    await tester.tap(yes);
    await tester.pump();
    expect(posts(bed), isEmpty);
    await tester.pump(pause);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(posts(bed), isEmpty);
    await tester.tap(yes);
    await tester.pumpAndSettle();
    expect(posts(bed).single.path, '/history/1/back');
    expect(posts(bed).single.body, {'id': (allSaid()['back'] as Json)['id']});
    expect(history.then, null);
    expect(find.byType(AskBack), findsNothing);
    expect(bed.said.single, contains('What you had before is in the history.'));
  });

  testWidgets('a click on a question that is drawn, but gone, brings nothing back', (tester) async {
    var id = 'one';
    final (history, bed, _) = await placed(tester, answer: (asked) => asked.body == null && asked.path.endsWith('/back') ? {...allSaid()['back'] as Json, 'id': id} : null);
    await history.look(1);
    await history.ask();
    await tester.pump();
    await tester.pump(pause);
    id = 'two';
    await history.ask();
    await tester.tap(find.descendant(of: find.byType(AskBack), matching: find.text('Bring it back')));
    await tester.pumpAndSettle();
    expect(posts(bed), isEmpty);
    expect(history.asked!.id, 'two');
  });

  testWidgets('a run that is the same as now can only be closed', (tester) async {
    final (history, bed, _) = await placed(tester, changed: {'back': {...allSaid()['back'] as Json, 'is_empty': true}});
    await history.look(1);
    await history.ask();
    await tester.pumpAndSettle();
    final ask = find.byType(AskBack);
    expect(tester.widgetList<Button>(find.descendant(of: ask, matching: find.byType(Button))).map((one) => one.words), ['Close']);
    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();
    expect(ask, findsNothing);
    expect(posts(bed), isEmpty);
  });

  testWidgets('without runs, or without an answer, it says why', (tester) async {
    await placed(tester, changed: {'runs': {...allSaid()['list'] as Json, 'runs': <Json>[], 'count': 0}});
    expect(wordsIn(tester, find.byType(HistoryTab)), contains('This project has not run yet.'));
    await placed(tester, answer: (asked) => asked.path == '/history' ? throw const Refusal('trouble', 'The ledger is damaged') : null);
    expect(wordsIn(tester, find.byType(HistoryTab)), 'The ledger is damaged.');
  });

  testWidgets('it looks again when the project can be another one, and when a run begins', (tester) async {
    final all = allSaid(), bed = bedWith(all), history = historyOf(bed), state = all['offerState'] as Json;
    int times() => bed.door.paths.where((path) => path == '/history').length;
    Future<void> tell(Json changed) async {
      await show(tester, TabBody(server: bed.server, child: HistoryTab(history: history, state: Project({...state, ...changed}), pictureOf: (_, _) => const SizedBox())));
      await tester.pumpAndSettle();
    }

    await tell({});
    expect(times(), 1);
    await tell({'last_run': null});
    expect(times(), 1);
    await tell({'looks': 99});
    expect(times(), 2);
    await tell({'looks': 99, 'run': {'is_light': true}});
    expect(times(), 2);
    await tell({'looks': 99, 'run': {'is_light': false}});
    expect(times(), 3);
    expect(wordsIn(tester), contains('running'));
  });

  testWidgets('it fits in little room', (tester) async {
    final all = allSaid(), bed = bedWith(all), history = historyOf(bed);
    for (final compared in [null, (one: 11, other: null)]) {
      history.compare(compared);
      await show(tester, TabBody(server: bed.server, size: const Size(300, 500), child: HistoryTab(history: history, state: Project(all['offerState'] as Json), pictureOf: (_, _) => const SizedBox())));
      await tester.pumpAndSettle();
      expect(tester.takeException(), null);
    }
  });
}
