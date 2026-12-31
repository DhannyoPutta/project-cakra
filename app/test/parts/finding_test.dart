// Looking for words in an area, with Ctrl and F.

import 'package:cakrawala_app/editor/editor.dart';
import 'package:cakrawala_app/parts/finding.dart';
import 'package:cakrawala_app/parts/scrolled.dart';
import 'package:cakrawala_app/parts/typing.dart';
import 'package:cakrawala_app/story/editor.dart';
import 'package:cakrawala_app/xterm/xterm.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

const _size = Size(460, 420);
final _field = find.descendant(of: find.byType(Typing), matching: find.byType(EditableText));

Future<void> _ask(WidgetTester tester, {bool shift = false}) async {
  final own = debugDefaultTargetPlatformOverride == TargetPlatform.macOS ? LogicalKeyboardKey.metaLeft : LogicalKeyboardKey.controlLeft;
  await tester.sendKeyDownEvent(own);
  if (shift) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
  await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
  if (shift) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
  await tester.sendKeyUpEvent(own);
  await tester.pump();
  await tester.pump();
}

Future<void> _look(WidgetTester tester, String words) async {
  await tester.enterText(_field, words);
  await tester.pump();
  await tester.pump();
}

Future<void> _key(WidgetTester tester, LogicalKeyboardKey key, {bool shift = false}) async {
  if (shift) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
  await tester.sendKeyEvent(key);
  if (shift) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
  await tester.pump();
}

const _code = 'import polars as pl\n\n\ndef run(cups):\n    cups = cups * 2\n    return Cups\n';

