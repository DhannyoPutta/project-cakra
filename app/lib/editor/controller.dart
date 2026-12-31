import 'dart:math' show max, min;

import 'package:flutter/widgets.dart';

import 'code_line.dart';
import 'colours.dart';
import 'indenting.dart';

/// One change of the text, by the letters before it.
class _Change {
  _Change(this.from, this.removed, this.inserted);
  int from;
  final String removed, inserted;
}

/// What Ctrl-Z takes back at once.
class _Step {
  _Step(this.kind, this.before, this.after);
  final String kind;
  final changes = <_Change>[];
  int before, after;
}

/// How long somebody can stop typing until Ctrl-Z takes it back in two steps.
const _pause = Duration(milliseconds: 500);

/// The text of an editor with its cursor, and what was done to it.
class CodeLineEditingController extends ChangeNotifier {
  CodeLineEditingController.fromText(String text, {this.file = ''}) : language = Language.of(file), lines = _cut(text);

  /// Says what language it is.
  final String file;
  final Language? language;

  /// How far one step goes in.
  int get unit => identical(language, Language.python) ? 4 : 2;

  List<CodeLine> lines;

  static final _end = RegExp(r'\r\n?|\n');
  static List<CodeLine> _cut(String text) => [for (final line in text.split(_end)) CodeLine(line)];

  String? _text;
  String get text => _text ??= lines.join('\n');

  CodeLineSelection _selection = const CodeLineSelection.at(CodeLinePosition(index: 0, offset: 0));
  CodeLineSelection get selection => _selection;
  set selection(CodeLineSelection value) => select(value);

  /// What an input program has not finished, in the line of the cursor.
  TextRange _composing = TextRange.empty;
  TextRange get composing => _composing;
  set composing(TextRange value) {
    if (value == _composing) return;
    _composing = value;
    notifyListeners();
  }

  /// Goes up whenever the cursor should be seen.
  int moves = 0;

  /// Goes up with each change by hand.
  int edits = 0;

  /// Where the words stand that somebody looks for, and which of them they look at.
  List<CodeLineSelection> places = const [];
  int? place;

  /// Goes up whenever that one should be seen.
  int looks = 0;

  void find(List<CodeLineSelection> all) {
    places = all;
    if (place case final at? when at >= all.length) place = null;
    notifyListeners();
  }

  void lookAt(int? at) {
    place = at;
    if (at != null) looks++;
    notifyListeners();
  }

  /// How far it was scrolled when it showed last.
  double top = 0;

  /// Somebody clicked or pressed a key. [column] stays while the cursor goes up and down.
  void select(CodeLineSelection value, {int? column}) {
    _column = column;
    moves++;
    if (value != _selection) _isMoved = true;
    _selection = value;
    _composing = TextRange.empty;
    notifyListeners();
  }

  void moveTo(CodeLinePosition to, {bool isExtending = false, int? column}) => select(CodeLineSelection(base: isExtending ? _selection.base : to, extent: to), column: column);

  CodeLinePosition get _cursor => _selection.extent;
  CodeLinePosition _at(int index, int offset) => CodeLinePosition(index: index, offset: offset);
  CodeLinePosition get end => _at(lines.length - 1, lines.last.text.length);

  /// How many letters are before it in the whole text.
  int offsetOf(CodeLinePosition position) {
    int offset = position.offset;
    for (int i = 0; i < position.index; i++) {
      offset += lines[i].text.length + 1;
    }
    return offset;
  }

  CodeLinePosition _placeOf(int offset) {
    for (int i = 0; i < lines.length; i++) {
      final length = lines[i].text.length;
      if (offset <= length) return _at(i, max(0, offset));
      offset -= length + 1;
    }
    return end;
  }

  String textIn(CodeLinePosition from, CodeLinePosition to) => from.index == to.index
      ? lines[from.index].text.substring(from.offset, to.offset)
      : [lines[from.index].text.substring(from.offset), for (int i = from.index + 1; i < to.index; i++) lines[i].text, lines[to.index].text.substring(0, to.offset)].join('\n');

  String get selectedText => textIn(_selection.start, _selection.end);

  // Colours.

  /// So many lines at the start have their colours.
  int _known = 0;

  /// Colours everything up to this line, as far as it is not done.
  void colourTo(int last) {
    final to = min(last + 1, lines.length);
    if (_known >= to) return;
    String? open = _known == 0 ? null : lines[_known - 1].leftOpen;
    for (; _known < to; _known++) {
      final line = lines[_known];
      if (line.parts == null || line.opened != open) {
        final (parts, left) = language == null ? ([(line.text, null)], null) : language!.colourLine(line.text, open);
        // The other one can be drawn already, with the old colours.
        lines[_known] = CodeLine(line.text)
          ..parts = parts
          ..opened = open
          ..leftOpen = left;
      }
      open = lines[_known].leftOpen;
    }
  }

