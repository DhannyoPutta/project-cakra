import 'package:cakrawala_app/xterm/core/cell.dart';
import 'package:cakrawala_app/xterm/core/cursor.dart';
import 'package:cakrawala_app/xterm/terminal.dart';
import 'package:cakrawala_app/xterm/ui/cursor_type.dart';

enum _In { text, escape, csi, words }

/// Reads what programs print, and tells the terminal what it means. A piece can end anywhere, so what was read of a command is kept until the next one.
class EscapeParser {
  EscapeParser(this.terminal);
  final Terminal terminal;

  var _in = _In.text;

  /// Such as the `?` in `ESC [ ? 25 h`, or 0.
  int _prefix = 0;

  /// The last sign between the numbers and the end, or 0.
  int _between = 0;

  /// -1 stands for a number that is left out.
  final _params = <int>[];

  /// Which of them came behind a colon and belong to the one before.
  final _isPart = <bool>[];

  /// `ESC [ b` writes a letter again, but only the one right before it.
  bool _isAfterLetter = false;

  /// A program that wants more numbers than that is broken.
  static const _mostParams = 256;
  static const _mostValue = 0x7FFFFFFF;

  void reset() {
    _in = _In.text;
    _isAfterLetter = false;
  }

  void write(String text) => text.runes.forEach(_read);

  void _read(int char) {
    switch (char) {
      case 0x1B:
        _in = _In.escape;
        _between = 0;
      case 0x18 || 0x1A:
        _in = _In.text;
      case _ when _in == _In.words:
        // The names of windows, colours, links and so on. Nothing here needs them, and nobody answers.
        if (char == 0x07 || char == 0x9C) _in = _In.text;
      case < 0x20:
        _control(char);
      case >= 0x7F && < 0xA0:
        break;
      case _ when _in == _In.text:
        _isAfterLetter = true;
        terminal.buffer.writeChar(char);
      case _ when _in == _In.escape:
        _escape(char);
      default:
        _csi(char);
    }
  }

  void _control(int char) {
    final buffer = terminal.buffer;
    _isAfterLetter = false;
    switch (char) {
      case 0x08:
        buffer.moveCursorX(-1);
      case 0x09:
        terminal.tab(1);
      case 0x0A || 0x0B || 0x0C:
        buffer.lineFeed();
      case 0x0D:
        buffer.setCursorX(0);
      case 0x0E:
        terminal.charset.use(1);
      case 0x0F:
        terminal.charset.use(0);
    }
  }

  void _escape(int char) {
    if (char < 0x30) {
      _between = char;
      return;
    }
    _in = _In.text;
    if (char != 0x5B) _isAfterLetter = false;
    final buffer = terminal.buffer;
    if (_between != 0) {
      final index = '()*+'.indexOf(String.fromCharCode(_between));
      if (index >= 0) terminal.charset.designate(index, char);
      return;
    }
    switch (String.fromCharCode(char)) {
      case '[':
        _in = _In.csi;
        _prefix = _between = 0;
        _params.clear();
        _isPart.clear();
      case ']' || 'P' || 'X' || '^' || '_':
        _in = _In.words;
      case '7':
        buffer.saveCursor();
      case '8':
        buffer.restoreCursor();
      case 'D':
        buffer.index();
      case 'E':
        buffer.index();
        buffer.setCursorX(0);
      case 'H':
        terminal.tabStops.setAt(buffer.cursorX);
      case 'M':
        buffer.reverseIndex();
      case 'c':
        terminal.reset();
    }
  }

  void _csi(int char) {
    if (char >= 0x40) {
      _in = _In.text;
      _run(String.fromCharCode(char));
      _isAfterLetter = false;
    } else if (char >= 0x3C) {
      _prefix = char;
    } else if (char < 0x30) {
      _between = char;
    } else {
      if (_params.isEmpty) _add(isPart: false);
      if (char >= 0x3A) return _add(isPart: char == 0x3A);
      final before = _params.last < 0 ? 0 : _params.last, value = before * 10 + char - 0x30;
      _params.last = value < _mostValue ? value : _mostValue;
    }
  }

