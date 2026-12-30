import 'dart:math' show max, min;

import 'package:cakrawala_app/xterm/core/buffer/cell_offset.dart';
import 'package:cakrawala_app/xterm/core/buffer/line.dart';
import 'package:cakrawala_app/xterm/core/buffer/range_line.dart';
import 'package:cakrawala_app/xterm/core/cursor.dart';
import 'package:cakrawala_app/xterm/core/reflow.dart';
import 'package:cakrawala_app/xterm/terminal.dart';
import 'package:cakrawala_app/xterm/utils/circular_buffer.dart';
import 'package:cakrawala_app/xterm/utils/unicode_v11.dart';

/// The lines of a screen, with those that were scrolled away, and the cursor in them.
class Buffer {
  Buffer(this.terminal, {required this.maxScrollBack, required this.isAltBuffer}) : lines = IndexAwareCircularBuffer(maxScrollBack + mostRows, maxScrollBack + terminal.viewHeight) {
    reset();
  }

  final Terminal terminal;

  /// Nobody has a larger screen.
  static const mostRows = 1000, mostColumns = 1000;

  /// So many lines are kept above the screen.
  final int maxScrollBack;

  /// Programs that fill the whole window have a screen of their own, and it has nothing to scroll back to.
  final bool isAltBuffer;

  /// At least as many as there are rows.
  final IndexAwareCircularBuffer<BufferLine> lines;

  int _cursorX = 0;
  int _cursorY = 0;
  int _marginTop = 0;
  int _marginBottom = 0;
  int _savedCursorX = 0;
  int _savedCursorY = 0;
  final _savedCursorStyle = CursorStyle();

  int get viewWidth => terminal.viewWidth;
  int get viewHeight => terminal.viewHeight;
  int get height => lines.length;
  int get scrollBack => height - viewHeight;

  /// In the screen, from 0. The cursor waits behind the last column until another letter comes.
  int get cursorX => min(_cursorX, viewWidth - 1);
  bool get isBehindLast => _cursorX >= viewWidth;
  int get cursorY => _cursorY;
  int get absoluteCursorY => _cursorY + scrollBack;

  BufferLine get currentLine => lines[absoluteCursorY];

  BufferLine _newEmptyLine([int? width]) {
    final line = BufferLine(width ?? viewWidth), style = terminal.cursor;
    if (style.background != 0) line.eraseRange(0, line.length, style);
    return line;
  }

  void writeChar(int code) {
    code = terminal.charset.translate(code);
    final width = unicodeV11.wcwidth(code);
    if (width == 0) {
      // It belongs to the letter before.
      final at = _cursorX - 1, line = currentLine;
      if (at >= 0) line.join(at > 0 && line.getWidth(at - 1) == 2 ? at - 1 : at, code);
      return;
    }
    if (_cursorX + width > viewWidth) {
      if (terminal.autoWrapMode) {
        currentLine.eraseRange(_cursorX, viewWidth, terminal.cursor);
        index();
        _cursorX = 0;
        currentLine.isWrapped = true;
      } else if (width == 2) {
        return;
      } else {
        _cursorX = viewWidth - 1;
      }
    }
    final line = currentLine, style = terminal.cursor;
    if (terminal.insertMode) line.insertCells(_cursorX, width, style);
    line.cut(_cursorX, style);
    line.cut(_cursorX + width, style);
    line.setCell(_cursorX, code, width, style);
    if (width == 2) line.setCell(_cursorX + 1, 0, 0, style);
    _cursorX += width;
  }

  /// Writes the letter before the cursor again. More than a screen of it would only be work.
  void repeat(int count) {
    count = min(count, viewWidth * viewHeight);
    int x = _cursorX - 1;
    if (x > 0 && currentLine.getWidth(x - 1) == 2) x--;
    final code = x < 0 ? 0 : currentLine.getCodePoint(x);
    for (int i = code == 0 ? count : 0; i < count; i++) {
      writeChar(code);
    }
  }

  void _eraseLine(int y, [int start = 0, int? end]) {
    final line = lines[y];
    if (start == 0) line.isWrapped = false;
    line.eraseRange(start, end ?? viewWidth, terminal.cursor);
  }

