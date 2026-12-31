// The terminal in its tab, with a shell that is made up.

import 'dart:async';
import 'dart:math';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/message.dart';
import 'package:cakrawala_app/terminal/shell_screen.dart';
import 'package:cakrawala_app/terminal/terminal.dart';
import 'package:cakrawala_app/xterm/terminal_view.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';
import '../see.dart';
import '../system/fake.dart';

/// Remembers all that was said and typed.
class Shells {
  Shells(this.tester) {
    addTearDown(() => screen.dispose());
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'];
      return call.method == 'Clipboard.getData' ? {'text': copied} : null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
  }

  final WidgetTester tester;
  late final MadeUp door = MadeUp((asked) {
    if (refusal != null && asked.path == '/terminal/keys') throw Refusal('trouble', refusal!);
    return asked.path == '/terminal' ? {'shell': shell} : null;
  });
  late final server = Server(door, 1, ears: (at, spot, signal) {
    final line = StreamController<Json>();
    unawaited(signal.over.then((_) => line.close()));
    lines.add((spot: spot, line: line));
    return line.stream;
  });
  late final screen = ShellScreen(server);
  final lines = <({Json? spot, StreamController<Json> line})>[];
  int shell = 1, from = 0;
  String? refusal, copied;

  void say(String text, {bool isStart = false, bool isPast = false, bool isOver = false}) =>
      lines.last.line.add({'shell': shell, 'from': from += text.length, 'text': text, 'is_start': isStart, 'is_past': isPast, 'is_over': isOver});

  String get typed => [for (final one in door.asked) if (one.path == '/terminal/keys') (one.body! as Json)['text']].join();
  List<Object?> get sizes => [for (final one in door.asked) if (one.path == '/terminal/size') one.body];
  String get text => screen.terminal.buffer.getText();
}

Future<Shells> start(WidgetTester tester, {String theme = 'dark', VoidCallback? onLeave}) async {
  final shells = Shells(tester);
  await show(tester, Terminal(shell: shells.screen, onLeave: onLeave ?? () {}), size: const Size(760, 340), theme: theme);
  await tester.pump();
  return shells;
}

/// On a slow computer, what the shell said can need more than one frame.
Future<void> hear(Shells shells) async {
  await shells.tester.pump();
  while (shells.screen.isBehind) {
    await shells.tester.pump();
  }
}

/// Lets the shell listen no more, so that no timer is left.
Future<void> end(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 2));
}