  void _add({required bool isPart}) {
    if (_params.length >= _mostParams) return;
    _params.add(-1);
    _isPart.add(isPart);
  }

  /// The number at this place, or what it stands for when it is left out.
  int _value(int index, [int otherwise = 0]) => index < _params.length && _params[index] >= 0 ? _params[index] : otherwise;

  /// How often, or which place. The buffer does not go further than its edges, and not on for longer than a screen.
  int _times() => _value(0).clamp(1, 0xFFFF);

  void _run(String end) {
    if (_between != 0) return _runBetween(end);
    if (_prefix == 0x3F) return _runPrivate(end);
    if (_prefix != 0) {
      if (_prefix == 0x3E && end == 'c') terminal.answer('\x1b[>0;276;0c');
      return;
    }
    final buffer = terminal.buffer;
    switch (end) {
      case '@':
        buffer.insertBlankChars(_times());
      case 'A':
        buffer.moveCursorY(-_times());
      case 'B' || 'e':
        buffer.moveCursorY(_times());
      case 'C' || 'a':
        buffer.moveCursorX(_times());
      case 'D':
        buffer.moveCursorX(-_times());
      case 'E':
        buffer.moveCursorY(_times());
        buffer.setCursorX(0);
      case 'F':
        buffer.moveCursorY(-_times());
        buffer.setCursorX(0);
      case 'G' || '`':
        buffer.setCursorX(_times() - 1);
      case 'H' || 'f':
        buffer.setCursor(_value(1).clamp(1, 0xFFFF) - 1, _times() - 1);
      case 'I':
        terminal.tab(_times());
      case 'J':
        _eraseDisplay();
      case 'K':
        _eraseLine();
      case 'L':
        buffer.insertLines(_times());
      case 'M':
        buffer.deleteLines(_times());
      case 'P':
        buffer.deleteChars(_times());
      case 'S':
        buffer.scrollUp(_times());
      case 'T':
        buffer.scrollDown(_times());
      case 'X':
        buffer.eraseChars(_times());
      case 'Z':
        terminal.tab(-_times());
      case 'b':
        if (_isAfterLetter) buffer.repeat(_times());
      case 'c':
        if (_value(0) == 0) terminal.answer('\x1b[?1;2c');
      case 'd':
        buffer.setCursorY(_times() - 1);
      case 'g':
        if (_value(0) == 0) terminal.tabStops.clearAt(buffer.cursorX);
        if (_value(0) == 3) terminal.tabStops.clearAll();
      case 'h' || 'l':
        for (final mode in _params) {
          if (mode == 4) terminal.insertMode = end == 'h';
          if (mode == 20) terminal.lineFeedMode = end == 'h';
        }
      case 'm':
        _style();
      case 'n':
        if (_value(0) == 5) terminal.answer('\x1b[0n');
        if (_value(0) == 6) terminal.answer('\x1b[${buffer.reportedY + 1};${buffer.cursorX + 1}R');
      case 'r':
        buffer.setVerticalMargins(_times() - 1, (_value(1) == 0 ? terminal.viewHeight : _value(1)) - 1);
      case 's':
        buffer.saveCursor();
      case 'u':
        buffer.restoreCursor();
    }
  }

  void _eraseDisplay() {
    final buffer = terminal.buffer;
    switch (_value(0)) {
      case 0:
        buffer.eraseDisplayFromCursor();
      case 1:
        buffer.eraseDisplayToCursor();
      case 2:
        buffer.eraseDisplay();
      case 3:
        buffer.clearScrollback();
    }
  }

  void _eraseLine() {
    final buffer = terminal.buffer;
    switch (_value(0)) {
      case 0:
        buffer.eraseLineFromCursor();
      case 1:
        buffer.eraseLineToCursor();
      case 2:
        buffer.eraseLine();
    }
  }

