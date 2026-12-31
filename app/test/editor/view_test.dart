// The editor as somebody sees and uses it.

import 'package:cakrawala_app/editor/editor.dart';
import 'package:cakrawala_app/editor/field.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../system/fake.dart';

const _sql = '''-- What each city sold.
select city, count(*) as many, sum(total_eur) as "all"
from orders
where day >= date '2026-01-01' /* since
  the change */ and total_eur > 12.5
\tand not is_test
group by city
order by 3 desc;''';

/// Where a letter is: the window has an edge of 16, and of 8 above, and the text is 44 further.
Offset at(num line, num letter) => Offset(16 + 44 + letter * 7.324, 8 + line * 20 + 10);

Future<CodeLineEditingController> open(WidgetTester tester, String text, {String file = 'a.sql', Size size = const Size(640, 260), String theme = 'dark', bool isFocused = true}) async {
  final code = CodeLineEditingController.fromText(text, file: file);
  addTearDown(code.dispose);
  await show(tester, CodeEditor(controller: code, autofocus: isFocused), size: size, theme: theme);
  await tester.pump();
  return code;
}

/// Ends the blinking.
Future<void> end(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 2));
}

Future<void> press(WidgetTester tester, LogicalKeyboardKey key, [List<LogicalKeyboardKey> held = const []]) async {
  for (final one in held) {
    await tester.sendKeyDownEvent(one);
  }
  await tester.sendKeyEvent(key);
  for (final one in held) {
    await tester.sendKeyUpEvent(one);
  }
  await tester.pump();
}

/// What is copied goes here and not to the computer.
String? Function() clipboard(WidgetTester tester, [String? start]) {
  String? copied = start;
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
    if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'];
    return call.method == 'Clipboard.getData' ? {'text': copied} : null;
  });
  addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
  return () => copied;
}