  void eraseDisplayFromCursor() {
    eraseLineFromCursor();
    for (int y = absoluteCursorY + 1; y < height; y++) {
      _eraseLine(y);
    }
  }

  void eraseDisplayToCursor() {
    for (int y = scrollBack; y < absoluteCursorY; y++) {
      _eraseLine(y);
    }
    eraseLineToCursor();
  }

  void eraseDisplay() {
    for (int y = scrollBack; y < height; y++) {
      _eraseLine(y);
    }
  }

  void eraseLineFromCursor() => _eraseLine(absoluteCursorY, _cursorX);
  void eraseLineToCursor() => currentLine.eraseRange(0, _cursorX + 1, terminal.cursor);
  void eraseLine() => _eraseLine(absoluteCursorY);
  void eraseChars(int count) => currentLine.eraseRange(_cursorX = cursorX, cursorX + count, terminal.cursor);
  void deleteChars(int count) => currentLine.removeCells(_cursorX = cursorX, count, terminal.cursor);
  void insertBlankChars(int count) => currentLine.insertCells(_cursorX = cursorX, count, terminal.cursor);

  /// Moves the lines from [top] to the lower margin up by [count], or down when it is below 0.
  void _shift(int top, int count) {
    final from = top + scrollBack, to = _marginBottom + scrollBack, by = count.clamp(from - to - 1, to - from + 1);
    for (int y = by > 0 ? from : to; y >= from && y <= to; y += by > 0 ? 1 : -1) {
      final other = y + by;
      lines[y] = other >= from && other <= to ? lines[other] : _newEmptyLine();
    }
  }

  void scrollUp(int count) => _shift(_marginTop, count);
  void scrollDown(int count) => _shift(_marginTop, -count);

  void insertLines(int count) {
    if (!_isInMargins) return;
    _shift(_cursorY, -count);
    _cursorX = 0;
  }

  void deleteLines(int count) {
    if (!_isInMargins) return;
    _shift(_cursorY, count);
    _cursorX = 0;
  }

  bool get _isInMargins => _cursorY >= _marginTop && _cursorY <= _marginBottom;

  /// One line down. At the lower margin everything moves up instead.
  void index() {
    _cursorX = cursorX;
    if (_cursorY != _marginBottom) {
      _cursorY = min(_cursorY + 1, viewHeight - 1);
    } else if (_marginTop == 0 && !isAltBuffer) {
      lines.insert(_marginBottom + scrollBack + 1, _newEmptyLine());
    } else {
      scrollUp(1);
    }
  }

  void lineFeed() {
    index();
    // Windows prints lines again that are there already, and this begins a new one.
    currentLine.isWrapped = false;
    if (terminal.lineFeedMode) _cursorX = 0;
  }

  void reverseIndex() {
    _cursorX = cursorX;
    if (_cursorY == _marginTop) {
      scrollDown(1);
    } else {
      _cursorY = max(_cursorY - 1, 0);
    }
  }

  void setCursorX(int x) => _cursorX = x.clamp(0, viewWidth - 1);

  void setCursorY(int y) => setCursor(cursorX, y);

  void moveCursorX(int by) => setCursorX(cursorX + by);

  /// Not out of the margins, when it is in them.
  void moveCursorY(int by) {
    _cursorX = cursorX;
    final top = _cursorY >= _marginTop ? _marginTop : 0, bottom = _cursorY <= _marginBottom ? _marginBottom : viewHeight - 1;
    _cursorY = (_cursorY + by).clamp(top, bottom);
  }

  void setCursor(int x, int y) {
    setCursorX(x);
    _cursorY = terminal.originMode ? (y + _marginTop).clamp(_marginTop, _marginBottom) : y.clamp(0, viewHeight - 1);
  }

  /// What a program is told: the place in the margins, when it counts from there.
  int get reportedY => terminal.originMode ? _cursorY - _marginTop : _cursorY;

  void takeCursorOf(Buffer other) {
    _cursorX = other._cursorX;
    _cursorY = other._cursorY;
  }

  void saveCursor() {
    _savedCursorX = _cursorX;
    _savedCursorY = _cursorY;
    _savedCursorStyle.setTo(terminal.cursor);
    terminal.charset.save();
  }

