// Finds what a story is made of. It is a small part of Markdown, and three things of ours:
// values, cards and equations (`crates/engine/src/stories.rs`). Knows nothing of widgets.
//
// The engine reads the same text when a step gets another name, in `stories/names.rs`. What
// both have to read alike is in `crates/engine/tests/stories.json`.

import 'dart:math';

import 'package:flutter/foundation.dart' show mergeSort;

/// Letters of a text, from the first one to before the last one.
typedef Range = ({int from, int to});

bool isInside(Range inner, Range outer) => inner.from >= outer.from && inner.to <= outer.to;

/// From left to right. What is inside something else comes after it.
sealed class Piece {
  const Piece(this.from, this.to);
  final int from, to;
  Range get range => (from: from, to: to);
}

class Heading extends Piece {
  const Heading(super.from, super.to, this.level);
  final int level;
}

/// `mark` is its dash or number.
class Item extends Piece {
  const Item(super.from, super.to, this.mark, this.number);
  final Range mark;
  final String? number;
}

class Quote extends Piece {
  const Quote(super.from, super.to, this.mark);
  final Range mark;
}

/// A line through the whole width.
class Rule extends Piece {
  const Rule(super.from, super.to);
}

/// With the lines around it.
class CodeBlock extends Piece {
  const CodeBlock(super.from, super.to);
}

/// So many letters at each end only say what it is: `bold`, `italic` or `code`.
class Marked extends Piece {
  const Marked(super.from, super.to, this.look, this.marks);
  final String look;
  final int marks;
}

class Linked extends Piece {
  const Linked(super.from, super.to, this.words, this.address);
  final Range words;
  final String address;
}

/// What comes after this backslash means only itself.
class Backslash extends Piece {
  const Backslash(super.from, super.to);
}

/// What is no text, and what the app shows itself. `kind` is `value`, `equation`, `card` or `picture`.
sealed class Inset extends Piece {
  const Inset(super.from, super.to);
  String get kind;
}

/// A step, or one of its results, such as `forecast.cups`.
class ValueInset extends Inset {
  const ValueInset(super.from, super.to, this.name);
  final String name;
  @override
  String get kind => 'value';
}

class EquationInset extends Inset {
  const EquationInset(super.from, super.to, this.text, {required this.isBlock});
  final String text;
  final bool isBlock;
  @override
  String get kind => 'equation';
}

/// `inner` is where its text is.
class CardInset extends Inset {
  const CardInset(super.from, super.to, this.text, this.inner);
  final String text;
  final Range inner;
  @override
  String get kind => 'card';
}

class PictureInset extends Inset {
  const PictureInset(super.from, super.to, this.words, this.address);
  final String words, address;
  @override
  String get kind => 'picture';
}

final _fence = RegExp(r'^(`{3,}|~{3,})(.*)$', dotAll: true);

List<Piece> read(String text) {
  final pieces = <Piece>[], lines = _linesOf(text);
  for (var at = 0; at < lines.length; at++) {
    final line = lines[at], bare = line.text.trim();
    ({bool isClosed, int line}) last(bool Function(String bare) isEnd) {
      var end = at + 1;
      while (end < lines.length && !isEnd(lines[end].text.trim())) {
        end++;
      }
      return (isClosed: end < lines.length, line: min(end, lines.length - 1));
    }

    final fence = _fence.firstMatch(bare);
    if (fence != null && !(fence[1]!.startsWith('`') && fence[2]!.contains('`'))) {
      final marks = fence[1]!;
      final end = last((bare) => bare.startsWith(marks) && bare == marks[0] * bare.length);
      final to = lines[end.line].to;
      if (fence[2]!.trim() == 'card' && end.isClosed) {
        final from = min(line.to + 1, to);
        final inner = (from: from, to: max(from, lines[end.line].from));
        pieces.add(CardInset(line.from, to, text.substring(inner.from, inner.to), inner));
      } else {
        pieces.add(CodeBlock(line.from, to));
      }
      at = end.line;
      continue;
    }
    if (bare.startsWith(r'$$') && !bare.contains(r'$$', 2)) {
      final end = last((bare) => bare.endsWith(r'$$')), to = lines[end.line].to;
      if (end.isClosed) {
        final whole = text.substring(line.from, to).trim();
        pieces.add(EquationInset(line.from, to, whole.substring(2, whole.length - 2).trim(), isBlock: true));
      } else {
        pieces.add(CodeBlock(line.from, to));
      }
      at = end.line;
      continue;
    }
    pieces.addAll(_lineOf(line));
  }
  return pieces;
}

