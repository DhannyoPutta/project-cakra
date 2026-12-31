// The lines themselves. Each can be as high as it wants, so the view goes from line to line and
// never needs to know how high all of the file would be.

import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../hold.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/finding.dart' show paintPlace;
import '../../parts/list.dart' show wideOf;
import '../../parts/press.dart' show RingPainter;
import '../../parts/scrolled.dart' show Note, asPrinted;
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import 'lines_lens.dart';

class LinesView extends StatefulWidget {
  const LinesView(this.lens, {super.key});
  final LinesLens lens;

  @override
  State<LinesView> createState() => _LinesViewState();
}

/// How a line looks when all of it is laid out.
class _Laid {
  _Laid(this.words, this.text);
  final TextPainter words;
  final String text;
}

class _LinesViewState extends State<LinesView> {
  final _focus = FocusNode(), _hold = Hold(), _laid = <int, _Laid>{};
  bool _isRinged = false;
  Size _room = Size.zero;
  double _across = 0;

  /// What the lines were laid out for.
  Object? _for;
  late TextStyle _style;
  double _wide = 0;

  LinesLens get _lens => widget.lens;

  static const _number = Gaps.m, _bar = 12.0;

  @override
  void dispose() {
    _focus.dispose();
    _hold.dispose();
    _forget();
    super.dispose();
  }

  void _forget() {
    for (final one in _laid.values) {
      one.words.dispose();
    }
    _laid.clear();
  }

  _Laid _of(Line line) => _laid[line.at] ??= () {
    final text = asPrinted(line.text);
    return _Laid(TextPainter(
      text: TextSpan(text: text.isEmpty ? ' ' : line.isCut ? '$text …' : text, style: _style), textDirection: TextDirection.ltr, maxLines: _lens.wraps ? null : 1,
    )..layout(maxWidth: _lens.wraps ? _wide : double.infinity), text);
  }();

  double _highOf(int row) => _of(_lens.rows[row]).words.height;

  /// Puts the first line and how far it is past the edge right again, after a move or new lines.
  void _settle() {
    final lens = _lens, rows = lens.rows;
    if (rows.isEmpty) return;
    lens.top = lens.top.clamp(0, rows.length - 1);
    void up() {
      while (lens.past < 0 && lens.top > 0) {
        lens.top--;
        lens.past += _highOf(lens.top);
      }
      // More may come. Until then, the first one that is here is at the edge.
      if (lens.past < 0) lens.past = 0;
    }

    if (lens.past == double.negativeInfinity) lens.past = _highOf(lens.top) - _room.height;
    up();
    while (lens.top < rows.length - 1 && lens.past >= _highOf(lens.top)) {
      lens.past -= _highOf(lens.top);
      lens.top++;
    }
    // Below the last line there is nothing to see, or not yet.
    var room = -lens.past;
    for (var row = lens.top; row < rows.length && room < _room.height; row++) {
      room += _highOf(row);
    }
    if (room < _room.height) {
      lens.past -= _room.height - room;
      up();
      lens.past = max(0, lens.past);
    }
  }

  /// The rows that show, each with how far it is below the edge.
  List<({int row, double y})> _seen() {
    final lens = _lens, seen = <({int row, double y})>[];
    var y = -lens.past;
    for (var row = lens.top; row < lens.rows.length && y < _room.height; row++) {
      seen.add((row: row, y: y));
      y += _highOf(row);
    }
    return seen;
  }

  void _move(double by) {
    _lens.past += by;
    setState(_settle);
  }

  void _shift(double by) {
    if (_lens.wraps) return;
    final widest = _seen().fold(0.0, (most, one) => max(most, _of(_lens.rows[one.row]).words.width));
    setState(() => _across = (_across + by).clamp(0, max(0, widest - _wide)));
  }

  int? _rowAt(double y) => _seen().where((one) => one.y <= y).lastOrNull?.row;

  void _onDown(PointerDownEvent event) {
    if (event.buttons != kPrimaryButton) return;
    _focus.requestFocus();
    if (event.localPosition.dx > _room.width - _bar) {
      void go(double y) => _lens.span.show(y / _room.height * _lens.bytes, y / _room.height * _lens.bytes + _lens.span.long);
      go(event.localPosition.dy);
      return _hold.begin(event, move: (move) => go(event.localPosition.dy + move.position.dy - event.position.dy));
    }
    final row = _rowAt(event.localPosition.dy);
    if (row != null) _lens.pick(_lens.rows[row]);
  }

