import 'dart:math' show max, min;
import 'dart:typed_data';

import 'package:cakrawala_app/xterm/core/buffer/cell_offset.dart';
import 'package:cakrawala_app/xterm/core/cell.dart';
import 'package:cakrawala_app/xterm/core/cursor.dart';
import 'package:cakrawala_app/xterm/utils/circular_buffer.dart';

const _cellSize = 4;
const _cellForeground = 0;
const _cellBackground = 1;
const _cellAttributes = 2;
const _cellContent = 3;

class BufferLine with IndexedItem {
  BufferLine(this._length, {this.isWrapped = false}) : _data = Uint32List(_length * _cellSize);

  int _length;
  Uint32List _data;

  /// Whether it goes on from the line before.
  bool isWrapped;

  int get length => _length;

  final anchors = <CellAnchor>[];

  /// 0 where nothing was written, and in the second half of a wide letter.
  int getCodePoint(int index) => _data[index * _cellSize + _cellContent] & CellContent.codepointMask;

  int getWidth(int index) => _data[index * _cellSize + _cellContent] >> CellContent.widthShift;

  void getCellData(int index, CellData cell) {
    final offset = index * _cellSize;
    cell.foreground = _data[offset + _cellForeground];
    cell.background = _data[offset + _cellBackground];
    cell.flags = _data[offset + _cellAttributes];
    cell.content = _data[offset + _cellContent];
  }

  void setCell(int index, int char, int width, CursorStyle style) {
    final offset = index * _cellSize;
    _data[offset + _cellForeground] = style.foreground;
    _data[offset + _cellBackground] = style.background;
    _data[offset + _cellAttributes] = style.attrs;
    _data[offset + _cellContent] = char | (width << CellContent.widthShift);
  }

  /// Puts a mark, such as an accent, on the letter that is there.
  void join(int index, int mark) {
    final offset = index * _cellSize + _cellContent;
    if (getCodePoint(index) == 0) return;
    _data[offset] = Joined.of(getCodePoint(index), mark) | (getWidth(index) << CellContent.widthShift);
  }

  /// Only the colour behind it stays.
  void eraseCell(int index, CursorStyle style) {
    final offset = index * _cellSize;
    _data.fillRange(offset, offset + _cellSize, 0);
    _data[offset + _cellBackground] = style.background;
  }

  /// No half of a wide letter stays alone when something is written between them.
  void cut(int index, CursorStyle style) {
    if (index <= 0 || index >= _length || getWidth(index - 1) != 2) return;
    eraseCell(index - 1, style);
    eraseCell(index, style);
  }

  void eraseRange(int start, int end, CursorStyle style) {
    start = max(start, 0);
    end = min(end, _length);
    if (start >= end) return;
    cut(start, style);
    cut(end, style);
    for (int i = start; i < end; i++) {
      eraseCell(i, style);
    }
  }

  /// Takes [count] cells out at [start]. What is behind them moves there.
  void removeCells(int start, int count, CursorStyle style) {
    count = min(count, _length - start);
    if (count <= 0) return;
    cut(start, style);
    cut(start + count, style);
    _data.setRange(start * _cellSize, (_length - count) * _cellSize, _data, (start + count) * _cellSize);
    for (int i = _length - count; i < _length; i++) {
      eraseCell(i, style);
    }
    for (final anchor in [...anchors]) {
      if (anchor.x >= start) anchor.x = max(start, anchor.x - count);
    }
  }

  /// Puts [count] empty cells in at [start].
  void insertCells(int start, int count, CursorStyle style) {
    count = min(count, _length - start);
    if (count <= 0) return;
    cut(start, style);
    cut(_length - count, style);
    _data.setRange((start + count) * _cellSize, _length * _cellSize, _data, start * _cellSize);
    for (int i = start; i < start + count; i++) {
      eraseCell(i, style);
    }
    for (final anchor in [...anchors]) {
      if (anchor.x >= start) anchor.x = min(_length, anchor.x + count);
    }
  }

  void resize(int length) {
    if (length == _length) return;
    final data = Uint32List(length * _cellSize);
    data.setRange(0, min(length, _length) * _cellSize, _data);
    _data = data;
    _length = length;
    if (length > 0 && getWidth(length - 1) == 2) eraseCell(length - 1, CursorStyle());
    for (final anchor in anchors) {
      anchor.x = min(anchor.x, length);
    }
  }

  /// How many cells there are up to the last one with something in it.
  int getTrimmedLength() {
    for (int i = _length - 1; i >= 0; i--) {
      if (getCodePoint(i) != 0) return i + max(1, getWidth(i));
    }
    return 0;
  }

  void copyFrom(BufferLine from, int start, int to, int count) =>
      _data.setRange(to * _cellSize, (to + count) * _cellSize, from._data, start * _cellSize);

  /// What it says between two places. Gaps are spaces, and the empty rest is left out.
  String getText([int start = 0, int? end]) {
    final to = min(end ?? _length, getTrimmedLength());
    final text = StringBuffer();
    for (int i = max(start, 0); i < to; i++) {
      final code = getCodePoint(i);
      if (code != 0) {
        text.write(Joined.textOf(code));
      } else if (i == 0 || getWidth(i - 1) != 2) {
        text.write(' ');
      }
    }
    return text.toString();
  }

  CellAnchor createAnchor(int x) {
    final anchor = CellAnchor._(this, x);
    anchors.add(anchor);
    return anchor;
  }

  @override
  String toString() => getText();
}

/// Holds on to a place in the text while lines come, go and change their width.
class CellAnchor {
  CellAnchor._(this._line, this.x);
  BufferLine? _line;
  int x;

  bool get attached => _line?.attached ?? false;

  CellOffset get offset => CellOffset(x, _line!.index);

  void reparent(BufferLine line, int offset) {
    _line?.anchors.remove(this);
    _line = line..anchors.add(this);
    x = offset;
  }

  void dispose() {
    _line?.anchors.remove(this);
    _line = null;
  }
}
