import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:cakrawala_app/xterm/core/buffer/buffer.dart';
import 'package:cakrawala_app/xterm/core/charset.dart';
import 'package:cakrawala_app/xterm/core/cursor.dart';
import 'package:cakrawala_app/xterm/core/escape/parser.dart';
import 'package:cakrawala_app/xterm/core/keys.dart';
import 'package:cakrawala_app/xterm/core/mouse.dart';
import 'package:cakrawala_app/xterm/core/tabs.dart';
import 'package:cakrawala_app/xterm/ui/cursor_type.dart';

/// Knows what programs printed, and turns what the user does into what programs expect.
class Terminal extends ChangeNotifier {
  Terminal({this.scrollback = 1000, this.onOutput, this.onResize});

  /// So many lines are kept above the screen.
  final int scrollback;

  /// What the user typed, or what the terminal answers a program.
  void Function(String text)? onOutput;

  void Function(int width, int height)? onResize;

  late final _parser = EscapeParser(this);
  late final mainBuffer = Buffer(this, maxScrollBack: scrollback, isAltBuffer: false);
  late final altBuffer = Buffer(this, maxScrollBack: 0, isAltBuffer: true);
  late Buffer _buffer = mainBuffer;
  Buffer get buffer => _buffer;
  bool get isUsingAltBuffer => _buffer.isAltBuffer;

  final tabStops = TabStops();
  final cursor = CursorStyle();
  final charset = Charset();
  var cursorType = TerminalCursorType.block;
  int _viewWidth = 80;
  int _viewHeight = 24;
  int get viewWidth => _viewWidth;
  int get viewHeight => _viewHeight;

  bool insertMode = false;
  bool lineFeedMode = false;
  bool _cursorKeysMode = false;
  bool originMode = false;
  bool autoWrapMode = true;
  bool cursorVisibleMode = true;
  bool _reportFocusMode = false;
  bool _bracketedPasteMode = false;
  MouseMode _mouseMode = MouseMode.none;
  MouseMode get mouseMode => _mouseMode;
  MouseReportMode _mouseReportMode = MouseReportMode.normal;

  void write(String text) {
    _parser.write(text);
    notifyListeners();
  }

  void answer(String text) => onOutput?.call(text);

  /// Whether the key was for the program.
  bool keyInput(LogicalKeyboardKey key, {String? character, bool shift = false, bool alt = false, bool ctrl = false, bool meta = false, bool isMac = false}) {
    final text = sequenceOf(key, character, shift: shift, alt: alt, ctrl: ctrl, meta: meta, isApplication: _cursorKeysMode, isMac: isMac);
    if (text != null) answer(text);
    return text != null;
  }

  void textInput(String text) => answer(text);

  static final _controls = RegExp('[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]'), _breaks = RegExp('\r?\n'), _others = RegExp('[\x80-\x9f]');

  /// How many lines of a pasted text a shell would run at once, because it does not ask where pasted text ends.
  int linesAtOnce(String text) {
    if (_bracketedPasteMode) return 0;
    final parts = text.replaceAll(_breaks, '\r').split('\r');
    return parts.length == 1 ? 0 : parts.length - (parts.last.isEmpty ? 1 : 0);
  }

  /// Programs that ask for it are told where it begins and ends, so that a shell does not run it at once. Nothing in the text can end it early or press a key.
  void paste(String text) {
    // Some programs take those from 80 to 9f for Escape and a letter.
    final clean = text.replaceAll(_others, '').replaceAll(_breaks, '\r').replaceAllMapped(_controls, (match) {
      final code = match[0]!.codeUnitAt(0);
      return String.fromCharCode(code == 0x7f ? 0x2421 : 0x2400 + code);
    });
    answer(_bracketedPasteMode ? '\x1b[200~$clean\x1b[201~' : clean);
  }

  /// Whether the program was told.
  bool mouseInput(TerminalMouseButton button, TerminalMouseAction action, int x, int y, {bool shift = false, bool alt = false, bool ctrl = false}) {
    final text = reportOf(button, action, x, y, _mouseMode, _mouseReportMode, shift: shift, alt: alt, ctrl: ctrl);
    if (text != null) answer(text);
    return text != null;
  }

