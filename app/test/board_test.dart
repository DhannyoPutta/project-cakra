// The parts of a project put together, against `crates/cli/page/src/Board.tsx` and the browser
// tests of the page.

import 'dart:async';
import 'dart:collection' show UnmodifiableMapView;
import 'dart:convert';

import 'package:cakrawala_app/board.dart';
import 'package:cakrawala_app/canvas/canvas.dart';
import 'package:cakrawala_app/canvas/cards.dart' show Wire;
import 'package:cakrawala_app/canvas/chart_card.dart' show ChartCard;
import 'package:cakrawala_app/canvas/view.dart' as view show moved;
import 'package:cakrawala_app/canvas/view.dart' show zoomed;
import 'package:cakrawala_app/canvas/wire_bar.dart' show WireBar;
import 'package:cakrawala_app/charts/chart_face.dart' show ChartFace;
import 'package:cakrawala_app/code/edits.dart' show CodeRead, Edit;
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/desk.dart';
import 'package:cakrawala_app/history/history.dart' show whenOf;
import 'package:cakrawala_app/look/wear.dart' show Look;
import 'package:cakrawala_app/panel/areas.dart' show Part, moved, usual;
import 'package:cakrawala_app/panel/room.dart' show Areas;
import 'package:cakrawala_app/panel/step_panel.dart' show StepPanel;
import 'package:cakrawala_app/parts/button.dart' show Button;
import 'package:cakrawala_app/parts/chart/answering.dart' show PlotPicture;
import 'package:cakrawala_app/parts/chart/figure_view.dart' show FigureView;
import 'package:cakrawala_app/parts/chart/pieces.dart' show PathPiece, Pieced;
import 'package:cakrawala_app/parts/hint.dart' show Hint;
import 'package:cakrawala_app/parts/scrolled.dart' show Barred, Scrolled;
import 'package:cakrawala_app/views/choosing.dart' show Tile;
import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;
import 'package:flutter_test/flutter_test.dart';

import 'canvas/bed.dart' as bed;
import 'charts_test.dart' show chart, show;
import 'history/history_test.dart' show past;
import 'history/looking_test.dart' show back;
import 'runs_test.dart' show asks, question, run;
import 'see.dart' show brightest, coloursIn, see;
import 'telling/told.dart' show Told;
import 'whole.dart';

/// The desk behind the board, for what no test can reach with a click yet.
Desk deskOf(WidgetTester tester) => (tester.state(find.byType(Board)) as dynamic).desk as Desk;

String? get focused => FocusManager.instance.primaryFocus?.debugLabel;

/// A proposal waits.
const proposed = {
  'proposals': {'all': [{'at': 1798659262, 'id': 'a1', 'is_damaged': false, 'name': 'louder', 'steps': ['daily']}], 'halves': <Object>[], 'trouble': null},
};

/// Counts how often somebody asks for its steps, and how often somebody writes all of it as text.
class _Counted extends UnmodifiableMapView<String, dynamic> {
  _Counted(super.map);
  final asked = <Object?>[];
  int written = 0;

  @override
  void forEach(void Function(String key, dynamic value) action) {
    written++;
    super.forEach(action);
  }