ScrollPosition down(WidgetTester tester) => tester.stateList<ScrollableState>(find.byType(Scrollable)).first.position;

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('it shows the colours, the numbers and the line of the cursor ($theme)', (tester) async {
      final code = await open(tester, _sql, theme: theme);
      code.selection = CodeLineSelection.collapsed(index: 1, offset: 20);
      await tester.pump();
      await see(tester, 'editor_$theme');
      code.selection = const CodeLineSelection(base: CodeLinePosition(index: 2, offset: 2), extent: CodeLinePosition(index: 5, offset: 4));
      await tester.pump();
      await see(tester, 'editor_chosen_$theme');
      await end(tester);
    });
  }

  testWidgets('what nobody would see has a sign, and all signs of the world have their place', (tester) async {
    final code = await open(tester, "select 'a\u200bb\u202ec\u0007 d'\n漢字 = 'é' 😀 |\n\tx\ty");
    await see(tester, 'editor_signs');
    for (final (line, length) in [(0, 17), (1, 12), (2, 4)]) {
      for (int offset = 0; offset <= length; offset++) {
        final field = tester.renderObject<RenderCodeField>(find.byType(CodeField)), place = CodeLinePosition(index: line, offset: offset);
        if (line == 1 && offset == 10) continue; // Between the halves of 😀.
        expect(field.placeAt(field.caretAt(place).centerLeft + const Offset(1, 0)), place, reason: '$place ${code.lines[line]}');
      }
    }
    await end(tester);
  });

  testWidgets('the pointer on a sign for what nobody would see tells its name', (tester) async {
    final code = await open(tester, "select 'a\u200bb\u00a0c\u115f d'\nfrom t");
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: const Offset(600, 200));
    Future<void> rest(Offset place) async {
      await mouse.moveTo(place);
      for (int i = 0; i < 4; i++) {
        await tester.pump(const Duration(milliseconds: 300));
      }
    }

    final told = find.textContaining('Hidden character');
    for (final (letter, words) in [(9.5, 'Hidden character: zero width space (U+200B)'), (11.5, 'Hidden character: no-break space (U+00A0)'), (13.5, 'Hidden character: U+115F')]) {
      await rest(at(0, letter));
      expect(find.text(words), findsOneWidget);
    }
    await see(tester, 'editor_hidden');
    for (final place in [at(0, 8.5), at(0, 12.5), at(1, 9.5), const Offset(30, 20)]) {
      await rest(place);
      expect(told, findsNothing, reason: '$place');
    }
    await rest(at(0, 9.5));
    code.insert('x');
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(told, findsNothing, reason: 'the text below the pointer is another');
    // It stands above the text and takes nothing from it.
    await rest(at(0, 11.5));
    await mouse.down(at(0, 11.4));
    await mouse.up();
    await tester.pump(const Duration(seconds: 1));
    expect('${code.selection}', '0:11-0:11');
    await mouse.removePointer();
    await end(tester);
  });

  testWidgets('the mouse chooses letters, words and lines', (tester) async {
    final fake = useFakeSystem();
    final code = await open(tester, _sql, isFocused: false);
    final mouse = await tester.startGesture(at(1, 7), kind: PointerDeviceKind.mouse);
    await mouse.moveTo(at(2, 4));
    await mouse.up();
    await tester.pump(const Duration(seconds: 1));
    expect('${code.selection}', '1:7-2:4');
    Future<void> click(Offset place) async {
      final mouse = await tester.startGesture(place, kind: PointerDeviceKind.mouse);
      await mouse.up();
      await tester.pump();
    }

    final dragged = code.selectedText;
    await click(at(2, 7.2));
    expect('${code.selection}', '2:7-2:7');
    expect(fake.isMarked, dragged, reason: 'the middle button still pastes what was marked last');
    await click(at(2, 7.2));
    expect('${code.selection}', '2:5-2:11');
    expect(fake.isMarked, 'orders');
    await click(at(2, 7.2));
    expect('${code.selection}', '2:0-3:0');
    await tester.pump(const Duration(seconds: 1));
    await click(const Offset(30, 40));
    expect('${code.selection}', '2:0-3:0', reason: 'a click on the numbers does nothing');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await click(at(0, 2));
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    expect('${code.selection}', '2:0-0:2');
    await end(tester);
  });

  testWidgets('typing, keys and a program that puts signs together', (tester) async {
    final code = await open(tester, 'a\nb');
    tester.testTextInput.enterText('ab');
    await tester.pump();
    expect(code.text, 'ab\nb');
    await press(tester, LogicalKeyboardKey.enter);
    tester.testTextInput.enterText('new');
    await press(tester, LogicalKeyboardKey.arrowDown);
    await press(tester, LogicalKeyboardKey.keyZ, [LogicalKeyboardKey.controlLeft]);
    expect(code.text, 'ab\n  \nb');
    // While signs are put together, the keys belong to that program.
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'に', selection: TextSelection.collapsed(offset: 1), composing: TextRange(start: 0, end: 1)));
    await tester.pump();
    await see(tester, 'editor_composing');
    final before = code.text;
    await press(tester, LogicalKeyboardKey.enter);
    expect(code.text, before);
    await end(tester);
  });

  testWidgets('without a choice, copy and cut take the whole line, and it comes back as one', (tester) async {
    final copied = clipboard(tester), code = await open(tester, 'one\ntwo\nthree'), ctrl = [LogicalKeyboardKey.controlLeft];
    await press(tester, LogicalKeyboardKey.keyX, ctrl);
    expect((copied(), code.text), ('one\n', 'two\nthree'));
    await press(tester, LogicalKeyboardKey.end);
    await press(tester, LogicalKeyboardKey.keyV, ctrl);
    expect(code.text, 'one\ntwo\nthree');
    expect('${code.selection.extent}', '1:3');
    await press(tester, LogicalKeyboardKey.keyA, ctrl);
    await press(tester, LogicalKeyboardKey.keyC, ctrl);
    expect(copied(), 'one\ntwo\nthree');
    await press(tester, LogicalKeyboardKey.keyV, ctrl);
    expect(code.text, 'one\ntwo\nthree');
    await end(tester);
  });

  testWidgets('the right button has cut, copy, paste and select all, and the editor keeps the keyboard', (tester) async {
    final copied = clipboard(tester), code = await open(tester, 'one two\nthree');
    Finder line(String words) => find.widgetWithText(ItemFace, words);
    List<(String, bool)> lines() => [for (final one in tester.widgetList<ItemFace>(find.byType(ItemFace))) (one.words, one.isOff)];
    Future<void> menu(Offset place) async {
      await tester.tapAt(place, kind: PointerDeviceKind.mouse, buttons: kSecondaryButton);
      await tester.pump();
    }
    Future<void> tap(String words) async {
      await tester.tap(line(words), kind: PointerDeviceKind.mouse);
      await tester.pump();
    }

    await menu(at(0, 5));
    expect(lines(), [('Cut', true), ('Copy', true), ('Paste', false), ('Select all', false)]);
    expect('${code.selection.extent}', '0:5');
    await tap('Select all');
    expect((code.selectedText, lines().length), ('one two\nthree', 0));
    // On what is marked, it stays marked.
    await menu(at(1, 2));
    await see(tester, 'editor_menu');
    await press(tester, LogicalKeyboardKey.arrowDown);
    await press(tester, LogicalKeyboardKey.enter);
    expect((copied(), code.text), ('one two\nthree', ''));
    await menu(at(0, 0));
    await tap('Paste');
    expect(code.text, 'one two\nthree');
    await press(tester, LogicalKeyboardKey.contextMenu);
    await press(tester, LogicalKeyboardKey.escape);
    expect(lines(), isEmpty);
    await menu(at(0, 0));
    await press(tester, LogicalKeyboardKey.arrowRight);
    expect((lines().length, '${code.selection.extent}'), (0, '0:1'), reason: 'any other key does what it always does');
    await end(tester);
    await show(tester, CodeEditor(controller: code, isReadOnly: true), size: const Size(640, 260));
    await menu(at(0, 0));
    expect(lines(), [('Copy', true), ('Select all', false)]);
    await end(tester);
  });

  testWidgets('Escape and then Tab leaves it, and Tab alone goes in', (tester) async {
    final code = CodeLineEditingController.fromText('a', file: 'a.sql'), inside = FocusNode(), other = FocusNode();
    int saved = 0;
    await show(tester, Column(children: [
      Expanded(child: CodeEditor(controller: code, focusNode: inside, autofocus: true, onSave: () => saved++)),
      Focus(focusNode: other, child: const SizedBox(width: 20, height: 20)),
    ]));
    await tester.pump();
    await press(tester, LogicalKeyboardKey.tab);
    expect(code.text, '  a');
    await press(tester, LogicalKeyboardKey.keyS, [LogicalKeyboardKey.controlLeft]);
    expect(saved, 1);
    await press(tester, LogicalKeyboardKey.escape);
    await press(tester, LogicalKeyboardKey.tab);
    expect((code.text, inside.hasFocus, other.hasFocus), ('  a', false, true));
    expect(saved, 2);
    await end(tester);
    inside.dispose();
    other.dispose();
  });

  testWidgets('the cursor is always seen, and the place comes back', (tester) async {
    final code = await open(tester, [for (int i = 0; i < 300; i++) 'select $i'].join('\n'));
    await press(tester, LogicalKeyboardKey.end, [LogicalKeyboardKey.controlLeft]);
    expect(down(tester).pixels, down(tester).maxScrollExtent - 12);
    tester.testTextInput.enterText('select 299 ${'long ' * 40}');
    await tester.pump();
    final across = tester.stateList<ScrollableState>(find.byType(Scrollable)).last.position;
    expect(across.pixels, closeTo(across.maxScrollExtent, 2));
    await see(tester, 'editor_end');
    await press(tester, LogicalKeyboardKey.home);
    expect(across.pixels, 0);
    await press(tester, LogicalKeyboardKey.pageUp);
    expect(code.selection.extent.index, lessThan(292));
    final was = down(tester).pixels;
    await show(tester, const SizedBox());
    await show(tester, CodeEditor(controller: code), size: const Size(640, 260));
    expect(down(tester).pixels, was);
    await end(tester);
  });

  testWidgets('only to look at, long lines go on below and the ones that differ have another ground', (tester) async {
    final code = CodeLineEditingController.fromText('select ${[for (int i = 0; i < 30; i++) 'column_$i'].join(', ')}\nfrom a\nwhere b', file: 'a.sql');
    await show(tester, Align(alignment: Alignment.topLeft, child: SizedBox(width: 300, child: ConstrainedBox(
      constraints: const BoxConstraints(maxHeight: 240), child: CodeEditor(controller: code, isReadOnly: true, wraps: true, isAsTall: true, marked: const {0, 2}),
    ))), size: const Size(400, 420));
    expect(tester.getSize(find.byType(CodeEditor)).height, 240);
    final mouse = await tester.startGesture(at(1, 0), kind: PointerDeviceKind.mouse);
    await mouse.moveTo(at(2, 5));
    await mouse.up();
    await tester.pump(const Duration(seconds: 1));
    await see(tester, 'editor_differs');
    expect(code.selection.extent.index, 0);
    await press(tester, LogicalKeyboardKey.backspace);
    expect(code.text, startsWith('select column_0'));
    await end(tester);
  });

  testWidgets('it is as high as its lines if it does not scroll itself', (tester) async {
    final code = CodeLineEditingController.fromText('a\nb', file: 'a.sql');
    await show(tester, SingleChildScrollView(child: CodeEditor(controller: code, isAsTall: true, autofocus: true)), size: const Size(400, 120));
    await tester.pump();
    expect(tester.getSize(find.byType(CodeEditor)).height, 52);
    for (int i = 0; i < 6; i++) {
      await press(tester, LogicalKeyboardKey.enter);
    }
    await tester.pump();
    expect(tester.getSize(find.byType(CodeEditor)).height, 172);
    expect(tester.state<ScrollableState>(find.byType(Scrollable).first).position.pixels, greaterThan(0));
    await end(tester);
  });

  testWidgets('a screen reader hears the file, the text and how to leave', (tester) async {
    final handle = tester.ensureSemantics();
    await open(tester, 'select 1');
    final said = find.semantics.byLabel('a.sql. Escape and then Tab leaves it');
    expect(said, findsOne);
    expect(said.evaluate().single.value, 'select 1');
    await end(tester);
    handle.dispose();
  });

  testWidgets('5,000 lines are typed into without a delay', (tester) async {
    final code = await open(tester, [for (int i = 0; i < 5000; i++) 'select a_$i, sum(b) as "c" from t_$i where x > $i -- line'].join('\n'), size: const Size(1200, 900));
    code.selection = CodeLineSelection.collapsed(index: 2500, offset: 9);
    await tester.pump();
    final times = <int>[];
    for (int i = 0; i < 200; i++) {
      final line = code.lines[2500].text, watch = Stopwatch()..start();
      tester.testTextInput.updateEditingValue(TextEditingValue(text: '${line.substring(0, 9 + i)}x${line.substring(9 + i)}', selection: TextSelection.collapsed(offset: 10 + i)));
      await tester.pump();
      times.add(watch.elapsedMicroseconds);
    }
    expect(code.lines[2500].text, contains('x' * 200));
    times.sort();
    // A short text takes the same time here, so this is almost all the test itself. The app is several times faster.
    expect(times[100], lessThan(33000), reason: 'microseconds for one letter');
    await end(tester);
  });
}
