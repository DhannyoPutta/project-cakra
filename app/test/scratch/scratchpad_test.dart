// Trying lines of SQL and Python in the scratchpad.

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/editor/editor.dart';
import 'package:cakrawala_app/panel/table.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/scratch/scratchpad.dart';
import 'package:cakrawala_app/scratch/tries.dart';
import 'package:cakrawala_app/scratch/trying.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../made_up.dart';
import '../see.dart';

const _weight = {'words': 'light', 'grade': 'light', 'bytes': 3100, 'work': '3.1 kB', 'mostly': null, 'by': 'plan'};
const _ran = {'id': 1, 'is_current': true, 'seconds': 0.1, 'has_rows': false, 'rows': null, 'pictures': 0, 'text': null, 'printed': '', 'mistake': null};
const _new = {
  'id': 1, 'language': 'sql', 'text': '', 'edit': 1, 'is_known': true, 'reads': <String>[], 'weight': null, 'unknown': null, 'mistake': null, 'needs': null, 'question': null,
  'asks': null, 'is_light': false, 'is_running': false, 'seconds': null, 'ran': null,
};
const _hostile = "<img src=x onerror='window.isHtml=1'>";
final _dot = base64Decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==');

class _Core extends MadeUp {
  _Core(super.answer);

  @override
  Future<Uint8List> bytes(String path, {Signal? signal}) async => _dot;
}

class Pad {
  Pad(List<Json> tries) : _tries = [...tries] {
    trying = Trying(server, _seen, say: said.add);
    addTearDown(() {
      isShown.value = false;
      trying.dispose();
    });
  }

  final List<Json> _tries;
  List<Try> get _seen => [for (final one in _tries) Try({..._new, ...one})];
  final said = <String>[], steps = <String>[], isShown = ValueNotifier(true);
  Object? refusal;
  late final Trying trying;
  late final door = _Core((asked) {
    final path = asked.path, body = asked.body as Json?;
    if (path.contains('/rows')) {
      final about = Uri.parse(path).queryParameters, from = int.parse(about['from']!), most = int.parse(about['most']!);
      return {
        'columns': [{'name': 'day', 'type': 'DATE'}, {'name': 'note', 'type': 'VARCHAR'}], 'more_columns': 0, 'has_more': from + most < 30, 'all_rows': null, 'fits': null,
        'rows': [for (int i = from; i < 30 && i < from + most; i++) ['2026-01-${'${i + 1}'.padLeft(2, '0')}', _hostile]],
      };
    }
    if (path == '/tries') {
      _tries.add({'id': 7, 'language': body!['language']});
      return {'id': 7};
    }
    if (path.endsWith('/step') && refusal != null) throw refusal!;
    if (path.endsWith('/delete') || path.endsWith('/step')) _tries.removeWhere((one) => path.contains('/${one['id'] ?? 1}/'));
    return {'edit': 2};
  });
  late final server = Server(door, 1);

  /// The core says something new about a try.
  void change(Json fields, [int at = 0]) {
    _tries[at] = {..._tries[at], ...fields};
    trying.tries = _seen;
  }

  void look() => trying.tries = _seen;
  List<String> get done => [for (final path in door.paths) if (!path.contains('/rows')) path];
}

Future<Pad> open(WidgetTester tester, List<Json> tries, {String theme = 'dark', Project? state, Size size = const Size(760, 620)}) async {
  final pad = Pad(tries);
  await show(tester, Here(server: pad.server, child: ValueListenableBuilder(
    valueListenable: pad.isShown,
    builder: (_, isShown, _) => isShown ? Scratchpad(state: state ?? cafeState(), trying: pad.trying, onStep: pad.steps.add) : const SizedBox(),
  )), size: size, theme: theme);
  await settle(tester);
  return pad;
}

Future<void> settle(WidgetTester tester) async {
  for (int i = 0; i < 5; i++) {
    await tester.pump();
  }
}

Future<void> press(WidgetTester tester, String words) async {
  await tester.tap(find.widgetWithText(Button, words));
  await settle(tester);
}

Future<void> end(WidgetTester tester, Pad pad) async {
  pad.isShown.value = false;
  await tester.pump(const Duration(seconds: 2));
}

