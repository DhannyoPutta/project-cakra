import 'dart:math' show min;

import 'package:cakrawala_app/xterm/core/buffer/line.dart';
import 'package:cakrawala_app/xterm/utils/circular_buffer.dart';

/// All lines for another width. Lines that were one before they were too long for the window are put together and cut again.
/// The one with the cursor, in line [still], stays, because the shell draws it again itself and counts on it.
List<BufferLine> reflow(IndexAwareCircularBuffer<BufferLine> lines, int width, int still) {
  final result = <BufferLine>[];
  for (int i = 0; i < lines.length; i++) {
    final parts = [lines[i]];
    while (i + 1 < lines.length && lines[i + 1].isWrapped) {
      parts.add(lines[++i]);
    }
    // Most lines are short and stay as they are.
    if (still > i - parts.length && still <= i || parts.length == 1 && parts.single.getTrimmedLength() <= width) {
      result.addAll([for (final part in parts) part..resize(width)]);
    } else {
      result.addAll(_cut(parts, width));
    }
  }
  return result;
}

List<BufferLine> _cut(List<BufferLine> parts, int width) {
  final result = [BufferLine(width, isWrapped: parts.first.isWrapped)];
  int filled = 0;
  for (final part in parts) {
    final length = part.getTrimmedLength();
    final anchors = [...part.anchors];
    int from = 0;
    while (true) {
      int count = min(length - from, width - filled);
      // A wide letter does not fit into the last column.
      if (count > 0 && from + count < length && part.getWidth(from + count - 1) == 2) count--;
      final isLast = from + count >= length;
      result.last.copyFrom(part, from, filled, count);
      for (final anchor in anchors) {
        if (anchor.x >= from && (anchor.x < from + count || isLast)) anchor.reparent(result.last, min(width, filled + anchor.x - from));
      }
      from += count;
      filled += count;
      if (isLast) break;
      result.add(BufferLine(width, isWrapped: true));
      filled = 0;
    }
  }
  return result;
}
