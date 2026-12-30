// Changing the code of a step.

import 'dart:async';

import 'package:cakrawala_app/code/code.dart';
import 'package:cakrawala_app/code/edits.dart';
import 'package:cakrawala_app/code/standing.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/editor/editor.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';
import '../see.dart';

/// Files that somebody can change from outside.
class Files {
  Files() {
    addTearDown(() {
      tab.value = null;
      edits.dispose();
    });
  }

  final texts = {'first': 'SELECT 1 AS n\n', 'second': 'SELECT n FROM first\n'};
  final _versions = <String, int>{};
  String versionOf(String step) => 'v${_versions[step] ?? 1}';

  void write(String step, String text) {
    texts[step] = text;
    _versions[step] = (_versions[step] ?? 1) + 1;
  }

  Object? refusal;
  final others = <Object?>[];
  late final server = madeUp((asked) {
    final step = asked.path.split('/')[2], body = asked.body as Json?;
    if (step == 'told') return {'run': 'echo hello', 'file': null, 'text': null, 'version': null, 'why': 'This step runs a program, and has no file'};
    if (body == null) return {'run': step == 'first' ? null : 'python second.py', 'file': 'nodes/$step.sql', 'text': texts[step], 'version': versionOf(step), 'why': null};
    if (refusal case final no?) throw no;
    if (body['before'] != versionOf(step)) return {'version': null, 'now': {'text': texts[step], 'version': versionOf(step)}};
    others.add(body['other']);
    write(step, body['text']);
    return {'version': versionOf(step), 'now': null};
  }).$1;
  late final edits = Edits(server, 'code');

  /// The step that shows, and how often the project was looked at.
  final tab = ValueNotifier<(String, int)?>(('first', 1));
  void look([String? step]) => tab.value = (step ?? tab.value!.$1, tab.value!.$2 + 1);
}

Future<Files> open(WidgetTester tester, {String theme = 'dark', Server Function(Server server)? at}) async {
  final files = Files();
  await show(tester, Here(server: at?.call(files.server) ?? files.server, child: ValueListenableBuilder(
    valueListenable: files.tab, builder: (_, tab, _) => tab == null ? const SizedBox() : Code(step: tab.$1, edits: files.edits, version: '${tab.$2}'),
  )), size: const Size(700, 360), theme: theme);
  await settle(tester);
  return files;
}

Future<void> settle(WidgetTester tester) async {
  for (int i = 0; i < 4; i++) {
    await tester.pump();
  }
}

CodeLineEditingController code(WidgetTester tester) => tester.widget<CodeEditor>(find.byType(CodeEditor).first).controller;
bool hasKeyboard(WidgetTester tester) => FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<CodeEditor>() != null;

/// Puts the cursor behind the last letter of the first line.
Future<void> clickIn(WidgetTester tester) async {
  await tester.tapAt(tester.getTopRight(find.byType(CodeEditor)) + const Offset(-30, 10), kind: PointerDeviceKind.mouse);
  await tester.pump(const Duration(seconds: 1));
}

Future<void> type(WidgetTester tester, String text) async {
  for (final letter in text.split('')) {
    final all = code(tester), line = all.lines[all.selection.extent.index].text, at = all.selection.extent.offset;
    tester.testTextInput.updateEditingValue(TextEditingValue(text: line.replaceRange(at, at, letter), selection: TextSelection.collapsed(offset: at + 1)));
    await tester.pump();
  }
}

Future<void> control(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
  await tester.sendKeyEvent(key);
  await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
  await settle(tester);
}

/// Nobody types for a while.
Future<void> rest(WidgetTester tester) async {
  await tester.pump(quiet);
  await settle(tester);
}

Future<void> end(WidgetTester tester, Files files) async {
  files.tab.value = null;
  await tester.pump(const Duration(seconds: 4));
}

