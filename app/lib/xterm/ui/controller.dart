import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:cakrawala_app/xterm/core/buffer/buffer.dart';
import 'package:cakrawala_app/xterm/core/buffer/line.dart';
import 'package:cakrawala_app/xterm/core/buffer/range_line.dart';
import 'package:cakrawala_app/xterm/terminal.dart';

/// What is selected in a terminal, and what is done with it. It holds on to the text while more comes.
class TerminalController extends ChangeNotifier {
  TerminalController(this.terminal);
  final Terminal terminal;

  Buffer? _buffer;
  CellAnchor? _begin;
  CellAnchor? _end;

  BufferRangeLine? get selection {
    final begin = _begin, end = _end;
    if (begin == null || end == null || _buffer != terminal.buffer || !begin.attached || !end.attached) return null;
    final range = BufferRangeLine(begin.offset, end.offset);
    return range.isEmpty ? null : range;
  }

  void select(BufferRangeLine range) {
    _drop();
    _buffer = terminal.buffer;
    _begin = _buffer!.lines[range.begin.y].createAnchor(range.begin.x);
    _end = _buffer!.lines[range.end.y].createAnchor(range.end.x);
    notifyListeners();
  }

  void selectAll() {
    final buffer = terminal.buffer;
    select(buffer.lineAt(0).merge(buffer.lineAt(buffer.height - 1)));
  }

  void clearSelection() {
    if (_begin == null) return;
    _drop();
    notifyListeners();
  }

  void _drop() {
    _begin?.dispose();
    _end?.dispose();
    _begin = _end = null;
  }

  /// Then nothing is selected any more, so that the next Ctrl-C is for the program again.
  Future<void> copy() async {
    final range = selection;
    if (range == null) return;
    final text = terminal.buffer.getText(range);
    clearSelection();
    await Clipboard.setData(ClipboardData(text: text));
  }

  Future<void> paste() async {
    final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    if (text == null || text.isEmpty) return;
    clearSelection();
    terminal.paste(text);
  }
}
