import 'dart:collection';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';
import 'package:cakrawala_app/look/colours.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/xterm/core/buffer/line.dart';
import 'package:cakrawala_app/xterm/core/cell.dart';

/// Draws lines of cells. One for each look and each size of a pixel.
class TerminalPainter {
  TerminalPainter(this.colours, this.ratio) {
    final probe = _layOut('W' * 100, const TextStyle(fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode, fontSize: _size));
    final width = probe.maxIntrinsicWidth / 100;
    // Whole pixels, so that all letters look the same and boxes have no gaps.
    cellSize = Size((width * ratio).floorToDouble() / ratio, (probe.height * ratio).ceilToDouble() / ratio);
    probe.dispose();
    _style = TextStyle(
      fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode, fontSize: _size, height: cellSize.height / _size, leadingDistribution: TextLeadingDistribution.even,
      letterSpacing: cellSize.width - width, decoration: TextDecoration.none,
    );
    _palette = [
      colours.black, colours.red, colours.green, colours.yellow, colours.blue, colours.magenta, colours.cyan, colours.white,
      colours.brightBlack, colours.brightRed, colours.brightGreen, colours.brightYellow, colours.brightBlue, colours.brightMagenta, colours.brightCyan, colours.brightWhite,
      for (int i = 0; i < 216; i++) Color.fromARGB(255, _step(i ~/ 36), _step(i ~/ 6 % 6), _step(i % 6)),
      for (int i = 0; i < 24; i++) Color.fromARGB(255, 8 + i * 10, 8 + i * 10, 8 + i * 10),
    ];
  }

  static const _size = Fonts.calm;
  static int _step(int i) => i == 0 ? 0 : 55 + i * 40;

  final ShellColours colours;
  final double ratio;
  late final Size cellSize;
  late final TextStyle _style;
  late final List<Color> _palette;

  /// The one that was used last is at the end.
  final _cache = LinkedHashMap<(String, int), ui.Paragraph>();
  static const _most = 4000;

  static ui.Paragraph _layOut(String text, TextStyle style) {
    final builder = ui.ParagraphBuilder(style.getParagraphStyle())
      ..pushStyle(style.getTextStyle())
      ..addText(text);
    return builder.build()..layout(const ui.ParagraphConstraints(width: double.infinity));
  }

  void dispose() {
    for (final paragraph in _cache.values) {
      paragraph.dispose();
    }
    _cache.clear();
  }

  Color _colourOf(int cell, Color plain) => switch (cell & CellColor.typeMask) {
    CellColor.normal => plain,
    CellColor.palette => _palette[cell & 0xFF],
    _ => Color(0xFF000000 | cell & CellColor.valueMask),
  };

  Color _behind(CellData cell) => cell.flags & CellAttr.inverse == 0 ? _colourOf(cell.background, colours.background) : _front(cell);

  /// Bold words in the first 8 colours take the brighter one.
  Color _front(CellData cell) {
    final isDark = cell.foreground & CellColor.typeMask == CellColor.palette && cell.foreground & 0xFF < 8;
    return _colourOf(isDark && cell.flags & CellAttr.bold != 0 ? cell.foreground + 8 : cell.foreground, colours.foreground);
  }

  final _paint = Paint();

  void paintBox(Canvas canvas, Offset offset, int count, Color colour) => canvas.drawRect(offset & Size(count * cellSize.width, cellSize.height), _paint..color = colour);

  void paintBackground(Canvas canvas, Offset offset, BufferLine line) {
    final cell = CellData();
    int from = 0;
    Color? before;
    for (int i = 0; i <= line.length; i++) {
      Color? colour;
      if (i < line.length) {
        line.getCellData(i, cell);
        if (cell.background != 0 || cell.flags & CellAttr.inverse != 0) colour = _behind(cell);
      }
      if (colour == before && i < line.length) continue;
      if (before != null) paintBox(canvas, offset.translate(from * cellSize.width, 0), i - from, before);
      from = i;
      before = colour;
    }
  }

  static const _drawn = CellAttr.bold | CellAttr.italic | CellAttr.underline | CellAttr.strikethrough;
  static const _lines = CellAttr.underline | CellAttr.strikethrough;

  /// Letters of the code font in a row are drawn together. All others can be wider or narrower than their cell, so each has its own place.
  void paintLetters(Canvas canvas, Offset offset, BufferLine line) {
    final cell = CellData(), run = StringBuffer(), end = line.getTrimmedLength().clamp(0, line.length);
    int from = 0, style = 0;
    void draw() {
      if (run.isNotEmpty) _paintText(canvas, offset.translate(from * cellSize.width, 0), run.toString(), style);
      run.clear();
    }

    for (int i = 0; i < end; i++) {
      line.getCellData(i, cell);
      final code = cell.content & CellContent.codepointMask;
      if (code == 0 || code == 0x20 && cell.flags & _lines == 0 || cell.flags & CellAttr.invisible != 0) {
        if (run.isNotEmpty) style & (_lines << 32) == 0 ? run.write(' ') : draw();
        continue;
      }
      final next = _styleOf(cell), isPlain = code < 0x7F;
      if (next != style || !isPlain) draw();
      if (run.isEmpty) from = i;
      style = next;
      run.write(code == 0x20 ? '\u00a0' : Joined.textOf(code));
      if (!isPlain) draw();
    }
    draw();
  }

  int _styleOf(CellData cell) {
    var colour = cell.flags & CellAttr.inverse == 0 ? _front(cell) : _colourOf(cell.background, colours.background);
    if (cell.flags & CellAttr.faint != 0) colour = colour.withValues(alpha: colour.a / 2);
    return colour.toARGB32() | (cell.flags & _drawn) << 32;
  }

  void _paintText(Canvas canvas, Offset offset, String text, int style) {
    final key = (text, style);
    var paragraph = _cache.remove(key);
    if (paragraph == null) {
      final flags = style >> 32;
      paragraph = _layOut(text, _style.copyWith(
        color: Color(style & 0xFFFFFFFF), fontWeight: flags & CellAttr.bold != 0 ? FontWeight.bold : null, fontStyle: flags & CellAttr.italic != 0 ? FontStyle.italic : null,
        decoration: TextDecoration.combine([if (flags & CellAttr.underline != 0) TextDecoration.underline, if (flags & CellAttr.strikethrough != 0) TextDecoration.lineThrough]),
      ));
      if (_cache.length >= _most) _cache.remove(_cache.keys.first)!.dispose();
    }
    _cache[key] = paragraph;
    canvas.drawParagraph(paragraph, offset);
  }

  /// A letter under the cursor, in the colour behind the others.
  void paintUnderCursor(Canvas canvas, Offset offset, BufferLine line, int x) {
    final cell = CellData();
    line.getCellData(x, cell);
    final code = cell.content & CellContent.codepointMask;
    if (code == 0 || cell.flags & CellAttr.invisible != 0) return;
    _paintText(canvas, offset, Joined.textOf(code), colours.background.toARGB32() | (cell.flags & _drawn) << 32);
  }

  /// Words that an input program has not finished.
  void paintComposing(Canvas canvas, Offset offset, String text) {
    final paragraph = _layOut(text, _style.copyWith(color: colours.foreground, backgroundColor: colours.background, decoration: TextDecoration.underline));
    canvas.drawParagraph(paragraph, offset);
    paragraph.dispose();
  }
}