typedef _Line = ({int from, int to, String text});

List<_Line> _linesOf(String text) {
  var from = 0;
  return [
    for (final line in text.split('\n')) (from: from, to: (from += line.length + 1) - 1, text: line),
  ];
}

final _ruleStart = RegExp(r'^\s{0,3}[-*_]'), _rule = RegExp(r'^([-*_])\1{2,}$'), _spaces = RegExp(r'\s+');
final _heading = RegExp(r'^(#{1,6})(\s+|$)'), _item = RegExp(r'^(\s*)([-*+]|\d{1,9}[.)])\s+'), _quote = RegExp(r'^\s{0,3}>\s?');

List<Piece> _lineOf(_Line line) {
  final (:from, :to, :text) = line;
  List<Piece> inside(int after) => _Words(text, from).read(after);
  if (_ruleStart.hasMatch(text) && _rule.hasMatch(text.replaceAll(_spaces, ''))) return [Rule(from, to)];
  final heading = _heading.firstMatch(text);
  if (heading != null) return [Heading(from, to, heading[1]!.length), ...inside(heading.end)];
  final item = _item.firstMatch(text);
  if (item != null) {
    final start = from + item[1]!.length, mark = item[2]!;
    return [Item(from, to, (from: start, to: start + mark.length), mark.length > 1 ? mark : null), ...inside(item.end)];
  }
  final quote = _quote.firstMatch(text);
  if (quote != null) return [Quote(from, to, (from: from, to: from + quote.end)), ...inside(quote.end)];
  return inside(0);
}

const _name = '[a-z][a-z0-9_]*';
final _value = RegExp('\\{($_name(?:\\.$_name)?)\\}');
final _link = RegExp(r'(!?)\[((?:\\.|[^[\]\\])*)\]\(\s*(?:([^()\s]+)\s*)?\)', dotAll: true);
final _address = RegExp(r'''https?://[^\s<>()[\]{}"'`]+''');
final _sign = RegExp(r'[!-/:-@[-`{-~]');
final _space = RegExp(r'\s'), _word = RegExp(r'\w'), _digit = RegExp(r'\d');

/// More of them at once are no text for people.
const _mostOpen = 100;

/// The stars or lines of bold and slanted words that did not end yet.
typedef _Open = ({int at, String mark, int size});

/// The words of one line, which begins at `start` in the whole text.
class _Words {
  _Words(this.text, this.start) : bareFrom = text.length - text.trimLeft().length, bareTo = text.trimRight().length;
  final String text;
  final int start;

  /// Without the spaces at its ends.
  final int bareFrom, bareTo;
  final pieces = <Piece>[];
  final open = <_Open>[];

  /// What has no end further on, so that nobody looks for it again and again.
  final endless = <String>{};

  /// The letter there, or nothing outside of the text.
  String at(int place) => place >= 0 && place < text.length ? text[place] : '';

  int find(String what, int from) => from > text.length ? -1 : text.indexOf(what, from);

  int runAt(int from) {
    var end = from + 1;
    while (end < text.length && text[end] == text[from]) {
      end++;
    }
    return end - from;
  }

  int? once(String what, int? Function() find) {
    if (endless.contains(what)) return null;
    final found = find();
    if (found == null) endless.add(what);
    return found;
  }

  List<Piece> read(int from) {
    var place = from;
    while (place < text.length) {
      place = _next(place);
    }
    mergeSort(pieces, compare: (a, b) => a.from != b.from ? a.from - b.from : b.to - a.to);
    return pieces;
  }