  void _runBetween(String end) {
    switch ((String.fromCharCode(_between), end)) {
      case ('!', 'p'):
        terminal.softReset();
      case (' ', 'q'):
        terminal.cursorType = switch (_value(0)) {
          3 || 4 => TerminalCursorType.underline,
          5 || 6 => TerminalCursorType.verticalBar,
          _ => TerminalCursorType.block,
        };
      case ('\$', 'p'):
        final mode = _value(0), isOn = _prefix == 0x3F ? terminal.modeOf(mode) : mode == 4 ? terminal.insertMode : mode == 20 ? terminal.lineFeedMode : null;
        terminal.answer('\x1b[${_prefix == 0x3F ? '?' : ''}$mode;${isOn == null ? 0 : isOn ? 1 : 2}\$y');
    }
  }

  void _runPrivate(String end) {
    switch (end) {
      case 'h' || 'l':
        for (final mode in [..._params]) {
          terminal.setMode(mode, end == 'h');
        }
      case 'J':
        _eraseDisplay();
      case 'K':
        _eraseLine();
      case 'n':
        if (_value(0) == 6) terminal.answer('\x1b[?${terminal.buffer.reportedY + 1};${terminal.buffer.cursorX + 1}R');
    }
  }

  /// Colours and so on, for the letters that come.
  void _style() {
    final style = terminal.cursor;
    if (_params.isEmpty) return style.reset();
    for (int i = 0; i < _params.length; i++) {
      if (_isPart[i]) continue;
      switch (_value(i)) {
        case 0:
          style.reset();
        case 1:
          style.set(CellAttr.bold, true);
        case 2:
          style.set(CellAttr.faint, true);
        case 3:
          style.set(CellAttr.italic, true);
        case 4:
          // `4:0` ends it, the others are other kinds of lines.
          style.set(CellAttr.underline, !(i + 1 < _params.length && _isPart[i + 1] && _value(i + 1) == 0));
        case 7:
          style.set(CellAttr.inverse, true);
        case 8:
          style.set(CellAttr.invisible, true);
        case 9:
          style.set(CellAttr.strikethrough, true);
        case 21:
          style.set(CellAttr.underline, true);
        case 22:
          style.set(CellAttr.bold | CellAttr.faint, false);
        case 23:
          style.set(CellAttr.italic, false);
        case 24:
          style.set(CellAttr.underline, false);
        case 27:
          style.set(CellAttr.inverse, false);
        case 28:
          style.set(CellAttr.invisible, false);
        case 29:
          style.set(CellAttr.strikethrough, false);
        case final code && >= 30 && <= 37:
          style.foreground = CursorStyle.palette(code - 30);
        case final code && >= 90 && <= 97:
          style.foreground = CursorStyle.palette(code - 90 + 8);
        case final code && >= 40 && <= 47:
          style.background = CursorStyle.palette(code - 40);
        case final code && >= 100 && <= 107:
          style.background = CursorStyle.palette(code - 100 + 8);
        case 39:
          style.foreground = 0;
        case 49:
          style.background = 0;
        case final code && (38 || 48 || 58):
          final (colour, used) = _colour(i);
          i += used;
          // 58 is the colour of the line below, which stays as the letters.
          if (code == 38 && colour != null) style.foreground = colour;
          if (code == 48 && colour != null) style.background = colour;
      }
    }
  }

  /// `38;5;1`, `38;2;1;2;3`, `38:5:1`, `38:2:1:2:3` or `38:2::1:2:3`, and how many numbers behind the first one that takes.
  (int?, int) _colour(int at) {
    if (at + 1 < _params.length && _isPart[at + 1]) {
      int end = at + 1;
      while (end < _params.length && _isPart[end]) {
        end++;
      }
      final from = _value(at + 1) == 2 && end - at > 5 ? at + 3 : at + 2;
      return (_colourOf(_value(at + 1), from), end - at - 1);
    }
    // One of them can have the rest behind colons: `38;2:1:2:3`.
    return (_colourOf(_value(at + 1), at + 2), switch (_value(at + 1)) { 2 => 4, 5 => 2, _ => 1 });
  }

  int? _colourOf(int kind, int from) => switch (kind) {
    2 => CursorStyle.rgb(_value(from), _value(from + 1), _value(from + 2)),
    5 => CursorStyle.palette(_value(from)),
    _ => null,
  };
}
