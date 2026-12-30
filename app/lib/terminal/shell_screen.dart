// The shell of a project on its screen. The shell belongs to the core and goes on when nobody
// looks. What it said stays on the screen for as long as the project is open.

import 'dart:async';
import 'dart:collection';
import 'dart:convert';
import 'dart:math';

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../xterm/xterm.dart';
import 'shell.dart';

/// How long to wait before trying again.
const _again = Duration(seconds: 1);

/// So long a frame may take what the shell said, in pieces of so many letters. The rest waits for the next frame, as
/// a small file can be much work.
const _most = Duration(milliseconds: 8), _piece = 512;

/// One for each project that has a terminal.
class ShellScreen extends Teller {
  ShellScreen(this._server);

  final Server _server;
  late final terminal = Terminal(scrollback: 5000, onOutput: _type, onResize: (_, _) => _tellSize());
  late final chosen = TerminalController(terminal);
  final focus = FocusNode();

  /// How much of the shell is on the screen, and its number.
  Json? _spot;
  int? _shell;
  bool _isOver = false, _isQuiet = false;
  Signal? _hearing;

  String? _problem;
  String? get problem => _problem;

  void _say(String? problem) {
    if (problem == _problem) return;
    _problem = problem;
    tell();
  }

  void _fail(Object error) => _say(wordsOf(error));

  // What the shell says.

  /// While somebody looks. The core has only a few lines for all windows together.
  void hear() {
    if (_hearing != null) return;
    final signal = _hearing = Signal();
    unawaited(_hear(signal));
  }

  void rest() {
    _hearing?.abort();
    _hearing = null;
  }

  Future<void> _open() async {
    _shell = await _server.openShell(columns: terminal.viewWidth, rows: terminal.viewHeight);
    _isOver = false;
    _say(null);
  }

  Future<void> _hear(Signal signal) async {
    while (!signal.isOver) {
      try {
        _spot == null ? await _open() : _tellSize();
        _say(null);
        await for (final said in _server.ears!(_server.at, _spot, signal)) {
          if (isGone) return;
          _take(Said(said));
          await _show();
        }
      } on Object catch (error) {
        if (signal.isOver) return;
        _fail(error);
      }
      await Future.any([Future<void>.delayed(_again), signal.over]);
    }
  }

  final _letters = StringBuffer();
  late ByteConversionSink _bytes = _newBytes();

  /// A piece can end inside of a letter. The rest of it comes with the next one.
  ByteConversionSink _newBytes() => const Utf8Decoder(allowMalformed: true).startChunkedConversion(StringConversionSink.fromStringSink(_letters));

  /// What is not on the screen yet.
  final _todo = Queue<VoidCallback>();
  bool get isBehind => _todo.isNotEmpty;
  Future<void>? _showing;

  Future<void> _show() => _showing ??= _showAll().whenComplete(() => _showing = null);

  Future<void> _showAll() async {
    while (_todo.isNotEmpty) {
      final watch = Stopwatch()..start();
      while (_todo.isNotEmpty && watch.elapsed < _most) {
        _todo.removeFirst()();
      }
      if (_todo.isNotEmpty) await SchedulerBinding.instance.endOfFrame;
      if (isGone) return;
    }
  }

  void _take(Said said) {
    // At once, or it would come twice after a quick change of tabs.
    _spot = said.spot;
    _shell = said.shell;
    if (said.isStart) {
      // What is left of the one before does not matter any more.
      _todo
        ..clear()
        ..add(_begin);
      _bytes = _newBytes();
      _letters.clear();
    }
    _bytes.add(bytesOf(said.text));
    // Programs ask the terminal things, such as where the cursor is. What is past was answered then, or it is too late
    // for it. The shell would take the answer for something typed.
    final text = _letters.toString(), isPast = said.isPast;
    _letters.clear();
    for (int from = 0, to; from < text.length; from = to) {
      to = min(from + _piece, text.length);
      // Not between the two halves of a sign.
      if (to < text.length && text.codeUnitAt(to) & 0xFC00 == 0xDC00) to++;
      final piece = text.substring(from, to);
      _todo.add(() {
        _isQuiet = isPast;
        terminal.write(piece);
        _isQuiet = false;
      });
    }
    if (said.isOver && !_isOver) _todo.add(() => terminal.write('\r\n\x1b[0;90mThe shell has ended. Press Enter to start a new one.\x1b[0m\r\n'));
    _isOver = said.isOver;
  }

  void _begin() {
    terminal.reset();
    // What was asked was about the one before.
    chosen.answer(isYes: false);
  }

  // What somebody types.

  ({int shell, Typist typist})? _typing;

  void _type(String text) {
    if (_isQuiet && isAnswer(text) || isGone) return;
    if (_isOver) {
      // The line goes on with the new one.
      if (text == '\r') unawaited(_open().onError<Object>((error, _) => _fail(error)));
      return;
    }
    final shell = _shell;
    if (shell == null) return;
    // Each is for one shell. What waits must not reach the next one.
    if (_typing?.shell != shell) _typing = (shell: shell, typist: Typist((text) => _send(shell, text), _fail));
    unawaited(_typing!.typist.type(text));
  }

  Future<void> _send(int shell, String text) async {
    await _server.post('/terminal/keys', {'shell': shell, 'text': text});
    _say(null);
  }

  void _tellSize() {
    if (_isOver || _shell == null || _hearing == null) return;
    // It is told again after the next change.
    unawaited(_server.post('/terminal/size', {'shell': _shell, 'columns': terminal.viewWidth, 'rows': terminal.viewHeight}).onError<Object>((_, _) {}));
  }

  // The keyboard.

  bool _takesFocus = false;

  /// Only when somebody opened its tab, or was in it. What is typed for the board must not end up here. Whoever shows
  /// another step or tab says false.
  set takesFocus(bool takes) {
    _takesFocus = takes;
    if (takes) tell();
  }

  /// It goes away. Whoever was in it is in it again when it comes back.
  void leave() {
    if (focus.hasFocus) _takesFocus = true;
    chosen.forget();
  }

  /// Gives it the keyboard once, if somebody wanted that.
  void take({required bool isByKey}) {
    if (!_takesFocus) return;
    _takesFocus = false;
    // Whoever goes through the tabs with the arrow keys is not taken away from them.
    if (!isByKey) focus.requestFocus();
  }

  @override
  void dispose() {
    rest();
    super.dispose();
    focus.dispose();
    chosen.dispose();
    terminal.dispose();
  }
}