  /// Reads what is at this place, and gives where to go on.
  int _next(int here) {
    final from = start + here;
    switch (text[here]) {
      case r'\':
        final isSign = _sign.hasMatch(at(here + 1));
        if (isSign) pieces.add(Backslash(from, from + 1));
        return here + (isSign ? 2 : 1);
      case '`':
        final marks = runAt(here), end = once('`' * marks, () => _codeUntil(here, marks));
        if (end != null) pieces.add(Marked(from, start + end, 'code', marks));
        return end ?? here + marks;
      case r'$':
        // A space behind it says nothing about the next one.
        if (_space.hasMatch(at(here + 1))) return here + 1;
        final marks = at(here + 1) == r'$' ? 2 : 1;
        final end = once(r'$' * marks, () => _equationUntil(here, marks));
        if (end == null) return here + 1;
        final isBlock = marks == 2 && here == bareFrom && end == bareTo;
        final inner = text.substring(here + marks, end - marks).trim();
        pieces.add(isBlock ? EquationInset(start, start + text.length, inner, isBlock: true) : EquationInset(from, start + end, inner, isBlock: false));
        return end;
      case ']' when at(here + 1) == '(':
        return once(')', () => switch (text.indexOf(')', here)) { < 0 => null, final end => end + 1 }) ?? here + 1;
      case '[' || '!' when text[here] == '[' || at(here + 1) == '[':
        final link = _link.matchAsPrefix(text, here);
        if (link == null) return here + 1;
        final words = link[2]!, address = link[3] ?? '';
        if (link[1]!.isNotEmpty) {
          pieces.add(PictureInset(from, start + link.end, words, address));
          return link.end;
        }
        pieces.add(Linked(from, start + link.end, (from: from + 1, to: from + 1 + words.length), address));
        return here + 1;
      case '{':
        final value = _value.matchAsPrefix(text, here);
        if (value == null) return here + 1;
        pieces.add(ValueInset(from, start + value.end, value[1]!));
        return value.end;
      case '*' || '_':
        final size = runAt(here);
        _emphasis(here, size);
        return here + size;
      case 'h' when !_word.hasMatch(at(here - 1)):
        final address = _address.matchAsPrefix(text, here);
        if (address == null) return here + 1;
        // The end of a sentence does not belong to it.
        var end = address.end;
        while ('.,:;!?*_'.contains(text[end - 1])) {
          end--;
        }
        pieces.add(Linked(from, start + end, (from: from, to: start + end), text.substring(here, end)));
        return end;
      default:
        return here + 1;
    }
  }

  /// Where the code ends that begins here with so many marks.
  int? _codeUntil(int here, int marks) {
    for (var end = here + marks; ;) {
      end = find('`', end);
      if (end < 0) return null;
      final run = runAt(end);
      end += run;
      if (run == marks) return end;
    }
  }

  /// Where the equation ends that begins here. The rules for one `$` are those of Pandoc, so
  /// that amounts of money are none.
  int? _equationUntil(int here, int marks) {
    if (marks == 2) {
      final end = find(r'$$', here + 2);
      return end < 0 ? null : end + 2;
    }
    for (var end = find(r'$', here + 2); end >= 0; end = find(r'$', end + 1)) {
      final before = text[end - 1];
      if (before != r'\' && !_space.hasMatch(before) && !_digit.hasMatch(at(end + 1))) return end + 1;
    }
    return null;
  }

  /// Stars and lines can begin and end bold and slanted words at the same place.
  void _emphasis(int here, int size) {
    final mark = text[here], before = at(here - 1), after = at(here + size);
    bool isSpace(String letter) => letter.isEmpty || _space.hasMatch(letter);
    // In `a_name` they are only a part of it.
    if (mark == '_' && _word.hasMatch(before) && _word.hasMatch(after)) return;
    var left = size;
    if (!isSpace(before)) {
      while (left > 0) {
        final place = open.lastIndexWhere((one) => one.mark == mark && one.size <= left);
        if (place < 0) break;
        final one = open[place];
        open.length = place;
        pieces.add(Marked(start + one.at, start + here + size - left + one.size, one.size == 2 ? 'bold' : 'italic', one.size));
        left -= one.size;
      }
    }
    if (left == 0 || isSpace(after) || (mark == '_' && _word.hasMatch(before))) return;
    for (var from = here + size - left; left > 0;) {
      final size = left >= 2 ? 2 : 1;
      if (open.length == _mostOpen) open.removeAt(0);
      open.add((at: from, mark: mark, size: size));
      from += size;
      left -= size;
    }
  }
}