  @override
  dynamic operator [](Object? key) {
    asked.add(key);
    return super[key];
  }
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('choosing a card changes the panel, $theme', (tester) async {
      final board = OneBoard(tester);
      await board.open(null, const Size(1440, 900), theme);
      await see(tester, 'board-$theme');
      expect(find.text('busiest: 2026-12-19'), findsNothing);
      await tester.clickCard('forecast');
      expect(tester.scene.chosen, 'forecast');
      expect(allWords(tester), contains('busiest: 2026-12-19'));
      expect(allWords(tester), contains('2 rows, 2 columns'));
      await see(tester, 'forecast-$theme');
      // Each step begins with its result, whatever was open before.
      await tester.hit(tab('Why'));
      expect(allWords(tester), contains('Nothing changed since its last run.'));
      await tester.clickCard('daily');
      expect(board.core.looked.last, startsWith('/api/at/1/steps/daily/rows'));
      await tester.hit(tab('Output'));
      expect(allWords(tester), contains('baked'));
      // A tab of the project does not stay when somebody goes to a card.
      await tester.hit(tab('History'));
      expect(allWords(tester), contains('9 runs, 2 MB of 5 GB'));
      await tester.clickCard('forecast');
      expect(allWords(tester), contains('busiest: 2026-12-19'));
      await board.close();
    });
  }

  testWidgets('a mistake leaves the cards as they were', (tester) async {
    final board = OneBoard(tester);
    await board.open();
    await tester.clickCard('forecast');
    await board.say(cafeWith(changed: {...broken, 'looks': 2}));
    await see(tester, 'mistake');
    final said = allWords(tester);
    expect(said, contains('The project has a mistake'));
    expect(said, contains('The cards show the project as it was before.'));
    expect(said, contains('busiest: 2026-12-19'));
    expect(tester.scene.cards, hasLength(5));
    expect(find.text('Up to date'), findsNothing);
    // Only the cards and the wires are of before, and not the buttons and the ground.
    final colours = Look.of(tester.element(find.byType(Canvas)));
    expect(brightest(await coloursIn(tester, tester.getRect(find.widgetWithText(Button, 'See all')))), greaterThan(0.7));
    expect(await coloursIn(tester, tester.getRect(find.byType(Canvas))), contains(colours.canvas.back));
    expect(brightest(await coloursIn(tester, bed.Board(tester).boxOf('sales').deflate(4))), lessThan(0.6));
    // It is right again.
    await board.say(cafeWith(changed: {'looks': 3}));
    expect(allWords(tester), isNot(contains('mistake')));
    expect(tester.scene.chosen, 'forecast');
    await board.close();
  });

  testWidgets('a project that begins with a mistake has only its own tabs', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, _) => path.endsWith('/back') ? back(1) : null;
    await board.open(cafeWith(changed: broken));
    await see(tester, 'bare');
    expect(allWords(tester), contains('Repair the file in your editor. The cards appear as soon as it is right.'));
    expect([for (final one in ['Result', 'Code', 'Setup', 'Output', 'Why', 'Story']) if (tab(one).evaluate().isNotEmpty) one], isEmpty);
    expect(find.byType(Canvas), findsNothing);
    // Going back helps most, so that is open.
    expect(allWords(tester), contains('9 runs'));
    for (final name in ['Scratchpad', 'Views', 'Proposals', 'Terminal', 'History']) {
      await tester.hit(tab(name));
      expect(tester.takeException(), null, reason: name);
    }
    // An earlier run has cards, and without it there are none again.
    await tester.hit(find.byKey(const ValueKey(1)).hitTestable());
    expect(tester.scene.cards, hasLength(5));
    expect(allWords(tester), contains('You are looking at'));
    await tester.hitWords('Back to now');
    expect(find.byType(Canvas), findsNothing);
    expect(allWords(tester), contains('The project has a mistake'));
    final tabs = find.ancestor(of: find.byWidget(FocusManager.instance.primaryFocus!.context!.widget), matching: tab('History'));
    expect(tabs, findsOneWidget, reason: 'the keyboard is on the open tab, and not on nothing');
    // It comes back, and with it all cards.
    await tester.hit(find.byKey(const ValueKey(1)).hitTestable());
    await tester.hitWords('Bring it back');
    expect(allWords(tester), contains('a.sql'));
    await see(tester, 'bring-back');
    // A click that comes with the question is no yes.
    await tester.pump(const Duration(seconds: 1));
    await tester.hit(find.text('Bring it back').hitTestable().last);
    expect(board.core.to('/history/1/back'), [{'id': 'q1'}]);
    await board.say(cafeWith(changed: {'looks': 9}));
    expect(tester.scene.cards, hasLength(5));
    expect(tab('Result'), findsOneWidget);
    await board.close();
  });

  testWidgets('an earlier run shows as it was, and nothing can change there', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, _) => switch (path.split('/').last) {
      '2' => {...cafeWith(steps: {'shopping': {'looks': [{'result': 'output', 'value': '4.0'}]}}, without: ['chart']), 'past': past(2)},
      _ => null,
    };
    await board.open();
    await tester.clickCard('forecast');
    await tester.hit(tab('History'));
    await tester.hit(find.byKey(const ValueKey(2)).hitTestable());
    await see(tester, 'past');
    expect(allWords(tester), contains('You are looking at ${whenOf(past(2)['at'] as num).whole}. Nothing here can change.'));
    expect([for (final card in tester.scene.cards) card.name], isNot(contains('chart')));
    expect(tester.scene.chosen, 'forecast');
    for (final words in ['+ Step', '+ Data', '+ Chart', 'Tidy up', 'Up to date']) {
      expect(find.text(words), findsNothing, reason: words);
    }
    // Neither the pointer nor the keyboard moves a card.
    final at = bed.Board(tester).placeOf('daily');
    await (await tester.dragTo(tester.gripOf('daily'), tester.gripOf('daily') + const Offset(120, 60))).up();
    await settle(tester);
    expect(bed.Board(tester).placeOf('daily'), at);
    expect(board.core.to('/places'), isEmpty);
    // Tabs of a step ask for what was there then.
    await tester.clickCard('daily');
    expect(board.core.looked.last, contains('past=2'));
    await tester.hit(tab('Setup'));
    expect(tester.takeException(), null);
    await tester.hit(tab('Output'));
    expect(allWords(tester), contains('The history keeps what a step gave, and not what it printed.'));
    await tester.hit(tab('Scratchpad'));
    expect(allWords(tester), contains('Click Back to now to use it.'));
    await tester.hit(tab('Proposals'));
    expect(allWords(tester), contains('Click Back to now to see it.'));
    // The state of now can change behind it.
    await board.say(cafeWith(changed: {'looks': 7}, without: ['shopping']));
    expect([for (final card in tester.scene.cards) card.name], contains('shopping'));
    await tester.hitWords('Back to now');
    expect([for (final card in tester.scene.cards) card.name], allOf(contains('chart'), isNot(contains('shopping'))));
    expect(focused, 'board', reason: 'the keyboard goes to the cards');
    await board.close();
  });

  testWidgets('two runs are compared from the line on top, also when the panel is hidden', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, _) => path.endsWith('/compare') ? {'files': <Object>[], 'values': <Object>[], 'results': <Object>[], 'has_mistakes': false} : null;
    await board.open();
    await tester.hit(tab('History'));
    await tester.hit(find.byKey(const ValueKey(2)).hitTestable());
    await tester.hit(tab('Result'));
    board.arranging.isHidden = true;
    await settle(tester);
    expect(tab('Result').hitTestable(), findsNothing);
    await tester.hitWords('Compare with now');
    expect(board.arranging.isHidden, false);
    expect(board.core.looked.last, contains('/compare'));
    await board.close();
  });

  testWidgets('a question before a run stands in the largest area, and leaving it gives the keyboard back', (tester) async {
    final board = OneBoard(tester);
    final waits = cafeWith(changed: {'question': {
      ...question('q1'),
      'rows': [{'step': 'chart', 'is_command': true, 'words': [{'text': 'python', 'is': 'command'}], 'below': <String>[], 'notes': <Object>[]}]},
      'overall': {...cafeWith()['overall'] as Json, 'would_run': 3}});
    await board.open(waits);
    await tester.hitWords('Run 3 steps');
    await see(tester, 'question');
    expect(allWords(tester), contains('cafe wants to do this on your computer:'));
    expect(board.core.sent, isEmpty, reason: 'nothing runs before the yes');
    // Of two areas, the largest one.
    expect(tab('Result').hitTestable(), findsNothing);
    // Enter by accident is no yes, and P does not hide what is asked.
    await tester.pump(const Duration(seconds: 1));
    await tester.keyOf(LogicalKeyboardKey.enter);
    await tester.keyOf(LogicalKeyboardKey.keyP);
    expect(board.core.sent, isEmpty);
    expect(board.arranging.isHidden, false);
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(find.text('Allow'), findsNothing);
    expect(allWords(tester), contains('Nothing ran.'));
    expect(find.descendant(of: find.byWidget(FocusManager.instance.primaryFocus!.context!.widget), matching: find.text('Run 3 steps')), findsOneWidget);
    // Another card is no answer.
    await tester.hitWords('Run 3 steps');
    await tester.clickCard('daily');
    expect(find.text('Allow'), findsNothing);
    expect(board.core.to('/run'), isEmpty);
    // The yes.
    await tester.hitWords('Run 3 steps');
    await tester.pump(const Duration(seconds: 1));
    await tester.hitWords('Allow');
    expect([...board.core.to('/allow'), ...board.core.to('/run')], [{'id': 'q1'}, {'step': null}]);
    await board.close();
  });

  testWidgets('after a question whose button is gone, the keyboard is in the panel', (tester) async {
    final board = OneBoard(tester);
    final heavy = cafeWith(changed: {'asks': asks('a1'), 'looks': 2});
    await board.open(cafeWith(steps: {'forecast': {'results': <Object>[], 'standing': {'is': 'not_run', 'word': 'not run yet', 'more': ''}}}));
    await tester.clickCard('forecast');
    bool isInPanel() => Scrolled.maybeOf(FocusManager.instance.primaryFocus!.context!) != null;
    // The button to run it stands where the question comes.
    await tester.hitWords('Run forecast');
    expect(board.core.to('/run'), [{'step': 'forecast'}]);
    await board.say(heavy);
    expect(isInPanel(), false);
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(isInPanel(), true);
    // The same when the panel is hidden: then there is only its row.
    await board.say(cafeWith(changed: {'looks': 3}));
    board.arranging.isHidden = true;
    await settle(tester);
    FocusManager.instance.primaryFocus?.unfocus();
    await board.say({...heavy, 'asks': asks('a2'), 'looks': 4});
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<StepPanel>(), isNotNull);
    await board.close();
  });

  testWidgets('a question about heavy steps shows also when the panel is hidden', (tester) async {
    final board = OneBoard(tester);
    await board.open();
    board.arranging.isHidden = true;
    await settle(tester);
    await board.say(cafeWith(changed: {'asks': asks('a1', hasRest: true), 'looks': 2}));
    expect(allWords(tester), contains('It is heavy.'));
    await tester.pump(const Duration(seconds: 1));
    await tester.hitWords('Run nothing');
    expect(board.core.to('/dismiss'), [{'id': 'a1'}]);
    expect(tab('Result').hitTestable(), findsNothing, reason: 'it is hidden again');
    await board.close();
  });

  testWidgets('running and stopping', (tester) async {
    final board = OneBoard(tester);
    await board.open(cafeWith(changed: {'run': run()}));
    expect(allWords(tester), contains('Running'));
    await tester.hitWords('Stop');
    expect(board.core.to('/stop'), hasLength(1));
    await board.say(cafeWith());
    expect(find.text('Stop'), findsNothing);
    await board.close();
  });

  testWidgets('a new step from the menu, and why a name is refused', (tester) async {
    final board = OneBoard(tester);
    var isGood = false;
    board.core.answer = (path, _) => path.endsWith('/change') && !isGood ? throw const Refusal('mistakes', 'There is a step `daily` already') : null;
    await board.open();
    await tester.hitWords('+ Step');
    await see(tester, 'menu-step');
    await tester.enterText(find.byType(EditableText), 'daily');
    await settle(tester);
    expect(allWords(tester), contains('Its code goes into nodes/daily.sql.'));
    await tester.keyOf(LogicalKeyboardKey.enter);
    expect(allWords(tester), contains('There is a step daily already.'));
    isGood = true;
    await tester.enterText(find.byType(EditableText), 'late');
    await settle(tester);
    await tester.hitWords('Add step');
    expect(board.core.to('/change').last, {'change': {'do': 'add_step', 'name': 'late', 'kind': 'sql', 'from': null}, 'place': null});
    expect(find.text('Add step'), findsNothing);
    final late = {...(cafeWith()['steps'] as List).cast<Json>().last, 'name': 'late'};
    await board.say(cafeWith(changed: {'looks': 2, 'steps': [...cafeWith()['steps'] as List, late]}));
    expect((tester.scene.chosen, deskOf(tester).order.first), ('late', 'Code'));
    // Escape closes one, and a second one takes its place.
    await tester.hitWords('+ Data');
    await tester.hitWords('+ Chart');
    expect(find.text('Add data'), findsNothing);
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(deskOf(tester).menu, null);
    await board.close();
  });

  testWidgets('new data has the name of its file', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, _) => path.endsWith('/data') ? ['numbers.csv', 'more/Sales 2026.csv'] : null;
    await board.open();
    await tester.hitWords('+ Data');
    await tester.enterText(find.byType(EditableText).first, 'more/Sales 2026.csv');
    await settle(tester);
    await see(tester, 'menu-data');
    expect(tester.widgetList<EditableText>(find.byType(EditableText)).last.controller.text, 'sales_2026');
    await tester.hitWords('Add data');
    expect(board.core.to('/change').single, {'change': {'do': 'add_data', 'name': 'sales_2026', 'data': 'more/Sales 2026.csv'}, 'place': null});
    await board.close();
  });

  testWidgets('a wire pulled to an empty place asks for a chart or a step', (tester) async {
    final board = OneBoard(tester);
    await board.open();
    final from = tester.inWindow(tester.scene.startOf((step: 'daily', result: 'output')));
    final to = tester.boxOf('daily').bottomLeft + const Offset(20, 90);
    await (await tester.dragTo(from, to)).up();
    await settle(tester);
    await see(tester, 'pulled');
    // It ran, so there is something to look at.
    expect(deskOf(tester).menu?.is_, 'chart');
    await tester.hitWords('Step');
    expect(allWords(tester), contains('Gets daily.'));
    await tester.enterText(find.byType(EditableText), 'weekly');
    await settle(tester);
    await tester.hitWords('Add step');
    final sent = board.core.to('/change').single as Json;
    expect(sent['change'], {'do': 'add_step', 'name': 'weekly', 'kind': 'sql', 'from': {'step': 'daily', 'result': 'output'}});
    expect(sent['place'], isNotNull, reason: 'the new card stands where the wire was let go');
    await board.close();
  });

  testWidgets('a wire from a choice asks for which answer', (tester) async {
    final board = OneBoard(tester);
    await board.open(cafeWith(steps: {'daily': {'results': [{'name': 'output', 'shows': 'text', 'type': 'choice', 'is_there': true, 'is_old': false}]}}));
    final from = tester.inWindow(tester.scene.startOf((step: 'daily', result: 'output')));
    await (await tester.dragTo(from, tester.boxOf('shopping').center)).up();
    await settle(tester);
    await see(tester, 'choice');
    expect(allWords(tester), contains('shopping runs when daily says'));
    await tester.keyOf(LogicalKeyboardKey.arrowRight);
    await tester.hitWords('Connect');
    expect(board.core.to('/change').single, {'change': {'do': 'connect', 'step': 'shopping', 'from': {'step': 'daily', 'result': 'no'}}, 'place': null});
    expect(deskOf(tester).menu, null);
    await board.close();
  });

  testWidgets('a deleted step comes back with one press', (tester) async {
    final board = OneBoard(tester);
    Object? no;
    board.core.answer = (path, _) => path.endsWith('/change') ? {'undo': 7} : path.endsWith('/undo') && no != null ? throw no : null;
    await board.open();
    await tester.clickCard('shopping');
    await tester.hit(tab('Setup'));
    await tester.hitWords('Delete step');
    await tester.hit(find.text('Delete step').hitTestable().last);
    await board.say(cafeWith(without: ['shopping'], changed: {'looks': 2}));
    await see(tester, 'deleted');
    expect(allWords(tester), contains('Deleted the step shopping.'));
    no = const Refusal('trouble', 'the disk is full');
    await tester.hitWords('Undo');
    expect(allWords(tester), contains('the disk is full.'));
    no = null;
    await tester.hitWords('Undo');
    expect(board.core.to('/undo'), [{'id': 7}, {'id': 7}]);
    expect(allWords(tester), contains('shopping is back.'));
    await board.say(cafeWith(changed: {'looks': 3}));
    expect(tester.scene.chosen, 'shopping');
    // Too late, so there is no second try.
    await tester.hit(tab('Setup'));
    await tester.hitWords('Delete step');
    await tester.hit(find.text('Delete step').hitTestable().last);
    no = const Refusal('over', 'Nothing was brought back: cakrawala.toml changed after that');
    await tester.hitWords('Undo');
    expect(allWords(tester), contains('Nothing was brought back'));
    expect(find.text('Undo'), findsNothing);
    await tester.pump(const Duration(seconds: 7));
    await settle(tester);
    expect(allWords(tester), isNot(contains('Nothing was brought back')));
    await board.close();
  });

  testWidgets('something said about the project leaves the way back after a delete', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, _) => path.endsWith('/change') ? {'undo': 7} : null;
    await board.open();
    await tester.clickCard('shopping');
    await tester.hit(tab('Setup'));
    await tester.hitWords('Delete step');
    await tester.hit(find.text('Delete step').hitTestable().last);
    await board.say(cafeWith(without: ['shopping'], changed: {'looks': 2}));
    deskOf(tester).history.say('That run cannot be compared.');
    await settle(tester);
    await see(tester, 'two messages');
    expect(allWords(tester), contains('That run cannot be compared.'));
    await tester.hitWords('Undo');
    expect(board.core.to('/undo'), [{'id': 7}]);
    await board.close();
  });

  testWidgets('a chart on the board: the panel is about the step that feeds it', (tester) async {
    final board = OneBoard(tester);
    await board.open(cafeWith(changed: {'charts': [chart('cups', {...show('bars', {'from': 'daily', 'of': 'cups'}), 'title': 'Cups per day'}).json]}));
    await see(tester, 'chart');
    expect(tester.scene.cards, hasLength(6));
    final id = tester.scene.cards.last.name;
    await tester.clickCard(id);
    expect((tester.scene.chosen, deskOf(tester).step?.name), (id, 'daily'));
    // After it is gone, the panel stays there.
    await board.say(cafeWith(changed: {'looks': 2}));
    expect((tester.scene.chosen, deskOf(tester).step?.name), ('daily', 'daily'));
    await board.close();
  });

  testWidgets('in a low window, the list of charts for a pulled wire gets shorter', (tester) async {
    final board = OneBoard(tester), kinds = await Told().get('/api/parts');
    board.core.answer = (path, _) => path.endsWith('/parts') ? kinds : null;
    await board.open(cafeWith(changed: proposed), const Size(900, 650));
    final from = tester.inWindow(tester.scene.startOf((step: 'daily', result: 'output')));
    await (await tester.dragTo(from, tester.boxOf('daily').bottomLeft + const Offset(20, 60))).up();
    await settle(tester);
    await see(tester, 'pulled-low');
    expect(tester.takeException(), null);
    expect(find.byType(Tile), findsWidgets);
    final last = tester.getRect(find.textContaining('It takes columns that fit'));
    expect(last.bottom, lessThanOrEqualTo(tester.getRect(find.byType(Canvas)).bottom));
    await board.close();
  });

  testWidgets('a bar shows that all of it scrolls, beside what is in it', (tester) async {
    final board = OneBoard(tester);
    await board.open(null, const Size(900, 420));
    final bar = find.ancestor(of: find.byType(Areas), matching: find.byType(Barred));
    expect(tester.getRect(bar).right - tester.getRect(find.byType(Areas)).right, 12);
    final before = tester.getTopLeft(find.byType(Canvas)).dy;
    // It can be taken with the mouse.
    final hand = await tester.startGesture(tester.getRect(bar).topRight + const Offset(-6, 12), kind: PointerDeviceKind.mouse);
    await hand.moveBy(const Offset(0, 30));
    await tester.pump();
    await hand.moveBy(const Offset(0, 60));
    await hand.up();
    await settle(tester);
    expect(tester.getTopLeft(find.byType(Canvas)).dy, lessThan(before));
    // With room for all, it is gone and leaves nothing free.
    tester.view.physicalSize = const Size(900, 1200);
    await settle(tester);
    expect(tester.getRect(bar).right, tester.getRect(find.byType(Areas)).right);
    await board.close();
  });

  testWidgets('a card that is dragged does not build the charts again, and a new state does', (tester) async {
    final board = OneBoard(tester);
    Json withChart(String title) => cafeWith(changed: {'charts': [chart('cups', {...show('bars', {'from': 'daily', 'of': 'cups'}), 'title': title}).json]});
    await board.open(withChart('Cups per day'));
    ChartFace face() => tester.widget(find.byType(ChartFace));
    ChartCard around() => tester.widget(find.byType(ChartCard));
    final before = face(), shell = around(), home = bed.Board(tester).placeOf('daily'), hand = await bed.Board(tester).grab(bed.Board(tester).gripOf('daily'));
    await hand.moveBy(const Offset(0, 90));
    await hand.up();
    await settle(tester);
    expect((bed.Board(tester).placeOf('daily') == home, identical(face(), before), identical(around(), shell)), (false, true, true));
    await board.say(withChart('Cups in a day'));
    expect(face().title, 'Cups in a day');
    // Something else in the project is different, and the picture of this chart is not.
    FigureView figure() => tester.widget(find.byType(FigureView));
    final drawn = figure();
    await board.say({...withChart('Cups in a day'), 'name': 'other'});
    expect(identical(figure(), drawn), isTrue);
    final same = face();
    await board.say({...withChart('Cups in a day'), 'name': 'another'});
    expect(identical(face(), same), isTrue);
    final json = withChart('Cups in a day'), daily = (json['steps'] as List).cast<Json>().firstWhere((step) => step['name'] == 'daily');
    await board.say({...json, 'steps': [for (final step in json['steps'] as List) identical(step, daily) ? {...daily, 'old': 'yes'} : step]});
    expect((identical(face(), same), allWords(tester).contains('Out of date')), (false, true));
    await board.close();
  });

  testWidgets('when a zoom ends, a chart is not built again but only what looks different from there', (tester) async {
    final board = OneBoard(tester);
    await board.open(cafeWith(changed: {'charts': [chart('cups', show('bars', {'from': 'daily', 'of': 'cups'})).json]}));
    final scene = bed.Board(tester).scene, middle = scene.size.center(Offset.zero);
    List<PathPiece> outlines() => [
      for (final one in tester.widgetList<CustomPaint>(find.descendant(of: find.byType(PlotPicture), matching: find.byType(CustomPaint))))
        if (one.painter case final Pieced painter) ...painter.pieces.whereType<PathPiece>(),
    ];
    Future<Set<String>> builtAt(double zoom) async {
      final built = <String>{};
      debugOnRebuildDirtyWidget = (one, _) => built.add('${one.widget.runtimeType}');
      scene.look(zoomed(scene.view, zoom / scene.view.zoom, middle));
      await tester.pump(const Duration(milliseconds: 160));
      await tester.pump();
      debugOnRebuildDirtyWidget = null;
      return built;
    }

    await builtAt(1);
    final near = outlines();
    for (final (zoom, isFar) in [(0.3, true), (1.0, false)]) {
      final built = await builtAt(zoom);
      expect(scene.isFar, isFar);
      expect(built.intersection({'ChartFace', 'ChartCard', 'Acts', 'ViewCard', 'FigureView', '_ChartView', 'Answering'}), isEmpty);
      // These only paint again. If they were built, all of the chart would be laid out too.
      expect(built.intersection({'PlotPicture', 'Near', 'SoftLine', 'TitleLine'}), isEmpty);
      // From far away, some of the lines are not there. The others are the same.
      expect(outlines().every((one) => near.any((other) => identical(one, other))), isTrue);
      expect(outlines(), hasLength(isFar ? lessThan(near.length) : near.length));
    }
    await board.close();
  });

  testWidgets('the project is not read again for each chart when only the canvas is built', (tester) async {
    final board = OneBoard(tester), said = _Counted(cafeWith(changed: {'charts': [chart('cups', show('bars', {'from': 'daily', 'of': 'cups'})).json]}));
    await board.open(said);
    final scene = bed.Board(tester).scene;
    said.asked.clear();
    scene.look(view.moved(scene.view, const Offset(10, 0)));
    await tester.pump(const Duration(milliseconds: 160));
    await tester.pump();
    expect(said.asked.where((name) => name == 'steps'), isEmpty);
    await board.close();
  });

  testWidgets('when the core says the same again, nothing is written as text to compare it', (tester) async {
    final board = OneBoard(tester), counted = <_Counted>[];
    // The core sends everything again, so no two of them are the same object.
    _Counted count(Object? json) => (counted..add(_Counted((json as Map).cast()))).last;
    Json said() {
      final all = jsonDecode(jsonEncode(cafeWith(changed: {'charts': [chart('cups', show('bars', {'from': 'daily', 'of': 'cups'})).json]}))) as Json;
      return {...all, 'steps': [for (final step in all['steps'] as List) count({...step as Json, 'setup': {...step['setup'] as Json, 'knobs': [for (final knob in step['setup']['knobs'] as List) count(knob)]}})],
        'charts': [for (final chart in all['charts'] as List) count(chart)]};
    }

    await board.open(said());
    final face = tester.widget(find.byType(ChartFace));
    counted.clear();
    await board.say(said());
    expect((counted.length > 5, identical(tester.widget(find.byType(ChartFace)), face)), (true, true));
    // The panel is about `chart`, and takes a copy of that one step.
    expect([for (final one in counted) if (one.written > 0 && one['name'] != 'chart') one['name']], isEmpty);
    await board.close();
  });

  testWidgets('which step is open is looked for once, and not by each part of the board', (tester) async {
    final board = OneBoard(tester), all = cafeWith(), steps = all['steps'] as List, last = _Counted(steps.last as Json);
    await board.open({...all, 'steps': [...steps.take(steps.length - 1), last]});
    last.asked.clear();
    final hand = await bed.Board(tester).grab(bed.Board(tester).gripOf('daily'));
    await hand.moveBy(const Offset(0, 90));
    await hand.up();
    await tester.pump();
    // Once for its card, and once for each of the three areas.
    expect(last.asked.where((name) => name == 'standing').length, lessThan(5));
    await board.close();
  });

  testWidgets('when the core says the same again, no card is made anew', (tester) async {
    final board = OneBoard(tester);
    _Counted? first;
    Json said() {
      final all = jsonDecode(jsonEncode(cafeWith())) as Json, steps = all['steps'] as List;
      first = _Counted(steps.first as Json);
      return {...all, 'steps': [first, ...steps.skip(1)]};
    }

    await board.open(said());
    final before = deskOf(tester).cards.cards;
    await board.say(said());
    // `growth` is only on a card.
    expect(first!.asked.where((name) => name == 'growth'), isEmpty);
    expect(deskOf(tester).cards.cards, same(before));

    // A card with something new is made again.
    await board.say({...said(), 'steps': [{...first!, 'mistake': {'short': 'no such file', 'message': 'no such file'}}, ...(said()['steps'] as List).skip(1)]});
    expect(deskOf(tester).cards.cards.first.isWrong, isTrue);
    await board.close();
  });

  testWidgets('a low window scrolls, and each part keeps its room', (tester) async {
    final board = OneBoard(tester);
    await board.open(null, const Size(900, 420));
    expect(tester.takeException(), null);
    final canvas = tester.getSize(find.byType(Canvas));
    expect(canvas.height, greaterThanOrEqualTo(172));
    final before = tester.getTopLeft(find.byType(Canvas)).dy;
    await see(tester, 'low');
    // On the words at the top, because the wheel on the cards makes them larger.
    await tester.wheel(tester.getCenter(find.text('Light').first), const Offset(0, 300));
    await settle(tester);
    expect(tester.getTopLeft(find.byType(Canvas)).dy, lessThan(before));
    await tester.wheel(const Offset(300, 60), const Offset(0, 3000));
    await settle(tester);
    expect(tester.getBottomLeft(find.byType(Areas)).dy, lessThanOrEqualTo(420));
    await see(tester, 'low-end');
    await board.close();
  });

  testWidgets('a high window is full, and warnings take their room from the cards', (tester) async {
    final board = OneBoard(tester);
    await board.open();
    double end() => tester.getBottomLeft(find.byType(Areas)).dy;
    final before = end(), top = tester.getTopLeft(find.byType(Canvas)).dy;
    await board.say(cafeWith(changed: {'warnings': [{'file': 'cakrawala.toml', 'line': 4, 'message': 'warning: `daily` does not use it yet'}], 'looks': 2}));
    expect(allWords(tester), contains('does not use it yet'));
    expect((end(), tester.getTopLeft(find.byType(Canvas)).dy > top), (before, true));
    await board.close();
  });

  testWidgets('a wire gets a colour, and an earlier run shows those of then', (tester) async {
    final board = OneBoard(tester);
    Json teal(Wire wire) => {'from': wire.from, 'result': wire.result, 'to': wire.to, 'input': wire.input, 'answer': wire.label, 'colour': 'teal'};
    await board.open();
    final wire = tester.scene.wires.firstWhere((wire) => wire.from == 'sales'), other = tester.scene.wires.firstWhere((wire) => wire.from == 'forecast');
    board.core.answer = (path, _) => path.endsWith('/2') ? {...cafeWith(), 'past': past(2), 'wire_colours': [teal(other)]} : null;
    expect(tester.scene.colours, isEmpty);
    final points = tester.scene.ways[wire]!.points, at = bed.Board(tester).inWindow(Offset.lerp(points.first.at, points.last.at, 0.4)!);
    await bed.Board(tester).click(at);
    await settle(tester);
    await tester.hit(find.byWidgetPredicate((one) => one is Hint && one.words == 'Purple'));
    expect(board.core.to('/wires'), [{'wire': {...teal(wire)}..remove('colour'), 'colour': 'purple'}]);
    expect(tester.scene.colours, {wire: 'purple'});
    await tester.hit(tab('History'));
    await tester.hit(find.byKey(const ValueKey(2)).hitTestable());
    expect(tester.scene.colours, {other: 'teal'});
    await bed.Board(tester).click(at);
    await settle(tester);
    expect(find.byType(WireBar), findsNothing);
    await tester.hitWords('Back to now');
    expect(tester.scene.colours, {wire: 'purple'});
    expect(board.core.to('/wires'), hasLength(1));
  });

  testWidgets('places that cannot be saved are said once above the cards', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, _) => path.endsWith('/places') ? throw const Refusal('trouble', 'the disk is full') : null;
    await board.open();
    await (await tester.dragTo(tester.gripOf('daily'), tester.gripOf('daily') + const Offset(0, 80))).up();
    await tester.pump(const Duration(seconds: 1));
    await settle(tester);
    expect(allWords(tester), contains('The places of the cards could not be saved: the disk is full'));
    await board.close();
  });

  group('the terminal', () {
    /// Next to the tabs of the steps.
    Part apart() => moved(usual(), ['Terminal'], (at: 'cards', side: 'right'));

    testWidgets('has the keyboard only when somebody opened its tab', (tester) async {
      final board = OneBoard(tester, hasTerminal: true);
      await board.open();
      final shell = deskOf(tester).shell!;
      await tester.hit(tab('Terminal'));
      expect(shell.focus.hasFocus, true);
      expect(board.heard, [1]);
      // Another tab and back: whoever was in it is in it again.
      await tester.hit(tab('Result'));
      expect(shell.focus.hasFocus, false);
      await tester.hit(tab('Terminal'));
      expect(shell.focus.hasFocus, true);
      // F6 leaves it for its tab.
      await tester.keyOf(LogicalKeyboardKey.f6);
      expect(shell.focus.hasFocus, false);
      expect(find.ancestor(of: find.byWidget(FocusManager.instance.primaryFocus!.context!.widget), matching: tab('Terminal')), findsOneWidget);
      await board.close();
    });

    testWidgets('gets nothing that is typed for the board', (tester) async {
      final board = OneBoard(tester, hasTerminal: true, areas: apart());
      await board.open();
      final shell = deskOf(tester).shell!;
      expect(tab('Terminal').hitTestable(), findsOneWidget);
      expect(shell.focus.hasFocus, false);
      await tester.hit(tab('Terminal'));
      expect(shell.focus.hasFocus, true);
      await tester.clickCard('daily');
      expect(shell.focus.hasFocus, false);
      await tester.hit(tab('Why'));
      await board.say(cafeWith(changed: {'looks': 5}));
      expect(shell.focus.hasFocus, false);
      await tester.keyOf(LogicalKeyboardKey.keyP);
      await tester.keyOf(LogicalKeyboardKey.keyP);
      expect(shell.focus.hasFocus, false);
      expect(board.core.to('/terminal/keys'), isEmpty);
      await board.close();
    });

    testWidgets('that is switched off says how to have it', (tester) async {
      final board = OneBoard(tester);
      await board.open();
      await tester.hit(tab('Terminal'));
      expect(allWords(tester), contains('The terminal is switched off'));
      await board.close();
    });
  });

  group('before its tab closes', () {
    CodeRead read(String text) => CodeRead({'run': null, 'file': 'nodes/daily.sql', 'text': text, 'version': 'v $text', 'why': null});

    /// Somebody typed, and the same file was changed outside before it was saved.
    Future<Edit> both(WidgetTester tester, OneBoard board) async {
      final edit = deskOf(tester).edits.of('daily');
      edit.reading()(read('old'));
      edit.type('mine');
      board.core.answer = (path, body) => path.endsWith('/daily/code') && (body! as Json)['before'] != 'v theirs'
          ? {'version': null, 'now': {'text': 'theirs', 'version': 'v theirs'}} : path.endsWith('/daily/code') ? {'version': 'v mine', 'now': null} : null;
      await tester.pump(const Duration(seconds: 1));
      await settle(tester);
      expect(edit.standing.is_, 'changed');
      return edit;
    }

    testWidgets('it asks which version of a file should stay', (tester) async {
      final board = OneBoard(tester);
      await board.open();
      await both(tester, board);
      var shows = 0;
      bool? isLeft;
      Future<void> leave() async {
        isLeft = null;
        unawaited(board.leaving[1]!(() => shows += 1).then((is_) => isLeft = is_));
        await settle(tester);
      }

      await leave();
      await see(tester, 'closing');
      expect((shows, isLeft), (1, null));
      expect(allWords(tester), contains('Before this tab closes: which version of nodes/daily.sql should stay?'));
      await tester.keyOf(LogicalKeyboardKey.escape);
      expect(isLeft, false);
      expect(find.text('Compare them'), findsNothing);
      // Both are in the Code tab of the step.
      board.arranging.isHidden = true;
      await leave();
      await tester.hitWords('Compare them');
      expect((isLeft, board.arranging.isHidden, tester.scene.chosen, deskOf(tester).order.first), (false, false, 'daily', 'Code'));
      await leave();
      await tester.hitWords('Keep mine and close');
      expect(isLeft, true);
      expect((board.core.to('/daily/code').last as Json)['text'], 'mine');
      await board.close();
    });

    testWidgets('a run of before or a question do not hide the way to compare', (tester) async {
      final board = OneBoard(tester);
      await board.open();
      await both(tester, board);
      await tester.hit(tab('History'));
      await tester.hit(find.byKey(const ValueKey(2)).hitTestable());
      expect(allWords(tester), contains('You are looking at'));
      unawaited(board.leaving[1]!(() {}));
      await settle(tester);
      await tester.hitWords('Compare them');
      expect((deskOf(tester).then, deskOf(tester).step?.name, deskOf(tester).order.first), (null, 'daily', 'Code'));
      await board.close();
    });

    testWidgets('what cannot be saved is said, and a second click closes it', (tester) async {
      final board = OneBoard(tester);
      await board.open();
      final edit = deskOf(tester).edits.of('daily');
      edit.reading()(read('old'));
      board.core.answer = (path, _) => path.endsWith('/code') ? throw const Refusal('trouble', 'The disk is full') : null;
      edit.type('mine');
      final first = await tester.runAsync(() => board.leaving[1]!(() {}));
      await settle(tester);
      expect(first, false);
      expect(allWords(tester), contains('The code of daily is not saved yet. Its Code tab says why. To close the tab without it, click × again.'));
      expect(await tester.runAsync(() => board.leaving[1]!(() {})), true);
      await board.close();
    });

    testWidgets('nobody waits for an answer when the tab is gone', (tester) async {
      final board = OneBoard(tester);
      await board.open();
      await both(tester, board);
      bool? isLeft;
      unawaited(board.leaving[1]!(() {}).then((is_) => isLeft = is_));
      await settle(tester);
      await board.close();
      expect(isLeft, false);
      expect(board.leaving, isEmpty);
      expect(tester.takeException(), null);
    });
  });
}
