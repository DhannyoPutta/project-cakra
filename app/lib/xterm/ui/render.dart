import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:cakrawala_app/look/colours.dart';
import 'package:cakrawala_app/parts/finding.dart' show paintPlace;
import 'package:cakrawala_app/xterm/core/buffer/buffer.dart';
import 'package:cakrawala_app/xterm/terminal.dart';
import 'package:cakrawala_app/xterm/ui/controller.dart';
import 'package:cakrawala_app/xterm/ui/cursor_type.dart';
import 'package:cakrawala_app/xterm/ui/painter.dart';

/// The screen of a terminal, and what was scrolled away above it. It always shows whole lines.
class RenderTerminal extends RenderBox {
  RenderTerminal({required this.terminal, required this.controller, required ViewportOffset offset, required FocusNode focusNode, required TerminalPainter painter, required this.onFit, required Colours look, String? composingText})
    : _look = look, _offset = offset, _focusNode = focusNode, _painter = painter, _composingText = composingText;

  final Terminal terminal;
  final TerminalController controller;

  /// For what somebody looks for.
  Colours _look;
  Colours get look => _look;
  set look(Colours value) {
    if (value == _look) return;
    _look = value;
    markNeedsPaint();
  }

  /// So many columns and rows have room now.
  final void Function(int columns, int rows) onFit;

  ViewportOffset _offset;
  set offset(ViewportOffset value) {
    if (value == _offset) return;
    if (attached) _offset.removeListener(_onScroll);
    _offset = value;
    if (attached) _offset.addListener(_onScroll);
    markNeedsLayout();
  }

  FocusNode _focusNode;
  set focusNode(FocusNode value) {
    if (value == _focusNode) return;
    if (attached) _focusNode.removeListener(markNeedsPaint);
    _focusNode = value;
    if (attached) _focusNode.addListener(markNeedsPaint);
    markNeedsPaint();
  }

  TerminalPainter _painter;
  set painter(TerminalPainter value) {
    if (value == _painter) return;
    _painter = value;
    markNeedsLayout();
  }

  String? _composingText;
  set composingText(String? value) {
    if (value == _composingText) return;
    _composingText = value;
    markNeedsPaint();
  }

  /// New lines are followed, until somebody scrolls away from them.
  bool _isAtEnd = true;
  Buffer? _seen;
  int _dropped = 0;

  Size get cellSize => _painter.cellSize;
  int get _rows => size.height ~/ cellSize.height;
  int get rows => _rows;

  /// The line at the top.
  int get topLine => (_offset.pixels / cellSize.height).round();

  void _onScroll() {
    _isAtEnd = _offset.pixels >= _most - 0.5;
    markNeedsPaint();
  }

  double get _most {
    final height = (terminal.buffer.height - _rows) * cellSize.height;
    return height > 0 ? height : 0;
  }

