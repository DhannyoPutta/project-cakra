// Draws the lines of an editor, as many as show, and knows where each letter is.

import 'dart:collection';
import 'dart:math' show max, min;
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/finding.dart' show paintPlace;
import 'code_line.dart';
import 'controller.dart';
import 'unseen.dart';

const lineHeight = 20.0;
const _digits = '0123456789';

final _special = RegExp('\\t|${unseen.pattern}');
final _plain = RegExp(r'^[\x20-\x7e]*$');

/// The letters of the code in the colours of a look.
class Ink {
  Ink(this.look) {
    TextStyle of(Color colour, {FontStyle? slant}) => look.words(size: Fonts.point, line: lineHeight, isCode: true, colour: colour, slant: slant);
    final colours = look.colours, base = of(colours.text);
    _whole = base.getParagraphStyle(strutStyle: StrutStyle.fromTextStyle(base, forceStrutHeight: true));
    _styles = {
      null: base.getTextStyle(), 'word': of(colours.codeWord).getTextStyle(), 'text': of(colours.codeText).getTextStyle(), 'number': of(colours.codeNumber).getTextStyle(),
      'comment': of(colours.soft, slant: FontStyle.italic).getTextStyle(), 'unseen': of(colours.extreme).getTextStyle(), 'line': of(colours.lineNumber).getTextStyle(),
    };
    final probe = _layOut((builder) => builder..pushStyle(_styles[null]!)..addText('0' * 100));
    cell = probe.maxIntrinsicWidth / 100;
    probe.dispose();
    digits = [for (int i = 0; i < 10; i++) _layOut((builder) => builder..pushStyle(_styles['line']!)..addText(_digits[i]))];
  }

  final Look look;
  late final ui.ParagraphStyle _whole;
  late final Map<String?, ui.TextStyle> _styles;

  /// How wide each letter is.
  late final double cell;
  late final List<ui.Paragraph> digits;

  ui.Paragraph _layOut(void Function(ui.ParagraphBuilder builder) fill, [double width = double.infinity]) {
    final builder = ui.ParagraphBuilder(_whole);
    fill(builder);
    return builder.build()..layout(ui.ParagraphConstraints(width: width));
  }

  /// As many letters as in the text, so that the places in both are the same.
  ui.Paragraph draw(CodeLine line, double width) => _layOut((builder) {
    int cells = 0;
    for (final (text, kind) in line.parts!) {
      builder.pushStyle(_styles[kind]!);
      int at = 0;
      for (final found in _special.allMatches(text)) {
        final before = text.substring(at, found.start), code = text.codeUnitAt(found.start);
        builder.addText(before);
        cells += cellsIn(before, before.length);
        at = found.end;
        if (code == 0x09) {
          final wide = tabSize - cells % tabSize;
          builder.addPlaceholder(wide * cell, 1, PlaceholderAlignment.bottom);
          cells += wide;
          continue;
        }
        builder
          ..pushStyle(_styles['unseen']!)
          ..addText(code < 0x20 ? String.fromCharCode(0x2400 + code) : '•')
          ..pop();
        cells++;
      }
      final rest = text.substring(at);
      builder
        ..addText(rest)
        ..pop();
      cells += cellsIn(rest, rest.length);
    }
  }, width);

  void dispose() {
    for (final digit in digits) {
      digit.dispose();
    }
  }
}

class CodeField extends LeafRenderObjectWidget {
  const CodeField({
    super.key, required this.controller, required this.down, required this.across, required this.ink, required this.marked, required this.back, required this.label,
    required this.hasFocus, required this.isReadOnly, required this.wraps, required this.isAsTall, required this.onTap,
  });

  final CodeLineEditingController controller;
  final ViewportOffset down, across;
  final Ink ink;
  final Set<int> marked;
  final Color? back;
  final String label;
  final bool hasFocus, isReadOnly, wraps, isAsTall;
  final VoidCallback onTap;

  @override
  RenderCodeField createRenderObject(BuildContext context) => RenderCodeField(controller, this);

  @override
  void updateRenderObject(BuildContext context, RenderCodeField field) => field.about = this;
}

class RenderCodeField extends RenderBox {
  RenderCodeField(this.controller, this._about);

