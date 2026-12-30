import 'package:cakrawala_app/xterm/xterm.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// A small screen after these pieces, with a `+` where a line goes on from the one before.
Terminal after(List<String> pieces, {int width = 10, int height = 3, int scrollback = 5, StringBuffer? said}) {
  final terminal = Terminal(scrollback: scrollback, onOutput: said?.write)..resize(width, height);
  pieces.forEach(terminal.write);
  return terminal;
}

List<String> linesOf(Terminal terminal) => [
  for (int y = 0; y < terminal.buffer.height; y++) '${terminal.buffer.lines[y].isWrapped ? '+' : ''}${terminal.buffer.lines[y].getText()}',
];

(int, int) cursorOf(Terminal terminal) => (terminal.buffer.cursorX, terminal.buffer.cursorY);

void main() {
  test('long lines go on in the next one, and old ones are kept above', () {
    final terminal = after(['0123456789ab\r\nc\r\nd']);
    expect(linesOf(terminal), ['0123456789', '+ab', 'c', 'd']);
    expect(cursorOf(terminal), (1, 2));
    for (int i = 0; i < 20; i++) {
      terminal.write('\r\n$i');
    }
    expect(linesOf(terminal), [for (int i = 12; i < 20; i++) '$i']);
    // The screen is moved as a whole, so what a selection holds on to still knows its place.
    for (int y = 0; y < terminal.buffer.height; y++) {
      expect(terminal.buffer.lines[y].index, y);
    }
  });

  test('a command can end in another piece', () {
    expect(linesOf(after(['a\x1b', '[', '1', '0', 'Gb\x1b]0;a ti', 'tle\x1b', '\\c']))[0], 'a        b');
    expect(linesOf(after(['a\x1b]0;title\x07b\x1bP1;2q#0\x1b\\c\x1b_x\x1b\\d']))[0], 'abcd');
  });

  test('numbers that are left out', () {
    expect(cursorOf(after(['\x1b[;5H'])), (4, 0));
    expect(cursorOf(after(['\x1b[2H'])), (0, 1));
    expect(cursorOf(after(['\x1b[2;4H\x1b[H'])), (0, 0));
    expect(cursorOf(after(['\x1b[99;99H\x1b[A'])), (9, 1));
  });

  test('colours that end too early or come behind colons break nothing', () {
    int colourAfter(String text) => after([text]).cursor.foreground;
    final blue = colourAfter('\x1b[38;2;1;2;3m');
    expect(blue & 0xffffff, 0x010203);
    expect([colourAfter('\x1b[38:2:1:2:3m'), colourAfter('\x1b[38:2::1:2:3m')], [blue, blue]);
    expect(colourAfter('\x1b[38:5:7m'), colourAfter('\x1b[37m'));
    for (final early in ['\x1b[38m', '\x1b[38;2m', '\x1b[38;5m', '\x1b[48;2;1m']) {
      after([early]);
    }
    expect(after(['\x1b[1;2;4m\x1b[22m\x1b[4:0m']).cursor.attrs, 0);
    expect(after(['\x1b[>4;1m\x1b[?1m']).cursor.attrs, 0, reason: 'that is another command');
  });

  test('scrolling between margins and back', () {
    final terminal = after(['a\r\nb\r\nc\x1b[1;2r\x1b[2;1H\r\nd']);
    expect(linesOf(terminal), ['a', 'b', 'd', 'c']);
    terminal.write('\x1b[H\x1bM\x1bMe');
    expect(linesOf(terminal), ['a', 'e', '', 'c']);
    terminal.write('\x1b[r\x1b[H\r\n\n\n\nf');
    expect(linesOf(terminal).last, 'f', reason: 'lines that were moved can be moved again');
  });

  test('letters of two cells and marks on letters', () {
    expect(linesOf(after(['012345678漢b'])), ['012345678', '+漢b', '']);
    expect(linesOf(after(['漢\x1b[2Gx']))[0], ' x', reason: 'half a letter does not stay');
    expect(linesOf(after(['e\u0301x\u0301\u0302']))[0], 'e\u0301x\u0301\u0302');
    expect(cursorOf(after(['e\u0301'])), (1, 0));
  });

  test('another width joins lines and cuts them again', () {
    final terminal = after(['0123456789abcde\r\nx'], height: 4)..resize(20, 4);
    expect(linesOf(terminal), ['0123456789abcde', 'x', '', '']);
    expect(cursorOf(terminal), (1, 1));
    terminal.resize(5, 4);
    expect(linesOf(terminal), ['01234', '+56789', '+abcde', 'x']);
    expect(cursorOf(terminal), (1, 3));
  });

  test('a program with its own screen gives the old one back', () {
    final terminal = after(['a\x1b[?1049h\x1b[Hfull']);
    expect(linesOf(terminal), ['full', '', '']);
    expect(terminal.isUsingAltBuffer, isTrue);
    terminal.write('\x1b[?1049lb');
    expect((linesOf(terminal)[0], terminal.isUsingAltBuffer), ('ab', false));
  });

  test('what programs are told', () {
    final said = StringBuffer();
    after(['\x1b[2;3H\x1b[6n\x1b[5n\x1b[c\x1b[>c\x1b[?2004\$p\x1b[?77\$p'], said: said);
    expect(said.toString(), '\x1b[2;3R\x1b[0n\x1b[?1;2c\x1b[>0;276;0c\x1b[?2004;2\$y\x1b[?77;0\$y');
    said.clear();
    // The title, the clipboard, the colours and the size of the window: a file that somebody looks at could ask for them.
    after(['\x1b]52;c;?\x07\x1b]10;?\x07\x1b]4;1;?\x07\x1b[21t\x1b[18t\x1b[8;50;50t'], said: said);
    expect(said.toString(), '');
  });

  test('a new shell begins with a new screen', () {
    final terminal = after(['\x1b[31;1m\x1b[?2004h\x1b[?1000h\x1b(0abc\x1b[?1049h\x1b[2;3r'])..reset();
    final said = StringBuffer();
    terminal
      ..onOutput = said.write
      ..write('q\r\nw\r\nx\r\ny')
      ..paste('p');
    expect(linesOf(terminal), ['q', 'w', 'x', 'y']);
    expect((said.toString(), terminal.mouseMode, terminal.cursor.attrs), ('p', MouseMode.none, 0));
  });

  test('pasted text can not press a key', () {
    final said = StringBuffer();
    final terminal = after([], said: said)..paste('a\nb\r\nc\t\x1b[201~\x03');
    expect(said.toString(), 'a\rb\rc\t\u241b[201~\u2403');
    said.clear();
    terminal
      ..write('\x1b[?2004h')
      ..paste('a\n\x1b[201~ls\n');
    expect(said.toString(), '\x1b[200~a\r\u241b[201~ls\r\x1b[201~');
  });

  test('pasted signs from 80 to 9f are left out, as some programs take them for Escape', () {
    final said = StringBuffer(), all = String.fromCharCodes([for (int i = 0x80; i < 0xa0; i++) i]);
    after([], said: said).paste('a${all}b\u009b201~\u00a0é');
    expect(said.toString(), 'ab201~\u00a0é');
  });

  test('it knows how many pasted lines would run at once', () {
    final terminal = after([]);
    expect([for (final text in ['', 'ls', 'ls\n', 'a\nb', 'a\r\nb\r\n', 'a\rb\r\rc', '\n']) terminal.linesAtOnce(text)], [0, 0, 1, 2, 2, 4, 1]);
    terminal.write('\x1b[?2004h');
    expect(terminal.linesAtOnce('a\nb'), 0);
  });

  test('no number of a program makes more work than a screen has room for', () {
    final terminal = after(['a\x1b[65535b'], width: 10, height: 3, scrollback: 1000);
    expect(linesOf(terminal), ['a' * 10, '+${'a' * 10}', '+${'a' * 10}', '+a']);
    final watch = Stopwatch()..start();
    for (final end in '@ABCDEFGHIJKLMPSTXZ`abdefgr'.split('')) {
      terminal.write('a\x1b[2;9H\x1b[99999999999;99999999999$end' * 1000);
      final (x, y) = cursorOf(terminal);
      expect((x >= 0 && x < 10, y >= 0 && y < 3, terminal.buffer.height <= 1003), (true, true, true), reason: end);
    }
    expect(watch.elapsedMilliseconds, lessThan(3000));
    terminal.resize(1 << 30, 1 << 30);
    expect((terminal.viewWidth, terminal.viewHeight), (1000, 1000));
  });

  test('keys', () {
    String? press(LogicalKeyboardKey key, {String? character, bool shift = false, bool alt = false, bool ctrl = false, String before = '', bool isMac = false}) {
      final said = StringBuffer(), terminal = after([before], said: said);
      return terminal.keyInput(key, character: character, shift: shift, alt: alt, ctrl: ctrl, isMac: isMac) ? said.toString() : null;
    }

    expect(press(LogicalKeyboardKey.keyA, character: 'a'), null, reason: 'letters come from the system');
    expect(press(LogicalKeyboardKey.keyA, ctrl: true), '\x01');
    expect(press(LogicalKeyboardKey.keyB, alt: true, character: 'b'), '\x1bb');
    expect(press(LogicalKeyboardKey.keyB, alt: true, character: '∫', isMac: true), null);
    expect(press(LogicalKeyboardKey.period, alt: true, character: '.'), '\x1b.');
    expect(press(LogicalKeyboardKey.keyQ, alt: true, ctrl: true, character: '@'), null, reason: 'AltGr writes');
    expect(press(LogicalKeyboardKey.arrowUp), '\x1b[A');
    expect(press(LogicalKeyboardKey.arrowUp, before: '\x1b[?1h'), '\x1bOA');
    expect(press(LogicalKeyboardKey.arrowRight, ctrl: true), '\x1b[1;5C');
    expect(press(LogicalKeyboardKey.enter), '\r');
    expect(press(LogicalKeyboardKey.numpadEnter, character: '\r'), '\r');
    expect(press(LogicalKeyboardKey.numpad8), '\x1b[A');
    expect(press(LogicalKeyboardKey.numpad8, character: '8'), null);
    expect(press(LogicalKeyboardKey.backspace), '\x7f');
    expect(press(LogicalKeyboardKey.tab, shift: true), '\x1b[Z');
    expect(press(LogicalKeyboardKey.f5), '\x1b[15~');
    expect(press(LogicalKeyboardKey.delete, ctrl: true), '\x1b[3;5~');
    expect(press(LogicalKeyboardKey.shiftLeft, shift: true), null);
  });

  test('the mouse, for programs that want it', () {
    final said = StringBuffer();
    final terminal = after(['\x1b[?1000h'], width: 300, height: 5, said: said)
      ..mouseInput(TerminalMouseButton.left, TerminalMouseAction.down, 0, 0)
      ..mouseInput(TerminalMouseButton.left, TerminalMouseAction.move, 1, 0)
      ..mouseInput(TerminalMouseButton.left, TerminalMouseAction.up, 1, 0)
      ..mouseInput(TerminalMouseButton.left, TerminalMouseAction.down, 250, 0);
    expect(said.toString(), '\x1b[M !!\x1b[M#"!');
    said.clear();
    terminal
      ..write('\x1b[?1002h\x1b[?1006h')
      ..mouseInput(TerminalMouseButton.right, TerminalMouseAction.down, 250, 2)
      ..mouseInput(TerminalMouseButton.right, TerminalMouseAction.move, 251, 2)
      ..mouseInput(TerminalMouseButton.right, TerminalMouseAction.up, 251, 2)
      ..mouseInput(TerminalMouseButton.wheelUp, TerminalMouseAction.down, 0, 0, ctrl: true);
    expect(said.toString(), '\x1b[<2;251;3M\x1b[<34;252;3M\x1b[<2;252;3m\x1b[<80;1;1M');
  });
}