void main() {
  test('places are found with large and small letters, and signs mean nothing special', () {
    expect(placesOf('Cups, cups and CUPS', 'cups'), [(from: 0, to: 4), (from: 6, to: 10), (from: 15, to: 19)]);
    expect(placesOf('a.b axb', 'a.b'), [(from: 0, to: 3)]);
    expect(placesOf('f(x) + f(y)', 'f('), hasLength(2));
    // One letter that would be two in small letters does not move the others.
    expect(placesOf('İ cups', 'cups'), [(from: 2, to: 6)]);
    expect(placesOf('cups', ''), isEmpty);
    expect(placesOf('a' * 50000, 'a'), hasLength(mostPlaces));
  });

  testWidgets('in the code it begins at the cursor, goes round, and leaves the cursor on the word', (tester) async {
    final code = CodeLineEditingController.fromText(_code, file: 'chart.py');
    addTearDown(code.dispose);
    await show(tester, Finding(isOver: true, child: CodeEditor(controller: code, autofocus: true)), size: _size);
    await tester.pump();
    code.moveTo(const CodeLinePosition(index: 4, offset: 6));
    await tester.pump();
    await _ask(tester);
    await _look(tester, 'cups');
    expect(find.text('3 of 4'), findsOneWidget);
    // Nothing moves until somebody goes there.
    expect(code.selection.extent, const CodeLinePosition(index: 4, offset: 6));
    await see(tester, 'find in code');
    await _key(tester, LogicalKeyboardKey.enter);
    expect(find.text('4 of 4'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.enter);
    expect(find.text('1 of 4'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.enter, shift: true);
    expect(find.text('4 of 4'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.escape);
    expect(_field, findsNothing);
    expect(code.selectedText, 'Cups');
    expect(code.places, isEmpty);
    // The keyboard is in the code again.
    await tester.sendKeyEvent(LogicalKeyboardKey.delete);
    expect(code.text, contains('return \n'));
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('what is marked is looked for at once, and what is typed since is found', (tester) async {
    final code = CodeLineEditingController.fromText(_code, file: 'chart.py');
    addTearDown(code.dispose);
    await show(tester, Finding(child: CodeEditor(controller: code, autofocus: true)), size: _size);
    code.select(const CodeLineSelection(base: CodeLinePosition(index: 0, offset: 7), extent: CodeLinePosition(index: 0, offset: 13)));
    await tester.pump();
    await _ask(tester);
    expect(find.text('1 of 1'), findsOneWidget);
    expect(tester.widget<EditableText>(_field).controller.text, 'polars');
    code.replace(const CodeLinePosition(index: 1, offset: 0), const CodeLinePosition(index: 1, offset: 0), '# polars again');
    final cursor = code.selection;
    await tester.pump();
    await tester.pump();
    expect(find.text('1 of 2'), findsOneWidget);
    await _look(tester, 'polar bears');
    expect(find.text('None'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.enter);
    // The cursor stays if there is no such place.
    await _key(tester, LogicalKeyboardKey.escape);
    expect(code.selection, cursor);
  });

  testWidgets('the code goes to a place at the far right, and back to where its lines begin', (tester) async {
    final code = CodeLineEditingController.fromText('distance = near\nmany = [${'1, ' * 60}far]\n', file: 'chart.py');
    addTearDown(code.dispose);
    await show(tester, Finding(isOver: true, child: CodeEditor(controller: code, autofocus: true)), size: _size);
    await tester.pump();
    double across() => tester.stateList<ScrollableState>(find.descendant(of: find.byType(CodeEditor), matching: find.byType(Scrollable)))
        .firstWhere((one) => one.axisDirection == AxisDirection.right).position.pixels;
    await _ask(tester);
    await _look(tester, 'far');
    expect(across(), greaterThan(500));
    await _look(tester, 'near');
    expect(across(), 0);
  });

  testWidgets('a place far below in what a program printed is scrolled to', (tester) async {
    final lines = [for (var i = 1; i <= 5000; i++) i == 4321 ? 'here is the needle' : 'line $i ${'word ' * (i % 40)}'].join('\n');
    await show(tester, Finding(child: Scrolled(isText: true, slivers: [const SliverToBoxAdapter(child: Printed('a needle above')), PrintedLong(lines)])), size: _size);
    await tester.tapAt(const Offset(200, 200), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(seconds: 1));
    await _ask(tester);
    await _look(tester, 'needle');
    expect(find.text('1 of 2'), findsOneWidget);
    expect(find.text('a needle above'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.enter);
    for (var i = 0; i < 45; i++) {
      await tester.pump(const Duration(milliseconds: 16));
    }
    expect(find.text('2 of 2'), findsOneWidget);
    final words = tester.renderObjectList<RenderPlaces>(find.byWidgetPredicate((one) => '${one.runtimeType}' == '_Places')).map((one) {
      final box = one.rectOf((from: 0, to: 1));
      return box == null ? null : one;
    }).nonNulls.last;
    expect(words.attached, isTrue);
    final part = find.textContaining('here is the needle'), text = tester.renderObject<RenderParagraph>(find.descendant(of: part, matching: find.byType(RichText)).first);
    final from = text.text.toPlainText().indexOf('needle'), box = text.getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: from + 6)).first.toRect();
    expect((Offset.zero & _size).contains(text.localToGlobal(box.center)), isTrue);
    // It is not below the field either.
    expect(text.localToGlobal(box.topLeft).dy, greaterThan(40));
    await see(tester, 'find in output');
    await _key(tester, LogicalKeyboardKey.enter);
    for (var i = 0; i < 45; i++) {
      await tester.pump(const Duration(milliseconds: 16));
    }
    expect(find.text('a needle above').hitTestable(), findsOneWidget);
  });

  testWidgets('the terminal finds what came last first, also over the end of a line, and Ctrl-F alone is for the shell', (tester) async {
    final typed = StringBuffer(), terminal = Terminal(onOutput: typed.write);
    await show(tester, Finding(isOver: true, child: TerminalView(terminal, autofocus: true)), size: _size);
    await tester.pump();
    final wide = terminal.viewWidth;
    terminal.write('cups 茶 one\r\n${'x' * (wide - 2)}cups\r\n${'more\r\n' * 60}the cups\r\n');
    await tester.pump();
    if (debugDefaultTargetPlatformOverride != TargetPlatform.macOS) {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      expect(typed.toString(), '\x06');
      await tester.pump();
      expect(find.text('None'), findsNothing);
    }
    await _ask(tester, shift: debugDefaultTargetPlatformOverride != TargetPlatform.macOS);
    await _look(tester, 'cups');
    expect(find.text('3 of 3'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.enter, shift: true);
    expect(find.text('2 of 3'), findsOneWidget);
    await see(tester, 'find in terminal');
    await _look(tester, '茶 ONE');
    expect(find.text('1 of 1'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.escape);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    expect(typed.toString(), endsWith('\r'));
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('without anything to look through, the key is for others', (tester) async {
    await show(tester, const Finding(child: Focus(autofocus: true, child: Text('cups'))), size: _size);
    await tester.pump();
    await _ask(tester);
    expect(_field, findsNothing);
  });

  testWidgets('while nothing with words has the keyboard, it opens where somebody was last', (tester) async {
    final code = CodeLineEditingController.fromText(_code, file: 'chart.py');
    addTearDown(code.dispose);
    KeyEventResult late(KeyEvent event) => Finding.onKey(event) ? KeyEventResult.handled : KeyEventResult.ignored;
    FocusManager.instance.addLateKeyEventHandler(late);
    addTearDown(() => FocusManager.instance.removeLateKeyEventHandler(late));
    final other = FocusNode();
    addTearDown(other.dispose);
    await show(tester, Column(children: [
      Focus(focusNode: other, child: const SizedBox(height: 40)),
      const Expanded(child: Finding(child: Scrolled(slivers: [SliverToBoxAdapter(child: Printed('milk'))]))),
      Expanded(child: Finding(child: CodeEditor(controller: code))),
    ]), size: _size);
    await tester.tapAt(const Offset(200, 300), kind: PointerDeviceKind.mouse);
    await tester.pump();
    other.requestFocus();
    await tester.pump();
    await _ask(tester);
    await _look(tester, 'cups');
    expect(find.textContaining(' of 4'), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.escape);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('words are found in a story, but not in the text of a chart', (tester) async {
    const text = 'Cups per day\n\nWe sell **cups** at noon.\n\nThe value is {forecast.cups}, and more cups.\n';
    await show(tester, Finding(child: StoryEditor(
      label: 'Story', text: text, names: '', isValue: (name) => name == 'forecast.cups', stand: (_, _, _, {required isBlock}) => const Text('42'), standsFor: 0,
      spansOf: (_, _) => null, onInsets: (_) {}, onOpen: (_) {}, writing: (onType: (_) {}, onSave: () {}, hint: '', onPaste: () async => false),
    )), size: const Size(500, 400));
    await tester.tapAt(const Offset(200, 300), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(seconds: 1));
    final story = tester.state<StoryEditorState>(find.byType(StoryEditor));
    await _ask(tester);
    await _look(tester, 'cups');
    expect(find.textContaining(' of 3'), findsOneWidget);
    for (var i = 0; i < 3 && find.text('2 of 3').evaluate().isEmpty; i++) {
      await _key(tester, LogicalKeyboardKey.enter);
    }
    await see(tester, 'find in story');
    await _key(tester, LogicalKeyboardKey.escape);
    expect(story.chosen, 'cups');
    expect(story.memory.chosen.start, text.indexOf('cups**'));
    await tester.pump(const Duration(seconds: 1));
  });
}