void main() {
  testWidgets('it is off until the user switches it on in the settings', (tester) async {
    var count = 0;
    await show(tester, Terminal(shell: null, onLeave: () {}, onSettings: () => count++), size: const Size(760, 340));
    expect(find.textContaining('You can switch it on in the settings.', findRichText: true), findsOneWidget);
    await tester.tap(find.text('Open the settings'));
    expect(count, 1);
    await see(tester, 'terminal_off');
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('the shell starts with the size of its place and says something ($theme)', (tester) async {
      final shells = await start(tester, theme: theme);
      final asked = shells.door.asked.single;
      expect(asked.path, '/terminal');
      expect((asked.body! as Json)['columns'], greaterThan(80));
      expect((asked.body! as Json)['rows'], greaterThan(15));
      shells.say('\x1b[32mme@here\x1b[0m:\x1b[34m~/cafe\x1b[0m\$ ls\r\n\x1b[1mdata\x1b[0m  cakrawala.toml  \x1b[31mred\x1b[0m\r\n', isStart: true);
      await hear(shells);
      expect(shells.text, contains('data  cakrawala.toml  red'));
      await tester.pump();
      await see(tester, 'terminal_$theme');
      await end(tester);
    });
  }

  testWidgets('a letter that comes in two pieces is whole', (tester) async {
    final shells = await start(tester);
    shells.say('caf\xc3');
    shells.say('\xa9 \xf0\x9f');
    shells.say('\x98\x80.');
    await hear(shells);
    expect(shells.text, contains('café 😀.'));
    await end(tester);
  });

  testWidgets('what is typed goes to the shell', (tester) async {
    final shells = await start(tester);
    shells.say(r'$ ');
    shells.screen.takesFocus = true;
    await hear(shells);
    await tester.pump();
    expect(shells.screen.focus.hasFocus, isTrue);
    tester.testTextInput.enterText('ls');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(shells.typed, endsWith('\r'));
    await end(tester);
  });

  testWidgets('it goes on where it was after something else showed, and gets the keyboard back', (tester) async {
    final shells = await start(tester);
    shells.say('one\r\n', isStart: true);
    await hear(shells);
    shells.screen.focus.requestFocus();
    await tester.pump();
    final wasSpot = shells.lines.single.spot;
    await show(tester, const Text('Code'), size: const Size(760, 340));
    await tester.pump(const Duration(seconds: 2));
    expect(shells.lines.single.line.isClosed, isTrue);
    await show(tester, Terminal(shell: shells.screen, onLeave: () {}), size: const Size(760, 340));
    await tester.pump();
    await tester.pump();
    expect(wasSpot, isNull);
    expect(shells.lines.last.spot, {'shell': 1, 'from': 5});
    expect(shells.door.paths.where((path) => path == '/terminal'), hasLength(1));
    expect(shells.sizes, hasLength(1));
    expect(shells.screen.focus.hasFocus, isTrue);
    shells.say('two\r\n');
    await hear(shells);
    expect(shells.text, contains('one\ntwo'));
    await end(tester);
  });

  testWidgets('the keyboard stays where it is if nobody opened the terminal', (tester) async {
    final shells = await start(tester);
    expect(shells.screen.focus.hasFocus, isFalse);
    // Somebody goes through the tabs with the keyboard.
    await tester.sendKeyDownEvent(LogicalKeyboardKey.home);
    shells.screen.takesFocus = true;
    await hear(shells);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.home);
    await tester.pump();
    expect(shells.screen.focus.hasFocus, isFalse);
    await end(tester);
  });

  testWidgets('F6 leaves it', (tester) async {
    int times = 0;
    final shells = await start(tester, onLeave: () => times += 1);
    shells.screen.takesFocus = true;
    await hear(shells);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.f6);
    expect(times, 1);
    expect(shells.typed, isEmpty);
    await end(tester);
  });

  testWidgets('a program that asks gets one answer, and only at once', (tester) async {
    final shells = await start(tester);
    shells.say('\x1b[6n');
    await hear(shells);
    expect(shells.typed, '\x1b[1;1R');
    shells.say('\x1b[6n', isPast: true);
    await hear(shells);
    expect(shells.typed, '\x1b[1;1R');
    await end(tester);
  });

  testWidgets('Ctrl-C copies what is chosen, and the next one stops the program', (tester) async {
    final shells = await start(tester);
    shells.say('choose\r\n');
    shells.screen.takesFocus = true;
    await hear(shells);
    await tester.pump();
    final mouse = await tester.startGesture(const Offset(33, 24), kind: PointerDeviceKind.mouse);
    await mouse.moveBy(const Offset(200, 0));
    await mouse.up();
    await tester.pump(const Duration(seconds: 1));
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
    await tester.pump();
    expect(shells.copied, 'choose');
    expect(shells.typed, isEmpty);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
    await tester.pump();
    expect(shells.typed, '\x03');
    await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pump();
    expect(shells.typed, '\x03choose');
    await end(tester);
  }, variant: const TargetPlatformVariant({TargetPlatform.linux, TargetPlatform.windows}));

  for (final theme in ['dark', 'light']) {
    testWidgets('lines that would run at once are only pasted after a yes ($theme)', (tester) async {
      final shells = await start(tester, theme: theme)..copied = 'cd data\nls\nrm old.csv\n'..say(r'$ ');
      shells.screen.takesFocus = true;
      await hear(shells);
      await tester.pump();
      Finder button(String words) => find.widgetWithText(Button, words);
      Future<void> key(LogicalKeyboardKey key) async {
        await tester.sendKeyEvent(key);
        await tester.pump();
      }
      Future<void> paste() async {
        await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        await tester.pump();
        await tester.pump(const Duration(seconds: 1));
      }

      await paste();
      expect((shells.typed, button('Paste').evaluate().length), ('', 1));
      expect(find.text('Paste 3 lines?'), findsOneWidget);
      expect(find.text('Each line runs at once in this shell.'), findsOneWidget);
      await see(tester, 'terminal_paste_$theme');
      // Enter alone is no yes, and Escape is a no.
      await key(LogicalKeyboardKey.enter);
      await key(LogicalKeyboardKey.escape);
      await tester.pump();
      expect((shells.typed, button('Paste').evaluate().length, shells.screen.focus.hasFocus), ('', 0, true));
      // The safe one comes first.
      await paste();
      await key(LogicalKeyboardKey.tab);
      await key(LogicalKeyboardKey.enter);
      await tester.pump();
      expect((shells.typed, button('Paste').evaluate().length), ('', 0));
      await paste();
      await key(LogicalKeyboardKey.tab);
      await key(LogicalKeyboardKey.tab);
      await key(LogicalKeyboardKey.enter);
      await tester.pump();
      expect((shells.typed, button('Paste').evaluate().length, shells.screen.focus.hasFocus), ('cd data\rls\rrm old.csv\r', 0, true));
      // The middle button asks the same.
      useFakeSystem().isMarked = 'ls -l\nrm new.csv\n';
      await tester.tapAt(tester.getCenter(find.byType(TerminalView)), kind: PointerDeviceKind.mouse, buttons: kMiddleMouseButton);
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      expect((shells.typed, find.text('Paste 2 lines?').evaluate().length), ('cd data\rls\rrm old.csv\r', 1));
      await key(LogicalKeyboardKey.escape);
      await tester.pump();
      expect((shells.typed, button('Paste').evaluate().length), ('cd data\rls\rrm old.csv\r', 0));
      // A shell that is told where pasted text ends needs no question.
      shells.say('\x1b[?2004h');
      await hear(shells);
      await paste();
      expect(shells.typed, endsWith('\x1b[200~cd data\rls\rrm old.csv\r\x1b[201~'));
      // Nor does it wait where nobody sees it.
      shells.say('\x1b[?2004l');
      await hear(shells);
      shells.copied = 'ls\n';
      await paste();
      expect(find.text('It runs at once in this shell.'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      expect(shells.screen.chosen.waiting, 0);
      await end(tester);
    }, variant: const TargetPlatformVariant({TargetPlatform.linux}));
  }

  testWidgets('a small file with much work in it does not stop the window', (tester) async {
    final shells = await start(tester);
    shells.say('${'a\x1b[65535b' * 14000}\r\nlast', isPast: true);
    int frames = 0;
    final watch = Stopwatch();
    int longest = 0;
    while (!shells.text.contains('last') && frames < 5000) {
      watch..reset()..start();
      await tester.pump(const Duration(milliseconds: 16));
      longest = max(longest, watch.elapsedMilliseconds);
      frames++;
    }
    expect((shells.text.contains('last'), frames > 3), (true, true));
    expect(longest, lessThan(500));
    // Somebody goes away and comes back meanwhile. What comes then stands behind it, and a new start does not wait for it.
    Future<void> again() async {
      await tester.pumpWidget(const SizedBox());
      await show(tester, Terminal(shell: shells.screen, onLeave: () {}), size: const Size(760, 340));
      await tester.pump();
    }

    shells.say('${'b\x1b[65535b' * 7000}\r\nlater', isPast: true);
    await tester.pump();
    await again();
    expect(shells.text.contains('later'), false);
    shells.say(' and end');
    for (int i = 0; i < 5000 && !shells.text.contains('end'); i++) {
      await tester.pump(const Duration(milliseconds: 16));
    }
    expect(shells.text.trim(), endsWith('later and end'));
    shells.say('${'c\x1b[65535b' * 7000}\r\nlater', isPast: true);
    await tester.pump();
    await again();
    shells.say('new', isStart: true);
    await tester.pump();
    await tester.pump();
    await tester.pump();
    expect(shells.text.trim(), 'new');
    await end(tester);
  });

  testWidgets('a problem goes away with the next key that arrives', (tester) async {
    final shells = await start(tester);
    shells.say(r'$ ');
    shells.refusal = 'This shell has ended';
    shells.screen.terminal.textInput('x');
    await tester.pump();
    await tester.pump();
    expect(find.descendant(of: find.byType(Message), matching: find.text('This shell has ended')), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 100));
    await tester.pump();
    await see(tester, 'terminal_problem');
    shells.refusal = null;
    shells.screen.terminal.textInput('y');
    await tester.pump();
    await tester.pump();
    expect(find.byType(Message), findsNothing);
    await end(tester);
  });

  testWidgets('nobody listens in a hidden window', (tester) async {
    final shells = await start(tester);
    shells.say('here\r\n');
    await hear(shells);
    void turn(AppLifecycleState state) => tester.binding.handleAppLifecycleStateChanged(state);
    turn(AppLifecycleState.inactive);
    turn(AppLifecycleState.hidden);
    await tester.pump(const Duration(seconds: 2));
    expect(shells.lines.single.line.isClosed, isTrue);
    turn(AppLifecycleState.inactive);
    turn(AppLifecycleState.resumed);
    await tester.pump();
    expect(shells.lines, hasLength(2));
    expect(shells.lines.last.spot, {'shell': 1, 'from': 6});
    await end(tester);
  });

  testWidgets('programs know the size, also after its place changed', (tester) async {
    final shells = await start(tester);
    final before = shells.screen.terminal.viewWidth;
    tester.view.physicalSize = const Size(500, 500);
    await tester.pump();
    expect(shells.sizes, isEmpty);
    await tester.pump(const Duration(milliseconds: 100));
    expect(shells.sizes, [{'shell': 1, 'columns': shells.screen.terminal.viewWidth, 'rows': shells.screen.terminal.viewHeight}]);
    expect(shells.screen.terminal.viewWidth, lessThan(before));
    await end(tester);
  });

  testWidgets('after exit, Enter starts a new shell', (tester) async {
    final shells = await start(tester);
    shells.say('exit\r\n', isStart: true, isOver: true);
    await hear(shells);
    expect(shells.text, contains('The shell has ended. Press Enter to start a new one.'));
    shells.screen.terminal.textInput('a');
    await tester.pump();
    expect(shells.typed, isEmpty);
    shells.shell = 2;
    shells.screen.terminal.textInput('\r');
    await tester.pump();
    expect(shells.door.paths.where((path) => path == '/terminal'), hasLength(2));
    shells.from = 0;
    shells.say(r'new$ ', isStart: true);
    await hear(shells);
    expect(shells.text, isNot(contains('ended')));
    shells.screen.terminal.textInput('b');
    await tester.pump();
    expect((shells.door.asked.last.body! as Json), {'shell': 2, 'text': 'b'});
    await end(tester);
  });

  testWidgets('it tries again when the line breaks, and says why it cannot', (tester) async {
    final shells = await start(tester);
    shells.say('one ');
    await hear(shells);
    shells.lines.last.line.addError(const Refusal('trouble', 'Cakrawala does not answer'));
    await tester.pump();
    await tester.pump();
    expect(find.text('Cakrawala does not answer'), findsOneWidget);
    unawaited(shells.lines.last.line.close());
    await tester.pump(const Duration(seconds: 1));
    await tester.pump();
    await tester.pump();
    expect(shells.lines, hasLength(2));
    expect(shells.lines.last.spot, {'shell': 1, 'from': 4});
    expect(find.byType(Message), findsNothing);
    await end(tester);
  });

  testWidgets('a screen reader hears what it is and how to leave', (tester) async {
    final handle = tester.ensureSemantics();
    await start(tester);
    expect(find.semantics.byLabel('Terminal. F6 leaves it'), findsOne);
    await end(tester);
    handle.dispose();
  });
}
