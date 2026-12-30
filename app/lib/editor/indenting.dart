// Where the next line starts, and which bracket belongs to which, as in CodeMirror.

import 'dart:math' show max;

import 'code_line.dart';
import 'colours.dart';
import 'controller.dart';

const _pairs = {'(': ')', '[': ']', '{': '}'};

/// The bracket that belongs to the one at this place.
CodeLinePosition? matchOf(CodeLineEditingController code, CodeLinePosition at) {
  final sign = code.bareAt(at.index)[at.offset], isOpening = _pairs.containsKey(sign), step = isOpening ? 1 : -1;
  final other = isOpening ? _pairs[sign]! : _pairs.entries.firstWhere((pair) => pair.value == sign).key;
  // Nobody sees one that is further away.
  int depth = 0, left = 10000;
  for (int y = at.index; y >= 0 && y < code.lines.length; y += step) {
    final line = code.bareAt(y);
    for (int x = y == at.index ? at.offset : isOpening ? 0 : line.length - 1; x >= 0 && x < line.length; x += step) {
      if (line[x] == sign) depth++;
      if (line[x] == other && --depth == 0) return CodeLinePosition(index: y, offset: x);
      if (left-- == 0) return null;
    }
  }
  return null;
}

/// These never stand in brackets, so one that is still open above them was forgotten.
final _statement = RegExp(r'^\s*(?:async\s+)?(?:def|class|return|import|with|while|try|raise|global|pass)\b');

/// The last bracket that is still open at this place, and the line where its statement began.
({CodeLinePosition? open, int first}) _around(CodeLineEditingController code, CodeLinePosition at) {
  int depth = 0;
  int? first;
  for (int y = at.index; y >= 0; y--) {
    final line = code.bareAt(y);
    for (int x = (y == at.index ? at.offset : line.length) - 1; x >= 0; x--) {
      if (_pairs.containsValue(line[x])) depth++;
      if (_pairs.containsKey(line[x]) && depth-- == 0) return (open: CodeLinePosition(index: y, offset: x), first: y);
    }
    if (depth == 0) first ??= y;
    if (first != null && _statement.hasMatch(line)) break;
  }
  return (open: null, first: first ?? at.index);
}

/// How far the line starts, in letters of the code font.
int _startOf(CodeLine line) => cellsIn(line.spaces, line.spaces.length);

/// In brackets, the lines stand below the first thing in them, or one step further than their line.
int _inBrackets(CodeLineEditingController code, CodeLinePosition open, String after) {
  final line = code.lines[open.index], bare = code.bareAt(open.index), closes = after.startsWith(_pairs[bare[open.offset]]!);
  final rest = bare.substring(open.offset + 1), isHeld = rest.trim().isNotEmpty && (code.language != Language.r || bare[open.offset] != '{');
  if (!isHeld) return _startOf(line) + (closes ? 0 : code.unit);
  return cellsIn(line.text, closes ? open.offset : open.offset + 1 + rest.length - rest.trimLeft().length);
}

final _begins = RegExp(r'^\s*(?:async\s+)?(?:def|class|if|elif|else|for|while|with|try|except|finally|match|case)\b');

int _afterPython(CodeLineEditingController code, CodeLinePosition at, String after) {
  final (:open, :first) = _around(code, at);
  if (open != null) return _inBrackets(code, open, after);
  final isBlock = code.bareAt(at.index).substring(0, at.offset).trimRight().endsWith(':') && _begins.hasMatch(code.bareAt(first));
  return _startOf(code.lines[first]) + (isBlock ? code.unit : 0);
}

int _afterSql(CodeLineEditingController code, CodeLinePosition at) {
  // From the last statement that has its end.
  int from = at.index, offset = -1;
  for (; from >= 0; from--) {
    final line = code.bareAt(from);
    offset = (from == at.index ? line.substring(0, at.offset) : line).lastIndexOf(';');
    if (offset >= 0) break;
  }
  int depth = 0;
  int? first;
  for (int y = max(0, from); y <= at.index; y++) {
    final line = code.bareAt(y);
    for (int x = y == from ? offset + 1 : 0; x < (y == at.index ? at.offset : line.length); x++) {
      if (line[x].trim().isEmpty) continue;
      first ??= y;
      if (line[x] == '(') depth++;
      if (line[x] == ')') depth--;
    }
  }
  if (first == null) return 0;
  bool isInside = depth > 0 || code.bareAt(at.index).substring(at.offset).trim().isNotEmpty;
  for (int y = at.index + 1; !isInside && y < code.lines.length; y++) {
    isInside = code.bareAt(y).trim().isNotEmpty;
  }
  return isInside ? _startOf(code.lines[first]) + code.unit : 0;
}

final _goIn = {Language.sql, Language.python, Language.r};

/// How a new line starts there. Between two brackets it is two lines, and [last] is how the second one starts.
({String indent, String? last}) newLineAt(CodeLineEditingController code, CodeLinePosition at) {
  final bare = code.bareAt(at.index), line = code.lines[at.index], own = _startOf(line);
  if (at.offset > 0 && at.offset < bare.length && _pairs[bare[at.offset - 1]] == bare[at.offset]) {
    return (indent: ' ' * (own + (_goIn.contains(code.language) ? code.unit : 0)), last: ' ' * own);
  }
  final after = bare.substring(at.offset).trimLeft(), isLong = line.opened != null || line.leftOpen != null;
  int startOf() {
    if (isLong) return own;
    if (code.language == Language.sql) return _afterSql(code, at);
    if (bare.substring(0, at.offset).trim().isEmpty) return own;
    if (code.language == Language.python) return _afterPython(code, at, after);
    if (code.language != Language.r) return own;
    final open = _around(code, at).open;
    return open == null ? 0 : _inBrackets(code, open, after);
  }

  return (indent: ' ' * startOf(), last: null);
}

final _goesOut = RegExp(r'^\s*(?:(else:|elif |except[ :]|finally:)|([)\]}]))$');
final _pairOf = {
  'else:': RegExp(r'^\s*(?:async\s+)?(?:if|elif|for|while|except|try)\b'), 'elif ': RegExp(r'^\s*(?:if|elif)\b'), 'finally:': RegExp(r'^\s*(?:try|except|else)\b'),
};

/// Where a line belongs that just became an `else:` or got the bracket at its end. Nothing for others.
String? startOfTyped(CodeLineEditingController code, CodeLinePosition at) {
  final language = code.language, found = _goesOut.firstMatch(code.bareAt(at.index).substring(0, at.offset));
  if (found == null || language != Language.python && language != Language.r) return null;
  final word = found[1], here = CodeLinePosition(index: at.index, offset: at.offset - 1);
  if (word == null) return switch (_around(code, here).open) { null => null, final open => ' ' * _inBrackets(code, open, found[2]!) };
  if (language != Language.python) return null;
  int within = _startOf(code.lines[at.index]) + 1;
  for (int y = at.index - 1; y >= 0; y--) {
    final line = code.bareAt(y), start = _startOf(code.lines[y]);
    if (line.trim().isEmpty || start >= within) continue;
    within = start;
    if ((_pairOf[word] ?? RegExp(r'^\s*(?:try|except)\b')).hasMatch(line)) return ' ' * start;
  }
  return null;
}