CodeLineEditingController code(WidgetTester tester) => tester.widget<CodeEditor>(find.byType(CodeEditor)).controller;
bool hasKeyboard() => FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<CodeEditor>() != null;
Finder words(String text) => find.textContaining(text, findRichText: true);

void main() {
  testWidgets('without a try it says what this is for, and a new one gets the cursor', (tester) async {
    final pad = await open(tester, []);
    expect(words('Try a few lines on any result'), findsOneWidget);
    await see(tester, 'scratch_empty');
    await tester.tap(find.text('+ New try'));
    await settle(tester);
    pad.look();
    await settle(tester);
    expect(pad.door.asked.first.path, '/tries');
    expect(pad.door.asked.first.body, {'language': 'sql'});
    expect(hasKeyboard(), isTrue);
    expect(words('Write SQL, and use any step by its name.'), findsOneWidget);
    expect(find.text('Make it a step'), findsNothing);
    // An empty one goes without a question.
    await press(tester, 'Delete');
    pad.look();
    await settle(tester);
    expect(pad.done.last, '/tries/7/delete');
    expect(find.byType(CodeEditor), findsNothing);
    await end(tester, pad);
  });

  testWidgets('a project that is not allowed yet has no tries', (tester) async {
    final pad = await open(tester, [], state: Project({...cafeState().json, 'question': {'id': 'a', 'folder': '/x', 'rows': <Object>[], 'rest': <Object>[]}}));
    expect(words('once this project is allowed'), findsOneWidget);
    expect(find.byType(Button), findsNothing);
    await end(tester, pad);
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('light SQL answers while one types ($theme)', (tester) async {
      final pad = await open(tester, theme: theme, [
        {'text': 'SELECT day, note\nFROM daily', 'reads': ['daily'], 'weight': _weight, 'is_light': true, 'ran': {..._ran, 'has_rows': true, 'rows': 30}},
      ]);
      expect(words('Reads daily. 30 rows, not saved.'), findsOneWidget);
      expect(find.byType(TableGrid), findsOneWidget);
      expect(tester.widget<TableGrid>(find.byType(TableGrid)).table.rows, hasLength(10));
      expect(find.text('Run'), findsNothing, reason: 'there is nothing to click');
      await see(tester, 'scratch_$theme');
      await press(tester, '20 more rows');
      expect(tester.widget<TableGrid>(find.byType(TableGrid)).table.rows, hasLength(30));
      expect(find.textContaining('more row'), findsNothing);

      // A mistake says where it is, and the last answer stays, only paler.
      await tester.tapAt(tester.getTopLeft(find.byType(CodeEditor)) + const Offset(300, 30), kind: PointerDeviceKind.mouse);
      await settle(tester);
      expect(hasKeyboard(), isTrue);
      tester.testTextInput.enterText('FROM dailyx');
      await tester.pump();
      expect(words('Reads daily. 30 rows'), findsOneWidget);
      await tester.pump(const Duration(milliseconds: 400));
      expect(pad.door.asked.last.body, {'language': 'sql', 'text': 'SELECT day, note\nFROM dailyx'});
      await settle(tester);
      const wrong = 'There is no result `dailyx`. Did you mean `daily`?';
      pad.change({
        'text': 'SELECT day, note\nFROM dailyx', 'edit': 2, 'weight': null, 'reads': <String>[], 'is_light': false, 'mistake': {'line': 2, 'message': wrong},
        'ran': {..._ran, 'has_rows': true, 'rows': 30, 'is_current': false},
      });
      await settle(tester);
      await tester.pump(const Duration(seconds: 1));
      expect(find.text('Line 2: $wrong'), findsOneWidget);
      expect(tester.widget<AnimatedOpacity>(find.byType(AnimatedOpacity)).opacity, 0.55);
      expect(words('This result is from before your last change.'), findsOneWidget);
      expect(find.text('Run'), findsNothing, reason: 'a click would not help');
      expect(hasKeyboard(), isTrue);
      await see(tester, 'scratch_wrong_$theme');

      // It is all there after going somewhere else.
      pad.isShown.value = false;
      await settle(tester);
      pad.isShown.value = true;
      await settle(tester);
      code(tester).undo();
      expect(code(tester).text, 'SELECT day, note\nFROM daily');
      await end(tester, pad);
    });
  }

  testWidgets('Python waits for a click, and shows what it prints and gives', (tester) async {
    final pad = await open(tester, [{'language': 'python', 'text': 'print(1)\n1 + 1'}]);
    expect(words('Has not run yet.'), findsOneWidget);
    expect(find.text('weight unknown', findRichText: true), findsOneWidget);
    await press(tester, 'Run');
    expect(pad.done, ['/tries/1/run']);
    pad.change({'is_running': true, 'seconds': 0.0});
    await settle(tester);
    expect(find.textContaining('Running,'), findsNothing);
    await tester.pump(const Duration(seconds: 1));
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Running, 2 s'), findsOneWidget);
    await press(tester, 'Stop');
    expect(pad.done.last, '/tries/1/stop');
    pad.change({'is_running': false, 'seconds': null, 'ran': {..._ran, 'printed': '$_hostile\n\n', 'text': '2', 'pictures': 1, 'mistake': {'line': null, 'message': 'NameError: name \'no\' is not defined'}}});
    await settle(tester);
    expect(find.text(_hostile), findsOneWidget);
    expect(find.text('2'), findsOneWidget);
    expect(words('NameError'), findsOneWidget);
    expect(find.bySemanticsLabel('Picture 1 of try 1'), findsOneWidget);
    await see(tester, 'scratch_python');
    // Ctrl-Enter runs it too, with what was typed last.
    await tester.tapAt(tester.getTopLeft(find.byType(CodeEditor)) + const Offset(300, 30), kind: PointerDeviceKind.mouse);
    await tester.pump();
    tester.testTextInput.enterText('2 + 2');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await settle(tester);
    expect(pad.done.sublist(pad.done.length - 2), ['/tries/1', '/tries/1/run']);
    expect(code(tester).text, 'print(1)\n2 + 2');
    await end(tester, pad);
  });

  testWidgets('another language is another editor with the same words', (tester) async {
    final pad = await open(tester, [{'text': 'x'}]);
    await tester.tap(find.text('Python'));
    await settle(tester);
    expect((code(tester).file, code(tester).text), ('Try 1.py', 'x'));
    expect(pad.door.asked.last.body, {'language': 'python', 'text': 'x'});
    await end(tester, pad);
  });

  testWidgets('a try becomes a step, and another one is deleted after a question', (tester) async {
    final pad = await open(tester, [
      {'text': 'SELECT max(cups) AS most FROM daily', 'reads': ['daily'], 'ran': {..._ran, 'has_rows': true, 'rows': 1}}, {'id': 2, 'text': 'SELECT 1'},
    ]);
    await tester.tap(find.text('Make it a step').first);
    await settle(tester);
    expect(words('Gets daily. Its code goes into nodes/NAME.sql.'), findsOneWidget);
    tester.testTextInput.enterText('Most');
    await settle(tester);
    expect(words('nodes/most.sql'), findsOneWidget);
    await see(tester, 'scratch_step');
    pad.refusal = const Refusal('trouble', 'There is a step `most` already');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(words('There is a step most already.'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(words('Its code goes into'), findsNothing);
    expect(hasKeyboard(), isTrue);
    pad.refusal = null;
    await tester.tap(find.text('Make it a step').first);
    await settle(tester);
    tester.testTextInput.enterText('most');
    await settle(tester);
    await press(tester, 'Add step');
    pad.look();
    await settle(tester);
    expect(pad.steps, ['most']);
    expect(find.byType(CodeEditor), findsOneWidget);

    await press(tester, 'Delete');
    expect(words('Delete this try? Nobody can bring it back.'), findsOneWidget);
    await see(tester, 'scratch_delete');
    await press(tester, 'Keep it');
    await press(tester, 'Delete');
    await press(tester, 'Delete');
    pad.look();
    await settle(tester);
    expect(pad.done.last, '/tries/2/delete');
    expect(find.byType(CodeEditor), findsNothing);
    await end(tester, pad);
  });

  testWidgets('Python has to run once before it becomes a step', (tester) async {
    final pad = await open(tester, [{'language': 'python', 'text': '1'}]);
    await press(tester, 'Make it a step');
    expect(words('Run it once first'), findsOneWidget);
    await press(tester, 'Close');
    expect(words('Has not run yet.'), findsOneWidget);
    await end(tester, pad);
  });
}
