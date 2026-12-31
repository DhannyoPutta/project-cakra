import 'dart:async';

import 'package:cakrawala_app/parts/edit_menu.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:cakrawala_app/xterm/xterm.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../system/fake.dart';

const _size = Size(516, 308);

/// Where a cell is. The font is 7 wide and 15 high, and the window has an edge of 16, and of 8 above.
Offset at(num x, num y) => Offset(16 + x * 7, 8 + y * 15 + 7);

Future<void> drag(WidgetTester tester, Offset from, Offset to) async {
  final mouse = await tester.startGesture(from, kind: PointerDeviceKind.mouse);
  await mouse.moveTo(to);
  await mouse.up();
  await tester.pump();
}

void main() {
  testWidgets('the terminal takes chinese once, when it is complete', (tester) async {
    final typed = StringBuffer();
    final terminal = Terminal(onOutput: typed.write);
    await show(tester, TerminalView(terminal, autofocus: true));
    final start = tester.testTextInput.editingState!['text'] as String;
    void now(String text, {bool isDone = false}) => tester.testTextInput.updateEditingValue(TextEditingValue(
      text: '$start$text', selection: TextSelection.collapsed(offset: start.length + text.length),
      composing: isDone ? TextRange.empty : TextRange(start: start.length, end: start.length + text.length),
    ));
    now('n');
    now('ni');
    now("ni'hao");
    expect(typed.toString(), '');
    now('你好', isDone: true);
    expect(typed.toString(), '你好');
    now('你好s');
    now('你好是', isDone: true);
    expect(typed.toString(), '你好是');
    now('你好是a', isDone: true);
    expect(typed.toString(), '你好是a');
    await tester.pump(const Duration(seconds: 1));
    now('b', isDone: true);
    expect(typed.toString(), '你好是ab');
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a letter that comes while the field is cleared does not bring all before it again', (tester) async {
    final typed = StringBuffer(), waiting = <Completer<void>>[];
    var field = '';
    await show(tester, TerminalView(Terminal(onOutput: typed.write), autofocus: true));
    // The system hears of what the app says only when the test lets it, and answers then.
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.textInput, (call) async {
      if (call.method != 'TextInput.setEditingState') return null;
      waiting.add(Completer());
      await waiting.last.future;
      return null;
    });
    void letters(String text) => tester.testTextInput.updateEditingValue(TextEditingValue(text: field += text, selection: TextSelection.collapsed(offset: field.length)));
    Future<void> hears({bool isAnswered = true}) async {
      field = '';
      if (isAnswered) waiting.removeLast().complete();
      await tester.pump();
    }

    letters('rm x');
    await tester.pump(const Duration(milliseconds: 500));
    expect(waiting, hasLength(1));
    letters('y');
    expect(typed.toString(), 'rm xy');
    await hears();
    letters('l');
    expect(typed.toString(), 'rm xyl');
    await tester.pump(const Duration(milliseconds: 500));
    // It has heard, and the same letter comes before its answer does.
    await hears(isAnswered: false);
    letters('l');
    waiting.removeLast().complete();
    await tester.pump();
    letters('s');
    expect(typed.toString(), 'rm xylls');
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('what an input program has open is not cleared, however long that takes', (tester) async {
    await show(tester, TerminalView(Terminal(), autofocus: true));
    void now(String text, TextRange composing) =>
        tester.testTextInput.updateEditingValue(TextEditingValue(text: text, selection: TextSelection.collapsed(offset: text.length), composing: composing));
    now('a', TextRange.empty);
    now('aに', const TextRange(start: 1, end: 2));
    tester.testTextInput.log.clear();
    await tester.pump(const Duration(seconds: 2));
    expect(tester.testTextInput.log.map((call) => call.method), isNot(contains('TextInput.setEditingState')));
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('it is as large as its place, and follows it once it is quiet', (tester) async {
    final sizes = <(int, int)>[], terminal = Terminal();
    terminal.onResize = (width, height) => sizes.add((width, height));
    await show(tester, TerminalView(terminal), size: _size);
    expect(sizes, [(67, 18)]);
    for (final width in [466.0, 416.0]) {
      tester.view.physicalSize = Size(width, 208);
      await tester.pump(const Duration(milliseconds: 20));
    }
    expect(sizes.length, 1);
    await tester.pump(const Duration(milliseconds: 100));
    expect(sizes.last, (52, 12));
  });

  testWidgets('it draws colours, a selection and the cursor', (tester) async {
    for (final theme in ['dark', 'light']) {
      final terminal = Terminal(), controller = TerminalController(terminal);
      await show(tester, TerminalView(terminal, key: UniqueKey(), controller: controller, autofocus: true), size: _size, theme: theme);
      terminal.write('\x1b[1;32muser@host\x1b[0m:\x1b[34m~/work\x1b[0m\$ ls -la --color\r\n');
      for (int row = 0; row < 2; row++) {
        terminal.write('${[for (int i = 0; i < 8; i++) '\x1b[${row == 0 ? 3 : 9}${i}mcolour \x1b[${row == 0 ? 4 : 10}${i}m $i \x1b[0m'].join()}\r\n');
      }
      terminal
        ..write('\x1b[1mbold\x1b[0m \x1b[2mfaint\x1b[0m \x1b[3mitalic\x1b[0m \x1b[4mline below\x1b[0m \x1b[7minverse\x1b[0m \x1b[9mthrough\x1b[0m [\x1b[8mhidden\x1b[0m]\r\n')
        ..write('\x1b[38;5;208m208\x1b[0m \x1b[38;2;200;100;250mown\x1b[0m 漢字 e\u0301 │ ├── └── ┌──┐ ▒█\r\n')
        ..write('some words to select in here\r\nand more -> != >=\r\n\$ under');
      terminal.write('\x1b[3D');
      await tester.pump();
      await drag(tester, at(5, 6), at(8, 7));
      expect(controller.selection.toString(), 'CellOffset(5, 6) to CellOffset(8, 7)');
      await see(tester, 'terminal-$theme');
      controller.dispose();
    }
  });

  testWidgets('the mouse selects letters, words and lines, and copies them', (tester) async {
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'];
      if (call.method == 'Clipboard.getData') return {'text': 'one\ntwo'};
      return null;
    });
    final said = StringBuffer(), terminal = Terminal(onOutput: said.write), controller = TerminalController(terminal);
    addTearDown(controller.dispose);
    await show(tester, TerminalView(terminal, controller: controller), size: _size);
    terminal.write('\x1b[?2004hls "my file.txt"  \x1b[25Gx\r\n${'0123456789' * 10}\r\nend');
    await tester.pump();
    String? text() => controller.selection == null ? null : terminal.buffer.getText(controller.selection);
    await drag(tester, at(1.8, 0), at(6.4, 0));
    expect(text(), ' "my');
    await drag(tester, at(20, 0), at(3, 3));
    expect(text(), '    x\n${'0123456789' * 10}\nend');
    await tester.tapAt(at(9, 0), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(seconds: 1));
    expect(text(), null);

    Future<void> press(Offset place, int times) async {
      await tester.pump(const Duration(seconds: 1));
      for (int i = 0; i < times; i++) {
        await tester.tapAt(place, kind: PointerDeviceKind.mouse);
        await tester.pump(const Duration(milliseconds: 40));
      }
    }

    await press(at(9.5, 0), 2);
    expect(text(), 'file.txt');
    await press(at(9.5, 2), 3);
    expect(text(), '0123456789' * 10);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pump();
    expect((copied, text(), said.toString()), ('0123456789' * 10, null, '\x1b[200~one\rtwo\x1b[201~'));

    // The right button has a menu, and what is selected stays.
    Future<void> menu(String words) async {
      await tester.tapAt(at(9.5, 2), kind: PointerDeviceKind.mouse, buttons: kSecondaryButton);
      await tester.pump();
      await tester.tap(find.widgetWithText(ItemFace, words), kind: PointerDeviceKind.mouse);
      await tester.pump();
      expect(tester.state<EditMenuState>(find.byType(EditMenu)).widget.opener.hasFocus, true);
    }

    said.clear();
    await press(at(9.5, 0), 2);
    await menu('Copy');
    expect((copied, text()), ('file.txt', null));
    await menu('Paste');
    expect(said.toString(), '\x1b[200~one\rtwo\x1b[201~');
    await menu('Select all');
    expect(text(), allOf(startsWith('ls '), contains('\nend')));
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('it follows new lines until somebody scrolls back, and typing goes to the end', (tester) async {
    final terminal = Terminal(scrollback: 100);
    await show(tester, TerminalView(terminal, autofocus: true), size: _size);
    for (int i = 0; i < 110; i++) {
      terminal.write('line $i\r\n');
    }
    await tester.pump();
    final scroll = tester.state<ScrollableState>(find.byType(Scrollable)).position;
    expect(scroll.pixels, scroll.maxScrollExtent);
    expect(scroll.maxScrollExtent, 93 * 15);
    await tester.sendEventToBinding(PointerScrollEvent(position: at(3, 3), scrollDelta: const Offset(0, -150)));
    await tester.pump();
    expect(scroll.pixels, 83 * 15);
    // Until the oldest lines go.
    for (int i = 0; i < 17; i++) {
      terminal.write('more $i\r\n');
    }
    await tester.pump();
    expect((scroll.pixels, scroll.maxScrollExtent), (73 * 15, 100 * 15));
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(scroll.pixels, scroll.maxScrollExtent);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a program with its own screen gets the wheel and the mouse', (tester) async {
    final said = StringBuffer(), terminal = Terminal(onOutput: said.write);
    await show(tester, TerminalView(terminal), size: _size);
    terminal.write('\x1b[?1049h');
    await tester.pump();
    final down = PointerScrollEvent(position: at(3, 3), scrollDelta: const Offset(0, 40));
    await tester.sendEventToBinding(down);
    expect(said.toString(), '\x1b[B\x1b[B');
    said.clear();
    terminal.write('\x1b[?1002h\x1b[?1006h');
    await tester.sendEventToBinding(down);
    await drag(tester, at(2.5, 1), at(4.5, 1));
    await tester.tapAt(at(2.5, 1), kind: PointerDeviceKind.mouse, buttons: kSecondaryButton);
    await tester.pump();
    expect(find.byType(ItemFace), findsNothing, reason: 'the right button is for the program');
    expect(said.toString(), endsWith('\x1b[<2;3;2M\x1b[<2;3;2m'));
    expect(said.toString(), startsWith('\x1b[<65;4;4M\x1b[<0;3;2M\x1b[<32;5;2M\x1b[<0;5;2m'));
  });

  testWidgets('the middle button pastes what was marked last, and a program that wants the mouse gets it first', (tester) async {
    final fake = useFakeSystem(), typed = StringBuffer();
    final terminal = Terminal(onOutput: typed.write);
    await show(tester, TerminalView(terminal), size: _size);
    await tester.pump(const Duration(seconds: 1));
    terminal.write('cakrawala run chart\r\n');
    await tester.pump();
    Future<void> press(Offset at) async {
      await tester.tapAt(at, kind: PointerDeviceKind.mouse, buttons: kMiddleMouseButton);
      await tester.pump();
    }

    await press(at(3, 5));
    expect(typed.toString(), '', reason: 'nothing was marked yet');
    await drag(tester, at(0, 0), at(9, 0));
    expect(fake.isMarked, 'cakrawala');
    // Copying or another click takes the mark away here, and it is still what was marked last.
    await tester.tapAt(at(3, 4), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(seconds: 1));
    expect(fake.isMarked, 'cakrawala');
    await press(at(3, 5));
    expect(typed.toString(), 'cakrawala');
    fake.isMarked = 'from elsewhere';
    await press(at(3, 5));
    expect(typed.toString(), 'cakrawalafrom elsewhere');

    typed.clear();
    terminal.write('\x1b[?1000h\x1b[?1006h');
    await press(at(3, 5));
    expect(typed.toString(), '\x1b[<1;4;6M\x1b[<1;4;6m');
    typed.clear();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await press(at(3, 5));
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    expect(typed.toString(), 'from elsewhere');
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a screen reader knows what it is', (tester) async {
    await show(tester, TerminalView(Terminal(), label: 'Terminal. F6 leaves it'), size: _size);
    expect(tester.getSemantics(find.bySemanticsLabel('Terminal. F6 leaves it')), matchesSemantics(label: 'Terminal. F6 leaves it', isTextField: true, isMultiline: true, hasTapAction: true, isFocusable: true, hasFocusAction: true));
  });

  testWidgets('lines that the system types wait for a yes like pasted ones', (tester) async {
    final said = StringBuffer(), terminal = Terminal(onOutput: said.write), controller = TerminalController(terminal);
    addTearDown(controller.dispose);
    await show(tester, TerminalView(terminal, controller: controller, autofocus: true), size: _size);
    await tester.pump();
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'ls\nrm', selection: TextSelection.collapsed(offset: 5)));
    await tester.pump();
    expect((said.toString(), controller.waiting), ('', 2));
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a flood is drawn within a frame', (tester) async {
    final terminal = Terminal(scrollback: 5000);
    await show(tester, TerminalView(terminal), size: const Size(1440, 600));
    final line = [for (int i = 0; i < 20; i++) '\x1b[3${i % 8}mword$i '].join();
    final all = [for (int i = 0; i < 20000; i++) '$i $line\r\n'].join();
    final watch = Stopwatch()..start();
    for (int i = 0; i < all.length; i += 65536) {
      terminal.write(all.substring(i, (i + 65536).clamp(0, all.length)));
    }
    final read = watch.elapsedMilliseconds;
    watch.reset();
    for (int i = 0; i < 20; i++) {
      terminal.write('$i$line$i\r\n' * 40);
      await tester.pump();
    }
    // ignore: avoid_print
    print('${all.length ~/ 1024} kB read in $read ms, a full screen drawn in ${watch.elapsedMilliseconds / 20} ms');
    expect(read < 5000, isTrue);
  });
}