  void _onSignal(PointerSignalEvent event) {
    if (event is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(event, (_) {
      final by = event.scrollDelta, isAside = HardwareKeyboard.instance.isShiftPressed;
      if (by.dx != 0 || isAside) _shift(isAside ? by.dy + by.dx : by.dx);
      if (by.dy != 0 && !isAside) _move(by.dy);
    });
  }

  /// Picks the line after the picked one, or before it, and keeps it in view.
  void _step(int by) {
    final lens = _lens, at = lens.rows.indexWhere((one) => one.at == lens.line?.at);
    final next = at < 0 || !lens.isPickedSeen ? lens.top : (at + by).clamp(0, lens.rows.length - 1);
    if (lens.rows.isEmpty) return;
    lens.pick(lens.rows[next]);
    if (next <= lens.top) {
      lens.top = next;
      lens.past = 0;
    }
    final own = _seen().where((one) => one.row == next).firstOrNull;
    if (own == null) {
      lens.top = next;
      lens.past = _highOf(next) - _room.height;
    } else if (own.y + _highOf(next) > _room.height) {
      lens.past += own.y + _highOf(next) - _room.height;
    }
    setState(_settle);
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance;
    if (keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowDown: _step(1);
      case LogicalKeyboardKey.arrowUp: _step(-1);
      case LogicalKeyboardKey.arrowLeft: _shift(-60);
      case LogicalKeyboardKey.arrowRight: _shift(60);
      case LogicalKeyboardKey.pageDown || LogicalKeyboardKey.space: _move(_room.height * 0.875);
      case LogicalKeyboardKey.pageUp: _move(-_room.height * 0.875);
      case LogicalKeyboardKey.home: _lens.toStart();
      case LogicalKeyboardKey.end: _lens.toEnd();
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), lens = _lens;
    if (lens.trouble case final trouble?) return Padding(padding: const EdgeInsets.all(Gaps.l), child: Note(sentence(large(trouble))));
    if (lens.rows.isEmpty) {
      if (lens.asks case final asks?) return Padding(padding: const EdgeInsets.all(Gaps.l), child: Align(alignment: Alignment.topLeft, child: MayRead(asks: asks, does: 'Look through it', onYes: lens.sayYes)));
      return Padding(padding: const EdgeInsets.all(Gaps.l), child: Note(lens.isAll ? 'There is no line in this file.' : 'There is no such line.'));
    }
    return LayoutBuilder(builder: (context, box) {
      _style = look.words(size: Fonts.point, line: Fonts.line, isCode: true);
      // As wide as the last number, so that the text does not move while somebody goes on.
      final numbers = lens.sum == null ? 0.0 : wideOf('0' * inGroups(lens.sum!.lines).length, _style, TextScaler.noScaling) + _number;
      final left = Gaps.m + numbers, wide = max(40.0, box.maxWidth - left - Gaps.s - _bar), now = (wide, lens.wraps, look);
      if (now != _for || _laid.length > 1500) {
        _forget();
        _for = now;
        _wide = wide;
      }
      _room = box.biggest;
      _settle();
      final seen = _seen(), rows = lens.rows, picked = lens.line;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted || seen.isEmpty || !identical(rows, lens.rows)) return;
        final last = seen.last.row, end = last + 1 < rows.length ? rows[last + 1].at : lens.to;
        lens.sees(rows[seen.first.row].at, end);
        if (rows.length - last < 60) lens.grow(isUp: false);
        if (seen.first.row < 60) lens.grow(isUp: true);
      });
      return Semantics(
        container: true, label: 'The lines of ${lens.thing.called}', value: [lens.words, if (picked != null) 'Picked: ${picked.text}'].join('. '), hint: 'Arrow keys go from line to line',
        child: Focus(
          focusNode: _focus, autofocus: true, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
          child: Listener(
            behavior: HitTestBehavior.opaque, onPointerDown: _onDown, onPointerSignal: _onSignal,
            onPointerPanZoomUpdate: (event) {
              _move(-event.localPanDelta.dy);
              _shift(-event.localPanDelta.dx);
            },
            child: CustomPaint(
              size: Size.infinite, foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: Shapes.roundPanel, away: -Shapes.focus) : null,
              painter: _LinesPainter(lens, look, [for (final (:row, :y) in seen) (line: rows[row], laid: _of(rows[row]), y: y)], left: left, across: lens.wraps ? 0 : _across, bar: _bar, number: _style),
            ),
          ),
        ),
      );
    });
  }
}

class _LinesPainter extends CustomPainter {
  _LinesPainter(this.lens, this.look, this.seen, {required this.left, required this.across, required this.bar, required this.number}) : picked = lens.line, find = lens.find;
  final LinesLens lens;
  final Look look;
  final List<({Line line, _Laid laid, double y})> seen;
  final double left, across, bar;
  final TextStyle number;
  final Line? picked;
  final String find;

  @override
  void paint(Canvas canvas, Size size) {
    final colours = look.colours, room = Offset.zero & size, right = size.width - bar;
    canvas.clipRect(room);
    final wanted = find.toLowerCase();
    for (final (:line, :laid, :y) in seen) {
      final high = laid.words.height, row = Rect.fromLTWH(0, y, right, high);
      if (line.at == picked?.at) canvas.drawRect(row, Paint()..color = colours.picked);
      final level = levelColour(look, line.level);
      if (level != null) canvas.drawRect(Rect.fromLTWH(0, y + 1, 3, high - 2), Paint()..color = level);
      if (line.number case final many?) {
        final words = TextPainter(text: TextSpan(text: inGroups(many), style: number.copyWith(color: colours.lineNumber)), textDirection: TextDirection.ltr)..layout();
        words.paint(canvas, Offset(left - Gaps.m - words.width, y));
        words.dispose();
      }
      canvas.save();
      canvas.clipRect(Rect.fromLTRB(left, y, right, y + high));
      final at = Offset(left - across, y);
      if (wanted.isNotEmpty) {
        final text = laid.text.toLowerCase();
        for (var from = text.indexOf(wanted), many = 0; from >= 0 && many < 50; from = text.indexOf(wanted, from + wanted.length), many++) {
          for (final box in laid.words.getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: from + wanted.length))) {
            paintPlace(canvas, box.toRect().shift(at), colours, isNow: line.at == picked?.at);
          }
        }
      }
      laid.words.paint(canvas, at);
      canvas.restore();
    }
    // Where this is in the file.
    if (lens.span.isAll) return;
    final from = lens.span.from / lens.span.all * size.height, long = max(24.0, lens.span.long / lens.span.all * size.height);
    canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(size.width - 10, min(from, size.height - long), 8, long), const Radius.circular(4)), Paint()..color = colours.boxEdge);
  }

  @override
  bool shouldRepaint(_LinesPainter old) => true;
}

/// The colour of a level. The word stands in the line too.
Color? levelColour(Look look, String? level) => switch (level) { 'error' => look.colours.extreme, 'warning' => look.colours.note, _ => null };
