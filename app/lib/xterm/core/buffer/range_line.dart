import 'package:cakrawala_app/xterm/core/buffer/cell_offset.dart';

/// From one place to another, over whole lines between them.
class BufferRangeLine {
  /// Both can be given in any order.
  BufferRangeLine(CellOffset a, CellOffset b) : begin = a.compareTo(b) <= 0 ? a : b, end = a.compareTo(b) <= 0 ? b : a;

  final CellOffset begin, end;

  bool get isEmpty => begin == end;

  /// What it covers of one line, or null.
  ({int start, int end})? on(int line, int width) {
    if (line < begin.y || line > end.y) return null;
    return (start: line == begin.y ? begin.x : 0, end: line == end.y ? end.x : width);
  }

  BufferRangeLine merge(BufferRangeLine other) => BufferRangeLine(
    begin.compareTo(other.begin) <= 0 ? begin : other.begin,
    end.compareTo(other.end) >= 0 ? end : other.end,
  );

  @override
  String toString() => '$begin to $end';
}