  /// In a program with a screen of its own, the wheel presses the arrow keys.
  void wheelInput({required bool isUp}) => keyInput(isUp ? LogicalKeyboardKey.arrowUp : LogicalKeyboardKey.arrowDown);

  void focusInput({required bool isFocused}) {
    if (_reportFocusMode) answer(isFocused ? '\x1b[I' : '\x1b[O');
  }

  /// Can happen while the window is laid out, so listeners are not told.
  void resize(int width, int height) {
    width = width.clamp(2, Buffer.mostColumns);
    height = height.clamp(1, Buffer.mostRows);
    if (width == _viewWidth && height == _viewHeight) return;
    altBuffer.resize(width, height);
    mainBuffer.resize(width, height);
    _viewWidth = width;
    _viewHeight = height;
    altBuffer.resetVerticalMargins();
    mainBuffer.resetVerticalMargins();
    onResize?.call(width, height);
  }

  /// Goes on by [count] stops, or back.
  void tab(int count) {
    if (_buffer.isBehindLast) return;
    for (int i = 0; i < count.abs() && i < _viewWidth; i++) {
      _buffer.setCursorX(count < 0 ? tabStops.before(_buffer.cursorX) : tabStops.after(_buffer.cursorX, _viewWidth) ?? _viewWidth - 1);
    }
  }

  /// The settings of a new terminal. What is on the screen stays.
  void softReset() {
    insertMode = _cursorKeysMode = originMode = false;
    autoWrapMode = cursorVisibleMode = true;
    cursor.reset();
    cursorType = TerminalCursorType.block;
    charset.reset();
    _buffer.resetVerticalMargins();
  }

  /// As new.
  void reset() {
    softReset();
    lineFeedMode = _reportFocusMode = _bracketedPasteMode = false;
    _mouseMode = MouseMode.none;
    _mouseReportMode = MouseReportMode.normal;
    tabStops.reset();
    altBuffer.reset();
    mainBuffer.reset();
    _buffer = mainBuffer;
    _parser.reset();
    notifyListeners();
  }

  void setMode(int mode, bool isOn) {
    switch (mode) {
      case 1:
        _cursorKeysMode = isOn;
      case 6:
        originMode = isOn;
        _buffer.setCursor(0, 0);
      case 7:
        autoWrapMode = isOn;
      case 9:
        _mouseMode = isOn ? MouseMode.clicks : MouseMode.none;
      case 25:
        cursorVisibleMode = isOn;
      case 47 || 1047:
        _useAltBuffer(isOn);
      case 1000:
        _mouseMode = isOn ? MouseMode.buttons : MouseMode.none;
      case 1002:
        _mouseMode = isOn ? MouseMode.drags : MouseMode.none;
      case 1003:
        _mouseMode = isOn ? MouseMode.moves : MouseMode.none;
      case 1004:
        _reportFocusMode = isOn;
      case 1006:
        _mouseReportMode = isOn ? MouseReportMode.sgr : MouseReportMode.normal;
      case 1048:
        isOn ? _buffer.saveCursor() : _buffer.restoreCursor();
      case 1049:
        if (isOn) _buffer.saveCursor();
        _useAltBuffer(isOn);
        if (!isOn) _buffer.restoreCursor();
      case 2004:
        _bracketedPasteMode = isOn;
    }
  }

  /// What a program that asks for a mode is told. Null for those that are not known here.
  bool? modeOf(int mode) => switch (mode) {
    1 => _cursorKeysMode,
    6 => originMode,
    7 => autoWrapMode,
    9 => _mouseMode == MouseMode.clicks,
    25 => cursorVisibleMode,
    47 || 1047 || 1049 => isUsingAltBuffer,
    1000 => _mouseMode == MouseMode.buttons,
    1002 => _mouseMode == MouseMode.drags,
    1003 => _mouseMode == MouseMode.moves,
    1004 => _reportFocusMode,
    1006 => _mouseReportMode == MouseReportMode.sgr,
    2004 => _bracketedPasteMode,
    _ => null,
  };

  void _useAltBuffer(bool isOn) {
    if (isOn == isUsingAltBuffer) return;
    final old = _buffer;
    _buffer = isOn ? altBuffer : mainBuffer;
    if (isOn) _buffer.reset();
    _buffer.takeCursorOf(old);
  }
}