  void restoreCursor() {
    _cursorX = min(_savedCursorX, viewWidth);
    _cursorY = min(_savedCursorY, viewHeight - 1);
    terminal.cursor.setTo(_savedCursorStyle);
    terminal.charset.restore();
  }

  void setVerticalMargins(int top, int bottom) {
    bottom = min(bottom, viewHeight - 1);
    if (top < 0 || top >= bottom) return;
    _marginTop = top;
    _marginBottom = bottom;
    setCursor(0, 0);
  }

  void resetVerticalMargins() {
    _marginTop = 0;
    _marginBottom = viewHeight - 1;
  }

  void clearScrollback() => lines.trimStart(scrollBack);

  /// Empty, as at the beginning.
  void reset() {
    lines.clear();
    for (int i = 0; i < viewHeight; i++) {
      lines.push(BufferLine(viewWidth));
    }
    _cursorX = _cursorY = _savedCursorX = _savedCursorY = 0;
    _savedCursorStyle.reset();
    resetVerticalMargins();
  }

  /// [terminal] still has its old size.
  void resize(int width, int height) {
    final cursor = currentLine.createAnchor(_cursorX);
    if (width != viewWidth) {
      if (isAltBuffer) {
        lines.forEach((line) => line.resize(width));
      } else {
        lines.replaceWith(reflow(lines, width, cursor.offset.y));
      }
    }
    // What is empty below the cursor goes first, then what is at the top.
    while (lines.length > height && lines.length - 1 > cursor.offset.y && lines[lines.length - 1].getTrimmedLength() == 0) {
      lines.pop();
    }
    lines.limit = max(lines.length, maxScrollBack + height);
    while (lines.length < height) {
      lines.push(BufferLine(width));
    }
    if (cursor.attached) {
      _cursorX = cursor.x;
      _cursorY = max(0, cursor.offset.y - (lines.length - height));
    }
    cursor.dispose();
    _cursorX = min(_cursorX, width - 1);
    _cursorY = min(_cursorY, height - 1);
    lines.limit = maxScrollBack + height;
  }

  static final _separators = ' ()[]{}\',"`'.codeUnits.toSet();

  /// The word at this cell, or the gap between two words.
  BufferRangeLine wordAt(int x, int y) {
    bool isGap(int x, int y) {
      final code = lines[y].getCodePoint(x);
      return code == 0 && (x == 0 || lines[y].getWidth(x - 1) != 2) || _separators.contains(code);
    }

    x = x.clamp(0, viewWidth - 1);
    final kind = isGap(x, y);
    int startX = x, startY = y, endX = x, endY = y;
    while (true) {
      final (nextX, nextY) = startX > 0 ? (startX - 1, startY) : (viewWidth - 1, startY - 1);
      if (nextY < 0 || nextY != startY && !lines[startY].isWrapped || isGap(nextX, nextY) != kind) break;
      (startX, startY) = (nextX, nextY);
    }
    while (true) {
      final (nextX, nextY) = endX < viewWidth - 1 ? (endX + 1, endY) : (0, endY + 1);
      if (nextY >= height || nextY != endY && !lines[nextY].isWrapped || isGap(nextX, nextY) != kind) break;
      (endX, endY) = (nextX, nextY);
    }
    return BufferRangeLine(CellOffset(startX, startY), CellOffset(endX + 1, endY));
  }

  /// The whole line, with the parts that did not fit into the window.
  BufferRangeLine lineAt(int y) {
    int top = y, bottom = y;
    while (top > 0 && lines[top].isWrapped) {
      top--;
    }
    while (bottom < height - 1 && lines[bottom + 1].isWrapped) {
      bottom++;
    }
    return BufferRangeLine(CellOffset(0, top), CellOffset(viewWidth, bottom));
  }

  String getText([BufferRangeLine? range]) {
    range ??= BufferRangeLine(const CellOffset(0, 0), CellOffset(viewWidth, height - 1));
    final text = StringBuffer();
    for (int y = range.begin.y; y <= min(range.end.y, height - 1); y++) {
      final (:start, :end) = range.on(y, viewWidth)!;
      if (y != range.begin.y && !lines[y].isWrapped) text.write('\n');
      text.write(lines[y].getText(start, end));
    }
    return text.toString();
  }

  @override
  String toString() => getText();
}