  /// A line without its texts and comments.
  String bareAt(int index) {
    colourTo(index);
    return lines[index].bare;
  }

  // Changes.

  final _done = <_Step>[], _undone = <_Step>[];
  bool _isMoved = false;
  final _clock = Stopwatch()..start();
  Duration _last = Duration.zero;

  /// Puts [text] there. [kind] is `type`, `delete`, `compose` or `settle`, which go together with the ones before them, or nothing.
  void replace(CodeLinePosition from, CodeLinePosition to, String text, {CodeLineSelection? select, String kind = '', TextRange composing = TextRange.empty}) {
    if (text.contains('\r')) text = text.replaceAll(_end, '\n');
    final before = offsetOf(_selection.extent), change = _Change(offsetOf(from), textIn(from, to), text);
    _put(from, to, text);
    _selection = select ?? CodeLineSelection.at(_placeOf(change.from + text.length));
    _composing = composing;
    if (change.removed != text) {
      final now = _clock.elapsed, last = _done.lastOrNull;
      final joins = last != null && last.kind != '' && kind != '' && _undone.isEmpty &&
          (kind == 'settle' || kind == 'compose' && last.kind == 'compose' && !_isMoved || !_isMoved && now - _last < _pause && _touches(last.changes.last, change));
      if (!joins) _done.add(_Step(kind, before, 0));
      _done.last
        ..changes.add(change)
        ..after = offsetOf(_selection.extent);
      _undone.clear();
      _last = now;
      _isMoved = false;
    }
    _column = null;
    moves++;
    edits++;
    notifyListeners();
  }

  static bool _touches(_Change last, _Change next) => next.from <= last.from + last.inserted.length && next.from + next.removed.length >= last.from;

  void _put(CodeLinePosition from, CodeLinePosition to, String text) {
    final all = lines[from.index].text.substring(0, from.offset) + text + lines[to.index].text.substring(to.offset);
    lines = [...lines.take(from.index), for (final line in all.split('\n')) CodeLine(line), ...lines.skip(to.index + 1)];
    _known = min(_known, from.index);
    _text = null;
  }

  void undo() => _step(_done, _undone, isBack: true);
  void redo() => _step(_undone, _done, isBack: false);

  void _step(List<_Step> from, List<_Step> to, {required bool isBack}) {
    if (from.isEmpty) return;
    final step = from.removeLast();
    for (final change in isBack ? step.changes.reversed : step.changes) {
      final (old, now) = isBack ? (change.inserted, change.removed) : (change.removed, change.inserted);
      _put(_placeOf(change.from), _placeOf(change.from + old.length), now);
    }
    to.add(step);
    edits++;
    _isMoved = true;
    select(CodeLineSelection.at(_placeOf(isBack ? step.before : step.after)));
  }

  /// The file was changed somewhere else. What is the same stays with the cursor, and Ctrl-Z does not take it back.
  void meet(String text) {
    // It comes back after each letter that is typed, and is long.
    if (identical(text, _text)) return;
    text = text.replaceAll(_end, '\n');
    final now = this.text;
    if (now == text) return;
    int start = 0, end = now.length, last = text.length;
    while (start < end && start < last && now.codeUnitAt(start) == text.codeUnitAt(start)) {
      start++;
    }
    while (end > start && last > start && now.codeUnitAt(end - 1) == text.codeUnitAt(last - 1)) {
      end--;
      last--;
    }
    int moved(int at) => at <= start ? at : at >= end ? at + last - end : start;
    final base = moved(offsetOf(_selection.base)), extent = moved(offsetOf(_selection.extent));
    _put(_placeOf(start), _placeOf(end), text.substring(start, last));
    _selection = CodeLineSelection(base: _placeOf(base), extent: _placeOf(extent));
    _composing = TextRange.empty;
    _shift(_done, start, end, last - end, isBack: true);
    _shift(_undone, start, end, last - end, isBack: false);
    _isMoved = true;
    notifyListeners();
  }

  /// What was done stays possible to take back, unless the change from outside went over it.
  static void _shift(List<_Step> steps, int start, int end, int by, {required bool isBack}) {
    for (int i = steps.length - 1; i >= 0; i--) {
      final step = steps[i];
      for (final change in isBack ? step.changes.reversed : step.changes) {
        final (here, there) = isBack ? (change.inserted.length, change.removed.length) : (change.removed.length, change.inserted.length);
        if (end <= change.from) {
          change.from += by;
        } else if (start >= change.from + here) {
          start += there - here;
          end += there - here;
        } else {
          return steps.removeRange(0, i + 1);
        }
      }
      if (step.before >= end) step.before += by;
      if (step.after >= end) step.after += by;
    }
  }