void main() {
  testWidgets('code is saved when nobody types any more, and Ctrl-Z takes it back', (tester) async {
    final files = await open(tester);
    expect(code(tester).text, 'SELECT 1 AS n\n');
    expect(find.text('nodes/first.sql'), findsOneWidget);
    await clickIn(tester);
    expect(hasKeyboard(tester), isTrue);
    await type(tester, ', 2 AS p');
    expect(files.edits.of('first').standing.is_, 'saving');
    expect(files.texts['first'], 'SELECT 1 AS n\n');
    await rest(tester);
    expect(files.texts['first'], 'SELECT 1 AS n, 2 AS p\n');
    expect(files.edits.of('first').standing.is_, 'saved');
    // The board looks at it, and nothing of that disturbs who types.
    files.look();
    await settle(tester);
    expect(hasKeyboard(tester), isTrue);
    await type(tester, 'q');
    expect(code(tester).text, 'SELECT 1 AS n, 2 AS pq\n');
    await see(tester, 'code_dark');

    // Another step and back. It is saved when the editor goes away, and Ctrl-Z still knows everything.
    files.look('second');
    await settle(tester);
    expect(files.texts['first'], 'SELECT 1 AS n, 2 AS pq\n');
    expect(code(tester).text, 'SELECT n FROM first\n');
    expect(find.text('python second.py'), findsOneWidget);
    await see(tester, 'code_run');
    files.look('first');
    await settle(tester);
    await clickIn(tester);
    for (int i = 0; i < 6 && !code(tester).text.startsWith('SELECT 1 AS n\n'); i++) {
      await control(tester, LogicalKeyboardKey.keyZ);
    }
    expect(code(tester).text, 'SELECT 1 AS n\n');
    await control(tester, LogicalKeyboardKey.keyS);
    expect(files.texts['first'], 'SELECT 1 AS n\n');
    await end(tester, files);
  });

  testWidgets('without a file there is nothing to type in', (tester) async {
    final files = await open(tester);
    files.look('told');
    await settle(tester);
    expect(find.text('echo hello'), findsOneWidget);
    expect(find.text('This step runs a program, and has no file.'), findsOneWidget);
    expect(find.byType(CodeEditor), findsNothing);
    await end(tester, files);
  });

  testWidgets('an earlier run shows its code, and nobody types in it', (tester) async {
    final files = await open(tester, at: (server) => server.asOf(3));
    expect(find.byType(CodeEditor), findsNothing);
    expect(find.textContaining('SELECT 1 AS n'), findsOneWidget);
    expect(files.edits.of('first').last, isNull);
    await end(tester, files);
  });

  for (final theme in ['dark', 'light']) {
    for (final (i, kept) in [(0, 'mine'), (1, 'theirs')]) {
      testWidgets('of two changes the user chooses $kept, and the other one is kept ($theme)', (tester) async {
        final files = await open(tester, theme: theme);
        // Without anything typed, a change from outside only shows.
        files
          ..write('first', 'SELECT 2 AS n\n-- end\n')
          ..look();
        await settle(tester);
        expect(code(tester).text, 'SELECT 2 AS n\n-- end\n');
        await clickIn(tester);
        await type(tester, ", 'mine'");
        files
          ..write('first', "SELECT 'theirs' AS n\n-- end\n")
          ..look();
        await settle(tester);
        final both = tester.widgetList<CodeEditor>(find.byType(CodeEditor)).toList();
        expect([for (final one in both) one.controller.text], ["SELECT 2 AS n, 'mine'\n-- end\n", "SELECT 'theirs' AS n\n-- end\n"]);
        expect([for (final one in both) one.marked], [{0}, {0}]);
        expect(files.edits.undecided().keys, ['first']);
        await see(tester, 'code_choice_$theme');
        await tester.tap(find.text('Keep this one').at(i));
        await settle(tester);
        expect(code(tester).text, contains(kept));
        expect(files.texts['first'], contains(kept));
        final other = kept == 'mine' ? 'theirs' : 'mine';
        expect(files.others.last, contains(other));
        if (kept == 'mine') await see(tester, 'code_kept_$theme');
        // The other one is one click away, and so is this one again.
        for (final one in [other, kept]) {
          await tester.tap(find.text('Take the other one instead'));
          await settle(tester);
          expect(files.texts['first'], contains(one));
          expect(code(tester).text, contains(one));
        }
        await clickIn(tester);
        await type(tester, ' ');
        expect(find.text('Take the other one instead'), findsNothing);
        await rest(tester);
        await end(tester, files);
      });
    }
  }

  testWidgets('it says why the code is not saved, and what was typed stays', (tester) async {
    final files = await open(tester);
    await clickIn(tester);
    files.refusal = const Refusal('trouble', 'The disk is full');
    await type(tester, 'm');
    await rest(tester);
    expect(find.descendant(of: find.byType(NotSaved), matching: find.text('Not saved. The disk is full.')), findsOneWidget);
    expect(code(tester).text, 'SELECT 1 AS nm\n');
    await see(tester, 'code_trouble');
    files.refusal = null;
    await type(tester, 'o');
    await rest(tester);
    expect(find.byType(NotSaved).evaluate().where((one) => one.size!.height > 0), isEmpty);
    expect(files.texts['first'], 'SELECT 1 AS nmo\n');
    await end(tester, files);
  });
}