  final CodeLineEditingController controller;
  CodeField _about;
  set about(CodeField next) {
    final old = _about;
    _about = next;
    if (attached && (old.down != next.down || old.across != next.across)) {
      _leave(old);
      _hear();
    }
    if (old.ink != next.ink) _forget();
    if (old.hasFocus != next.hasFocus || old.label != next.label || old.isReadOnly != next.isReadOnly) markNeedsSemanticsUpdate();
    markNeedsLayout();
  }

  Ink get _ink => _about.ink;

  /// The cursor comes and goes.
  bool _isOn = true;
  set isOn(bool value) {
    if (value == _isOn) return;
    _isOn = value;
    markNeedsPaint();
  }

  void _hear() {
    _about.down.addListener(markNeedsPaint);
    _about.across.addListener(markNeedsPaint);
  }

  void _leave(CodeField about) {
    about.down.removeListener(markNeedsPaint);
    about.across.removeListener(markNeedsPaint);
  }

  void _onChange() {
    markNeedsLayout();
    markNeedsSemanticsUpdate();
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    controller.addListener(_onChange);
    _hear();
  }

  @override
  void detach() {
    controller.removeListener(_onChange);
    _leave(_about);
    super.detach();
  }

  @override
  void dispose() {
    _forget();
    super.dispose();
  }

  // The drawn lines. The one that was used last is at the end.

  final _drawn = LinkedHashMap<CodeLine, ui.Paragraph>.identity();

  void _forget() {
    for (final paragraph in _drawn.values) {
      paragraph.dispose();
    }
    _drawn.clear();
  }

  ui.Paragraph _paragraphOf(int index) {
    controller.colourTo(index);
    final line = controller.lines[index], paragraph = _drawn.remove(line) ?? _ink.draw(line, _about.wraps ? _room : double.infinity);
    _drawn[line] = paragraph;
    if (_drawn.length > 400) _drawn.remove(_drawn.keys.first)!.dispose();
    return paragraph;
  }

  // Where things are.

  double _gutter = 0, _room = 0;

  /// Where each line starts, if some of them are higher than others.
  List<double>? _tops;

  double _topOf(int index) => _tops?[index] ?? index * lineHeight;
  double get _high => _topOf(controller.lines.length) + Gaps.m;

  int _lineAt(double y) {
    final tops = _tops, last = controller.lines.length - 1;
    if (tops == null) return (y / lineHeight).floor().clamp(0, last);
    int from = 0, to = last;
    while (from < to) {
      final middle = (from + to + 1) >> 1;
      tops[middle] <= y ? from = middle : to = middle - 1;
    }
    return from;
  }

  /// Where the text starts, scrolled as it is.
  Offset get _origin => Offset(_gutter + Gaps.s - _about.across.pixels, -_about.down.pixels);

  /// How many lines show.
  int get page => max(1, (size.height / lineHeight).floor() - 1);

  /// The row of the line that a letter is in, if it goes on below.
  static double _rowOf(ui.TextBox box) => ((box.top + box.bottom) / 2 / lineHeight).floor() * lineHeight;

  /// How far this letter is from the start of its line.
  Offset _spotOf(int index, int offset) {
    if (offset == 0) return Offset.zero;
    if (!_about.wraps && _plain.hasMatch(controller.lines[index].text)) return Offset(offset * _ink.cell, 0);
    final box = _paragraphOf(index).getBoxesForRange(0, offset).lastOrNull;
    return box == null ? Offset.zero : Offset(box.right, _rowOf(box));
  }

  Rect caretAt(CodeLinePosition at) => (_origin + _spotOf(at.index, at.offset).translate(0, _topOf(at.index))) & const Size(1, lineHeight);

  /// Of something in one line.
  Rect rectOf(CodeLineSelection part) => caretAt(part.start).expandToInclude(caretAt(part.end));

  CodeLinePosition placeAt(Offset point) {
    final own = point - _origin;
    if (own.dy < 0) return const CodeLinePosition(index: 0, offset: 0);
    if (own.dy >= _topOf(controller.lines.length)) return controller.end;
    final index = _lineAt(own.dy);
    final offset = _paragraphOf(index).getPositionForOffset(own.translate(0, -_topOf(index))).offset;
    return CodeLinePosition(index: index, offset: min(offset, controller.lines[index].text.length));
  }