  // Moving.

  /// Where the cursor wants to be while it goes over shorter lines.
  int? _column;

  static final _word = RegExp(r'[\p{Alphabetic}\p{Number}_]', unicode: true);
  static int _groupOf(String letter) => letter.trim().isEmpty ? 0 : _word.hasMatch(letter) ? 1 : 2;

  /// The next letter as people see it, or the end of the next line.
  CodeLinePosition _next(CodeLinePosition from, int step) {
    final line = lines[from.index].text;
    if (step > 0) {
      if (from.offset < line.length) return _at(from.index, from.offset + line.substring(from.offset).characters.first.length);
      return from.index + 1 < lines.length ? _at(from.index + 1, 0) : from;
    }
    if (from.offset > 0) return _at(from.index, from.offset - line.substring(0, from.offset).characters.last.length);
    return from.index > 0 ? _at(from.index - 1, lines[from.index - 1].text.length) : from;
  }

  CodeLinePosition _nextGroup(CodeLinePosition from, int step) {
    final line = lines[from.index].text;
    if (from.offset == (step > 0 ? line.length : 0)) return _next(from, step);
    final letters = (step > 0 ? line.substring(from.offset).characters : line.substring(0, from.offset).characters.toList().reversed).toList();
    int i = 0, offset = from.offset, group = 0;
    for (; i < letters.length; i++) {
      final now = _groupOf(letters[i]);
      if (group != 0 && now != group) break;
      group = now;
      offset += step * letters[i].length;
    }
    return _at(from.index, offset);
  }

  /// The word at this place, or what else is there in one piece.
  CodeLineSelection wordAt(CodeLinePosition at) {
    final line = lines[at.index].text;
    if (line.isEmpty) return CodeLineSelection.at(at);
    final behind = at.offset < line.length, group = _groupOf(behind ? line.substring(at.offset).characters.first : line.characters.last);
    int start = at.offset, end = at.offset;
    for (final letter in line.substring(0, start).characters.toList().reversed.takeWhile((letter) => _groupOf(letter) == group)) {
      start -= letter.length;
    }
    for (final letter in line.substring(end).characters.takeWhile((letter) => _groupOf(letter) == group)) {
      end += letter.length;
    }
    return CodeLineSelection(base: _at(at.index, start), extent: _at(at.index, end));
  }

  CodeLineSelection lineAt(int index) => CodeLineSelection(base: _at(index, 0), extent: index + 1 < lines.length ? _at(index + 1, 0) : _at(index, lines[index].text.length));

  void _goVertically(int by, bool isExtending) {
    final from = isExtending || _selection.isCollapsed ? _cursor : by < 0 ? _selection.start : _selection.end, index = from.index + by;
    final column = _column ?? cellsIn(lines[from.index].text, from.offset);
    final to = index < 0 ? _at(0, 0) : index >= lines.length ? end : _at(index, lettersIn(lines[index].text, column));
    moveTo(to, isExtending: isExtending, column: column);
  }

  CodeLinePosition _startOf(CodeLinePosition from) {
    final line = lines[from.index], first = line.spaces.length;
    return _at(from.index, from.offset == first || line.isBlank && from.offset == 0 ? 0 : first);
  }

  /// The other one of the pair of brackets next to the cursor, with that one.
  (CodeLinePosition, CodeLinePosition)? get brackets {
    if (!_selection.isCollapsed) return null;
    final line = bareAt(_cursor.index), at = _cursor.offset;
    for (final here in [at - 1, at]) {
      if (here < 0 || here >= line.length || !'()[]{}'.contains(line[here])) continue;
      final other = matchOf(this, _at(_cursor.index, here));
      if (other != null) return (_at(_cursor.index, here), other);
    }
    return null;
  }

  // What keys do.

  void delete(int step, {bool isGroup = false}) {
    if (!_selection.isCollapsed) return replace(_selection.start, _selection.end, '', kind: 'delete');
    var to = isGroup ? _nextGroup(_cursor, step) : _next(_cursor, step);
    if (step < 0 && !isGroup && _cursor.offset > 0) {
      // Spaces at the start go together, as they came.
      final line = lines[_cursor.index].text, before = line.substring(0, _cursor.offset);
      if (before.trim().isEmpty && before.endsWith(' ')) {
        final over = cellsIn(before, before.length) % unit;
        int count = 0;
        while (count < (over == 0 ? unit : over) && count < before.length && before[before.length - 1 - count] == ' ') {
          count++;
        }
        to = _at(_cursor.index, _cursor.offset - count);
      }
    }
    final (from, end) = step > 0 ? (_cursor, to) : (to, _cursor);
    replace(from, end, '', kind: 'delete');
  }

