import 'package:cakrawala_app/canvas/canvas.dart';
import 'package:cakrawala_app/canvas/new_card.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas, Flow, View;
import 'package:flutter_test/flutter_test.dart';

import '../answers.dart';
import '../see.dart';
import 'bed.dart';
import 'made_up.dart';

class _Files extends Answers {
  @override
  Future<List<String>> dataFiles() async => ['data/orders.csv', 'data/sales.csv'];
}

Widget _onBoard(Widget content, {Server? server, VoidCallback? onClose}) => Here(server: server ?? _Files(), child: Bed(
  flow: madeUp(4),
  editing: Editing(
    onConnect: (_, _, _) {}, onPull: (_, _) {}, onCut: (_) {}, onColour: (_, _) {}, buttons: const [], onCloseMenu: onClose ?? () {},
    menu: (at: const Offset(200, 260), from: (step: 'orders_1', result: 'output'), isWide: false, content: content),
  ),
));

String _codeFor(String name, String kind) => 'nodes/${name.isEmpty ? 'NAME' : name}.$kind';

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('how the menus look, $theme', (tester) async {
      await show(tester, theme: theme, _onBoard(NewStep(from: (step: 'orders_1', result: 'output'), isAnswer: false, codeFor: _codeFor, onAdd: ({required name, required kind, required from}) async => 'There is a step `$name` already')));
      await tester.pump();
      tester.testTextInput.enterText('Weekly sales');
      await tester.pump();
      expect(find.textContaining('nodes/weekly_sales.sql', findRichText: true), findsOne);
      await tester.tap(find.text('Add step'));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      expect(find.textContaining('already.', findRichText: true), findsOne);
      await see(tester, 'new-step-$theme');
      await show(tester, theme: theme, _onBoard(NewStep(from: (step: 'many', result: 'choice'), isAnswer: true, codeFor: _codeFor, onAdd: ({required name, required kind, required from}) async => null)));
      await see(tester, 'new-answer-$theme');
      await show(tester, theme: theme, _onBoard(NewData(nameFor: (file) => file.split('/').last.split('.').first, onAdd: ({required name, required data}) async => null)));
      await tester.pump();
      tester.testTextInput.enterText('sales');
      await tester.pump(const Duration(milliseconds: 300));
      await see(tester, 'new-data-$theme');
      await show(tester, theme: theme, _onBoard(When(from: 'many', to: 'total', onPick: (_) async => null)));
      await see(tester, 'when-$theme');
      expect(tester.takeException(), null);
    });
  }

  testWidgets('a step is added with its answer, by Enter, and only once', (tester) async {
    final added = <String>[];
    await show(tester, _onBoard(NewStep(from: (step: 'many', result: 'choice'), isAnswer: true, codeFor: _codeFor, onAdd: ({required name, required kind, required from}) async {
      added.add('$name $kind ${from!.step} ${from.result}');
      return null;
    })));
    await tester.pump();
    expect(tester.widget<Button>(find.widgetWithText(Button, 'Add step')).isOff, true);
    tester.testTextInput.enterText('9 Big Orders!');
    await tester.pump();
    await tester.tap(find.text('Python'));
    await tester.tap(find.text('no'));
    await tester.pump();
    await tester.tap(find.text('big_orders_').last);
    await tester.pump();
    await tester.key(LogicalKeyboardKey.enter);
    expect(added, ['big_orders_ python many no']);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('Enter on a choice adds the step or draws the wire', (tester) async {
    final done = <String>[];
    await show(tester, _onBoard(When(from: 'many', to: 'total', onPick: (answer) async {
      done.add(answer);
      return null;
    })));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(done, ['no']);
    await show(tester, _onBoard(NewStep(from: null, isAnswer: false, codeFor: _codeFor, onAdd: ({required name, required kind, required from}) async {
      done.add('$name $kind');
      return null;
    })));
    await tester.pump();
    tester.testTextInput.enterText('weekly');
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.numpadEnter);
    await tester.pump();
    expect(done, ['no', 'weekly python']);
  });

  testWidgets('data gets the name of its file until somebody types another one', (tester) async {
    final added = <String>[];
    await show(tester, _onBoard(NewData(nameFor: (file) => file.split('/').last.split('.').first, onAdd: ({required name, required data}) async {
      added.add('$name $data');
      return null;
    })));
    await tester.pump();
    tester.testTextInput.enterText('data/orders.csv');
    await tester.pump(const Duration(milliseconds: 300));
    await tester.tap(find.text('Add data'));
    await tester.pump();
    expect(added, ['orders data/orders.csv']);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('Enter sends the last letters too, if they are not drawn yet', (tester) async {
    final added = <String>[];
    await show(tester, _onBoard(NewData(nameFor: (file) => file, onAdd: ({required name, required data}) async {
      added.add('$name $data');
      return null;
    })));
    await tester.pump();
    tester.testTextInput.enterText('sales');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(added, ['sales sales']);
    await show(tester, _onBoard(NewStep(from: null, isAnswer: false, codeFor: _codeFor, onAdd: ({required name, required kind, required from}) async {
      added.add(name);
      return null;
    })));
    await tester.pump();
    tester.testTextInput.enterText('w');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump(const Duration(seconds: 1));
    expect(added.last, 'w');
  });
}