  /// The sign at this place that stands for what nobody would see.
  Unseen? unseenAt(Offset point) {
    if (isOnNumbers(point)) return null;
    final CodeLinePosition(:index, :offset) = placeAt(point);
    final text = controller.lines[index].text;
    for (int at = max(0, offset - 1); at <= offset && at < text.length; at++) {
      if (!unseen.hasMatch(text[at])) continue;
      for (final box in _paragraphOf(index).getBoxesForRange(at, at + 1)) {
        final place = Rect.fromLTWH(box.left, _rowOf(box), box.right - box.left, lineHeight).shift(_origin.translate(0, _topOf(index)));
        if (place.contains(point)) return (words: nameOf(text.codeUnitAt(at)), at: place);
      }
    }
    return null;
  }

  /// Whether the pointer is on the numbers.
  bool isOnNumbers(Offset point) => point.dx < _gutter;

  // Layout.

  int _seenMoves = 0, _seenLooks = 0;

  @override
  bool get isRepaintBoundary => true;

  @override
  void performLayout() {
    final lines = controller.lines;
    _gutter = max(36, Gaps.l + '${lines.length}'.length * _ink.cell + Gaps.xs);
    final wide = constraints.hasBoundedWidth ? constraints.maxWidth : 600.0, room = max(_ink.cell * 4, wide - _gutter - Gaps.s - Gaps.l);
    if (_about.wraps) {
      if (room != _room) _forget();
      _room = room;
      double top = 0;
      _tops = [
        for (int i = 0; i < lines.length; i++) () {
          final here = top;
          top += lines[i].cells * _ink.cell <= room ? lineHeight : _paragraphOf(i).height;
          return here;
        }(),
      ]..add(top);
    } else {
      _room = room;
      _tops = null;
    }
    size = constraints.constrain(Size(wide, _about.isAsTall || !constraints.hasBoundedHeight ? _high : constraints.maxHeight));

    int most = 0;
    if (!_about.wraps) {
      for (final line in lines) {
        most = max(most, line.cells);
      }
    }
    final isMoved = controller.moves != _seenMoves, isLooking = controller.looks != _seenLooks, down = _about.down, across = _about.across;
    down.applyViewportDimension(size.height);
    across.applyViewportDimension(size.width);
    // Before the cursor can be seen there has to be room for it.
    void bound() {
      down.applyContentDimensions(0, max(0, _high - size.height));
      across.applyContentDimensions(0, max(0, most * _ink.cell - _room));
    }

    bound();
    if (!isMoved && !isLooking) return;
    _seenMoves = controller.moves;
    _seenLooks = controller.looks;
    final place = isLooking ? controller.place : null;
    if (!_about.hasFocus && place == null) return;
    final caret = place == null ? caretAt(controller.selection.extent) : rectOf(controller.places[place]), left = _gutter + Gaps.s;
    // What somebody looks for comes into the middle, where one sees what is around it.
    final y = caret.top >= 0 && caret.bottom <= size.height ? 0.0 : place != null ? caret.center.dy - size.height / 2 : caret.top < 0 ? caret.top : caret.bottom - size.height;
    // And from far right it comes back, so that the lines are there from their beginning.
    final isNear = place != null && caret.right + across.pixels <= size.width - Gaps.l;
    final x = _about.wraps ? 0.0 : isNear ? -across.pixels : caret.left < left ? caret.left - left : caret.right > size.width - Gaps.l ? caret.right - size.width + Gaps.l : 0.0;
    if (y != 0) down.correctBy(y);
    if (x != 0) across.correctBy(x);
    if (y != 0 || x != 0) bound();
  }

  // Painting.

  final _paint = Paint();

  void _paintRange(Canvas canvas, Offset origin, CodeLinePosition from, CodeLinePosition to, Color colour) {
    _paint.color = colour;
    final top = -origin.dy;
    for (int y = max(from.index, _lineAt(top)); y <= min(to.index, _lineAt(top + size.height)); y++) {
      final length = controller.lines[y].text.length, start = y == from.index ? from.offset : 0, end = y == to.index ? to.offset : length;
      final corner = origin.translate(0, _topOf(y));
      double right = 0;
      if (end > start) {
        for (final box in _paragraphOf(y).getBoxesForRange(start, end)) {
          canvas.drawRect(Rect.fromLTWH(box.left, _rowOf(box), box.right - box.left, lineHeight).shift(corner), _paint);
          right = box.right;
        }
      } else if (y > from.index || y < to.index) {
        right = _spotOf(y, start).dx;
      }
      // The end of the line is chosen too.
      if (y < to.index) canvas.drawRect((corner + Offset(right, _topOf(y + 1) - _topOf(y) - lineHeight)) & Size(_ink.cell, lineHeight), _paint);
    }
  }