  @override
  bool get isRepaintBoundary => true;

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _offset.addListener(_onScroll);
    terminal.addListener(markNeedsLayout);
    controller.addListener(markNeedsPaint);
    _focusNode.addListener(markNeedsPaint);
  }

  @override
  void detach() {
    _offset.removeListener(_onScroll);
    terminal.removeListener(markNeedsLayout);
    controller.removeListener(markNeedsPaint);
    _focusNode.removeListener(markNeedsPaint);
    super.detach();
  }

  @override
  bool hitTestSelf(Offset position) => true;

  @override
  void performLayout() {
    size = constraints.biggest;
    if (size.width >= cellSize.width && size.height >= cellSize.height) onFit(size.width ~/ cellSize.width, _rows);
    final buffer = terminal.buffer, dropped = buffer.lines.dropped;
    if (buffer != _seen) {
      _seen = buffer;
      _isAtEnd = true;
    } else if (!_isAtEnd && dropped != _dropped) {
      // The words that somebody reads stay where they are.
      _offset.correctBy(((_dropped - dropped) * cellSize.height).clamp(-_offset.pixels, double.infinity));
    }
    _dropped = dropped;
    if (_isAtEnd) _offset.correctBy(_most - _offset.pixels);
    _offset.applyViewportDimension(_rows * cellSize.height);
    _offset.applyContentDimensions(0, _most);
  }

  /// The place in all lines that is closest to a point: between two cells when [isEdge], or else the cell.
  (int, int) placeAt(Offset point, {bool isEdge = false}) {
    final x = point.dx / cellSize.width, y = topLine + (point.dy / cellSize.height).floor();
    return ((isEdge ? x.round() : x.floor()).clamp(0, terminal.viewWidth - (isEdge ? 0 : 1)), y.clamp(0, terminal.buffer.height - 1));
  }

  Rect get cursorRect => Offset(terminal.buffer.cursorX * cellSize.width, (terminal.buffer.absoluteCursorY - topLine) * cellSize.height) & cellSize;

  @override
  void paint(PaintingContext context, Offset offset) {
    final canvas = context.canvas, buffer = terminal.buffer, selection = controller.selection, top = topLine;
    canvas.save();
    canvas.clipRect(offset & size);
    final end = (top + _rows).clamp(0, buffer.height);
    Offset placeOf(int y, [int x = 0]) => offset.translate(x * cellSize.width, (y - top) * cellSize.height);
    for (int y = top; y < end; y++) {
      _painter.paintBackground(canvas, placeOf(y), buffer.lines[y]);
      if (selection?.on(y, terminal.viewWidth) case (:final start, end: final last) when last > start) {
        _painter.paintBox(canvas, placeOf(y, start), last - start, Color.alphaBlend(_painter.colours.selectionBackground, _painter.colours.background));
      }
    }
    final dropped = buffer.lines.dropped;
    for (final (i, place) in controller.places.indexed) {
      for (int y = place.begin.y; y <= place.end.y; y++) {
        final own = y - dropped;
        if (own < top || own >= end) continue;
        final (:start, end: last) = place.on(y, terminal.viewWidth)!;
        if (last > start) paintPlace(canvas, placeOf(own, start) & Size((last - start) * cellSize.width, cellSize.height), look, isNow: i == controller.place);
      }
    }
    for (int y = top; y < end; y++) {
      _painter.paintLetters(canvas, placeOf(y), buffer.lines[y]);
    }
    final cursorY = buffer.absoluteCursorY, words = _composingText;
    if (cursorY >= top && cursorY < end) {
      if (words != null && words.isNotEmpty) {
        _painter.paintComposing(canvas, placeOf(cursorY, buffer.cursorX), words);
      } else if (terminal.cursorVisibleMode) {
        _paintCursor(canvas, placeOf(cursorY, buffer.cursorX));
      }
    }
    canvas.restore();
  }

  void _paintCursor(Canvas canvas, Offset at) {
    final buffer = terminal.buffer, line = buffer.currentLine, x = buffer.cursorX, colour = _painter.colours.cursor;
    final box = at & Size(cellSize.width * (line.getWidth(x) == 2 ? 2 : 1), cellSize.height);
    if (!_focusNode.hasFocus) {
      canvas.drawRect(box.deflate(0.5), Paint()..color = colour..style = PaintingStyle.stroke..strokeWidth = 1);
      return;
    }
    final paint = Paint()..color = colour;
    switch (terminal.cursorType) {
      case TerminalCursorType.block:
        canvas.drawRect(box, paint);
        _painter.paintUnderCursor(canvas, at, line, x);
      case TerminalCursorType.underline:
        canvas.drawRect(Rect.fromLTRB(box.left, box.bottom - 1, box.right, box.bottom), paint);
      case TerminalCursorType.verticalBar:
        canvas.drawRect(Rect.fromLTWH(box.left, box.top, 1, box.height), paint);
    }
  }
}
