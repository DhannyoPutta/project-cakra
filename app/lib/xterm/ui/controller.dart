import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:cakrawala_app/system/system.dart';
import 'package:cakrawala_app/xterm/core/buffer/buffer.dart';
import 'package:cakrawala_app/xterm/core/buffer/cell_offset.dart';
import 'package:cakrawala_app/xterm/core/buffer/line.dart';
import 'package:cakrawala_app/xterm/core/buffer/range_line.dart';
import 'package:cakrawala_app/xterm/core/cell.dart';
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
    if (text != null && text.isNotEmpty) give(text);
  }

  /// So that the middle button can paste it, here or in another program. That stays so when the mark goes away.
  void keep() {
    if (selection case final range?) system.keepMarked(terminal.buffer.getText(range));
  }

  Future<void> pasteMarked() async {
    final text = await system.marked();
    if (text != null && text.isNotEmpty) give(text);
  }

  /// Where the words stand that somebody looks for, and which of them they look at. A line is counted with those
  /// that were dropped since, so it stays the same while more comes.
  List<BufferRangeLine> places = const [];
  int? place;

  static final _any = RegExp('');

  /// Looks in all lines. One that is too long for the screen is one all the same.
  void findAll(RegExp words) {
    final buffer = terminal.buffer, lines = buffer.lines, dropped = lines.dropped, all = <BufferRangeLine>[];
    final text = StringBuffer();
    // The cell of each letter, and the one behind the last.
    final cells = <CellOffset>[];
    for (int y = 0; words != _any && y < buffer.height; y++) {
      final line = lines[y], isWhole = y + 1 >= buffer.height || !lines[y + 1].isWrapped, last = isWhole ? line.getTrimmedLength() : line.length;
      for (int x = 0; x < last; x++) {
        final code = line.getCodePoint(x);
        if (code == 0 && x > 0 && line.getWidth(x - 1) == 2) continue;
        final letter = code == 0 ? ' ' : Joined.textOf(code);
        text.write(letter);
        for (int i = 0; i < letter.length; i++) {
          cells.add(CellOffset(x, y + dropped));
        }
      }
      if (!isWhole) continue;
      if (text.isNotEmpty) {
        for (final found in words.allMatches(text.toString())) {
          final end = cells[found.end - 1];
          all.add(BufferRangeLine(cells[found.start], CellOffset(end.x + (lines[end.y - dropped].getWidth(end.x) == 2 ? 2 : 1), end.y)));
        }
      }
      text.clear();
      cells.clear();
    }
    places = all;
    if (place case final at? when at >= all.length) place = null;
    notifyListeners();
  }

  void forgetPlaces() => findAll(_any);

  void lookAt(int? at) {
    if (at == place) return;
    place = at;
    notifyListeners();
  }

  String? _asked;

  /// So many lines wait for an answer, because each of them would run at once.
  int waiting = 0;

  /// Text that somebody did not type letter by letter.
  void give(String text) {
    clearSelection();
    waiting = terminal.linesAtOnce(text);
    if (waiting == 0) return terminal.paste(text);
    _asked = text;
    notifyListeners();
  }

  void answer({required bool isYes}) {
    final text = _asked;
    if (text == null) return;
    forget();
    notifyListeners();
    if (isYes) terminal.paste(text);
  }

  /// Nobody sees the question any more.
  void forget() {
    _asked = null;
    waiting = 0;
  }
}