  @override
  void paint(PaintingContext context, Offset offset) {
    context.canvas
      ..save()
      ..clipRect(offset & size);
    _paintAll(context.canvas, offset);
    context.canvas.restore();
  }

  void _paintAll(Canvas canvas, Offset offset) {
    final colours = _ink.look.colours;
    final CodeField(:back, :hasFocus, :marked, :isReadOnly) = _about;
    final selection = controller.selection, origin = offset + _origin;
    final first = _lineAt(-_origin.dy), last = _lineAt(-_origin.dy + size.height), isWriting = hasFocus && !isReadOnly;
    if (back != null) canvas.drawRect(offset & size, _paint..color = back);

    void paintLine(int index, Color colour) =>
        canvas.drawRect(Rect.fromLTRB(offset.dx + _gutter, origin.dy + _topOf(index), offset.dx + size.width, origin.dy + _topOf(index + 1)), _paint..color = colour);
    for (int y = first; y <= last; y++) {
      if (marked.contains(y)) paintLine(y, colours.differs);
    }
    if (isWriting) paintLine(selection.extent.index, colours.card);
    if (!selection.isCollapsed) _paintRange(canvas, offset + _origin, selection.start, selection.end, _ink.look.theme.terminal.selectionBackground);
    for (final (i, CodeLineSelection(:start, :end)) in controller.places.indexed) {
      // The text can be another one already, and they come after it.
      if (start.index < first || start.index > last || end.offset > controller.lines[start.index].text.length) continue;
      for (final box in _paragraphOf(start.index).getBoxesForRange(start.offset, end.offset)) {
        final place = Rect.fromLTWH(box.left, _rowOf(box) + 1, box.right - box.left, lineHeight - 2);
        paintPlace(canvas, place.shift(origin.translate(0, _topOf(start.index))), colours, isNow: i == controller.place);
      }
    }
    if (isWriting) {
      if (controller.brackets case (final here, final other)) {
        for (final at in [here, other]) {
          if (at.index >= first && at.index <= last) {
            final left = _spotOf(at.index, at.offset).dx, right = _spotOf(at.index, at.offset + 1).dx;
            canvas.drawRect(Rect.fromLTRB(left, 0, right, lineHeight).shift(origin.translate(0, _topOf(at.index))), _paint..color = colours.edge);
          }
        }
      }
    }

    for (int y = first; y <= last; y++) {
      canvas.drawParagraph(_paragraphOf(y), origin.translate(0, _topOf(y)));
    }

    final composing = controller.composing, cursor = selection.extent;
    if (composing.isValid && !composing.isCollapsed) {
      final length = controller.lines[cursor.index].text.length;
      for (final box in _paragraphOf(cursor.index).getBoxesForRange(min(composing.start, length), min(composing.end, length))) {
        canvas.drawRect(Rect.fromLTRB(box.left, box.bottom - 3, box.right, box.bottom - 2).shift(origin.translate(0, _topOf(cursor.index))), _paint..color = colours.text);
      }
    }
    if (isWriting && _isOn) canvas.drawRect(caretAt(cursor).shift(offset), _paint..color = colours.text);

    canvas.drawRect(offset & Size(_gutter, size.height), _paint..color = back ?? colours.panel);
    for (int y = first; y <= last; y++) {
      final number = '${y + 1}';
      double x = _gutter - Gaps.xs - number.length * _ink.cell;
      for (final digit in number.codeUnits) {
        canvas.drawParagraph(_ink.digits[digit - 0x30], Offset(offset.dx + x, origin.dy + _topOf(y)));
        x += _ink.cell;
      }
    }
  }

  @override
  bool hitTestSelf(Offset position) => true;

  @override
  void describeSemanticsConfiguration(SemanticsConfiguration config) {
    super.describeSemanticsConfiguration(config);
    final CodeField(:label, :hasFocus, :isReadOnly, :onTap) = _about;
    final selection = controller.selection;
    config
      ..isSemanticBoundary = true
      ..textDirection = TextDirection.ltr
      ..label = label
      ..value = controller.text
      ..isTextField = true
      ..isMultiline = true
      ..isReadOnly = isReadOnly
      ..isFocused = hasFocus
      ..onTap = onTap
      ..textSelection = TextSelection(baseOffset: controller.offsetOf(selection.base), extentOffset: controller.offsetOf(selection.extent));
  }
}