  void _deleteTo(CodeLinePosition to) {
    if (!_selection.isCollapsed) to = _selection.base;
    final both = CodeLineSelection(base: _cursor, extent: to);
    replace(both.start, both.end, '', kind: 'delete');
  }

  void insert(String text) => replace(_selection.start, _selection.end, text);

  /// After each typed letter: a line that became an `else:` goes where its `if` is.
  void settleLine() {
    if (!_selection.isCollapsed || _composing.isValid) return;
    final line = lines[_cursor.index], start = startOfTyped(this, _cursor);
    if (start == null || start == line.spaces) return;
    final offset = _cursor.offset + start.length - line.spaces.length;
    replace(_at(_cursor.index, 0), _at(_cursor.index, line.spaces.length), start, kind: 'settle', select: CodeLineSelection.collapsed(index: _cursor.index, offset: offset));
  }

  void newLine() {
    final (:start, :end) = (start: _selection.start, end: _selection.end);
    final at = newLineAt(this, start);
    final line = lines[end.index].text, before = lines[start.index].text.substring(0, start.offset);
    int to = end.offset;
    if (at.last == null) {
      while (to < line.length && line[to].trim().isEmpty) {
        to++;
      }
    }
    final from = before.trim().isEmpty ? _at(start.index, 0) : start;
    replace(from, _at(end.index, to), '\n${at.indent}${at.last == null ? '' : '\n${at.last}'}', select: CodeLineSelection.collapsed(index: start.index + 1, offset: at.indent.length));
  }

  void _blankLine() {
    final index = _selection.end.index, spaces = newLineAt(this, _at(index, lines[index].text.length)).indent;
    replace(_at(index, lines[index].text.length), _at(index, lines[index].text.length), '\n$spaces');
  }

  /// The lines that are chosen. One where only the end of the choice is does not count.
  (int, int) get _chosen {
    final (:start, :end) = (start: _selection.start, end: _selection.end);
    return (start.index, end.offset == 0 && end.index > start.index ? end.index - 1 : end.index);
  }

  /// Other texts for the chosen lines. The cursor stays at its letter.
  void _change(String Function(String line) how) {
    final (first, last) = _chosen;
    final now = [for (int i = first; i <= last; i++) how(lines[i].text)];
    CodeLinePosition moved(CodeLinePosition at) {
      if (at.index < first || at.index > last) return at;
      final before = lines[at.index].text, after = now[at.index - first];
      // From the end, because the changes are at the start.
      final fromEnd = before.length - at.offset;
      return _at(at.index, at.offset == 0 && !_selection.isCollapsed ? 0 : max(0, after.length - fromEnd));
    }

    final select = CodeLineSelection(base: moved(_selection.base), extent: moved(_selection.extent));
    replace(_at(first, 0), _at(last, lines[last].text.length), now.join('\n'), select: select);
  }

  void indent() => _change((line) => ' ' * unit + line);

  void outdent() => _change((line) {
    final spaces = CodeLine(line).spaces;
    return ' ' * max(0, cellsIn(spaces, spaces.length) - unit) + line.substring(spaces.length);
  });

  void _comment() {
    final sign = language?.comment;
    final (first, last) = _chosen;
    if (sign == null) return;
    final all = [for (int i = first; i <= last; i++) if (first == last || !lines[i].isBlank) lines[i]];
    if (all.isEmpty) return;
    if (all.every((line) => line.text.startsWith(sign, line.spaces.length))) {
      return _change((line) => line.replaceFirstMapped(RegExp('^(\\s*)${RegExp.escape(sign)} ?'), (match) => match[1]!));
    }
    final at = all.map((line) => line.spaces.length).reduce(min);
    _change((line) => first != last && line.trim().isEmpty ? line : '${line.substring(0, at)}$sign ${line.substring(at)}');
  }

  void _moveLines(int by) {
    final (first, last) = _chosen;
    if (by < 0 ? first == 0 : last == lines.length - 1) return;
    final block = [for (int i = first; i <= last; i++) lines[i].text], other = lines[by < 0 ? first - 1 : last + 1].text;
    CodeLinePosition moved(CodeLinePosition at) => at.index + by < lines.length ? _at(at.index + by, at.offset) : end;
    final select = CodeLineSelection(base: moved(_selection.base), extent: moved(_selection.extent));
    final from = by < 0 ? first - 1 : first, to = by < 0 ? last : last + 1;
    replace(_at(from, 0), _at(to, lines[to].text.length), (by < 0 ? [...block, other] : [other, ...block]).join('\n'), select: select);
  }

  void _copyLines(int by) {
    final (first, last) = _chosen;
    final down = by > 0 ? last - first + 1 : 0, block = [for (int i = first; i <= last; i++) lines[i].text].join('\n');
    CodeLinePosition moved(CodeLinePosition at) => _at(at.index + down, at.offset);
    replace(_at(first, 0), _at(first, 0), '$block\n', select: CodeLineSelection(base: moved(_selection.base), extent: moved(_selection.extent)));
  }

  void _deleteLines() {
    final (first, last) = _chosen;
    final column = cellsIn(lines[_cursor.index].text, _cursor.offset), isLast = last == lines.length - 1;
    final from = first > 0 && isLast ? _at(first - 1, lines[first - 1].text.length) : _at(first, 0), to = isLast ? end : _at(last + 1, 0);
    replace(from, to, '');
    moveTo(_at(_cursor.index, lettersIn(lines[_cursor.index].text, column)));
  }

  void _swapLetters() {
    final line = lines[_cursor.index].text, at = _cursor.offset;
    if (!_selection.isCollapsed || line.length < 2 || at == 0) return;
    final middle = at == line.length ? _next(_cursor, -1).offset : at, from = _next(_at(_cursor.index, middle), -1).offset, to = _next(_at(_cursor.index, middle), 1).offset;
    replace(_at(_cursor.index, from), _at(_cursor.index, to), line.substring(middle, to) + line.substring(from, middle));
  }

  /// Does what a key stands for, as named in `keys.dart`. [page] is how many lines show.
  void run(String command, {bool isExtending = false, int page = 1}) {
    void go(CodeLinePosition to) => moveTo(to, isExtending: isExtending);
    // Without Shift, the arrow keys go to the end of what is chosen.
    final isLeaving = !isExtending && !_selection.isCollapsed;
    switch (command) {
      case 'left':
        go(isLeaving ? _selection.start : _next(_cursor, -1));
      case 'right':
        go(isLeaving ? _selection.end : _next(_cursor, 1));
      case 'word left':
        go(_nextGroup(_cursor, -1));
      case 'word right':
        go(_nextGroup(_cursor, 1));
      case 'up':
        _goVertically(-1, isExtending);
      case 'down':
        _goVertically(1, isExtending);
      case 'page up':
        _goVertically(-page, isExtending);
      case 'page down':
        _goVertically(page, isExtending);
      case 'line start':
        go(_startOf(_cursor));
      case 'line end':
        go(_at(_cursor.index, lines[_cursor.index].text.length));
      case 'start':
        go(_at(0, 0));
      case 'end':
        go(end);
      case 'bracket':
        if (brackets case (final here, final other)) go(here.offset < _cursor.offset ? _at(other.index, other.offset + 1) : other);
      case 'all':
        select(CodeLineSelection(base: _at(0, 0), extent: end));
      case 'line':
        final (first, last) = _chosen;
        select(CodeLineSelection(base: _at(first, 0), extent: lineAt(last).extent));
      case 'one cursor':
        go(_cursor);
      case 'delete left':
        delete(-1);
      case 'delete right':
        delete(1);
      case 'delete word left':
        delete(-1, isGroup: true);
      case 'delete word right':
        delete(1, isGroup: true);
      case 'delete to start':
        _deleteTo(_cursor.offset == 0 ? _next(_cursor, -1) : _at(_cursor.index, 0));
      case 'delete to end':
        final length = lines[_cursor.index].text.length;
        _deleteTo(_cursor.offset == length ? _next(_cursor, 1) : _at(_cursor.index, length));
      case 'delete lines':
        _deleteLines();
      case 'new line':
        newLine();
      case 'blank line':
        _blankLine();
      case 'split line':
        replace(_selection.start, _selection.end, '\n', select: CodeLineSelection.at(_selection.start));
      case 'swap letters':
        _swapLetters();
      case 'indent':
        indent();
      case 'outdent':
        outdent();
      case 'comment':
        _comment();
      case 'lines up':
        _moveLines(-1);
      case 'lines down':
        _moveLines(1);
      case 'copy lines up':
        _copyLines(-1);
      case 'copy lines down':
        _copyLines(1);
      case 'undo':
        undo();
      case 'redo':
        redo();
    }
  }
}
