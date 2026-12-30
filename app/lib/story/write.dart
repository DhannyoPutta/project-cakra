// What the buttons and keys of a story do to its text. Each gives one change, so that one
// Ctrl-Z takes it back. Knows nothing of widgets.

import 'dart:math';

import 'read.dart' show Range;

/// Puts `insert` in place of the letters from `from` to `to`, and chooses `chosen` then.
typedef Edit = ({int from, int to, String insert, Range chosen});
typedef Way = Edit Function(String text, Range chosen);

/// The text after a change.
String withEdit(String text, Edit edit) => text.replaceRange(edit.from, edit.to, edit.insert);

Range _at(int from, [int? to]) => (from: from, to: to ?? from);

/// Where the letters like this one begin that end here.
int _startOf(String text, int to, String letter) {
  var from = to;
  while (from > 0 && text[from - 1] == letter) {
    from--;
  }
  return from;
}

/// Whether the marks around it are these ones, and not a part of longer ones.
bool _has(String text, Range chosen, String marks) {
  final (:from, :to) = chosen;
  if (from < marks.length || !text.startsWith(marks, from - marks.length) || !text.startsWith(marks, to)) return false;
  final all = from - _startOf(text, from, '*');
  return marks == '**' ? all >= 2 : all.isOdd;
}

final _wordBefore = RegExp(r'(?<![\p{L}\p{N}_])[\p{L}\p{N}_]+$', unicode: true), _wordAfter = RegExp(r'^[\p{L}\p{N}_]*', unicode: true);

/// The word around the cursor, or what is chosen without the spaces at its ends.
Range _wordAt(String text, Range chosen) {
  final (:from, :to) = chosen;
  if (from == to) {
    // No word of people is longer.
    final before = _wordBefore.firstMatch(text.substring(max(0, from - 100), from))?[0]!.length ?? 0;
    final after = _wordAfter.firstMatch(text.substring(to))![0]!.length;
    // Behind the last letter, one goes on to write.
    return (from: from - before, to: to + after);
  }
  final words = text.substring(from, to);
  final start = from + words.length - words.trimLeft().length;
  return (from: start, to: max(start, to - (words.length - words.trimRight().length)));
}

Way _inMarks(String marks) => (text, chosen) {
  final word = _wordAt(text, chosen), size = marks.length;
  final (:from, :to) = word;
  final words = text.substring(from, to);
  final isNone = chosen.from == chosen.to;
  Range cursor(int by) => isNone ? _at(chosen.from + by) : _at(from + by, to + by);
  if (_has(text, word, marks)) return (from: from - size, to: to + size, insert: words, chosen: cursor(-size));
  return (from: from, to: to, insert: marks + words + marks, chosen: cursor(size));
};

final Way bold = _inMarks('**'), italic = _inMarks('*');

/// The whole lines.
Range _linesAt(String text, Range chosen) {
  final end = text.indexOf('\n', chosen.to), start = chosen.from == 0 ? -1 : text.lastIndexOf('\n', chosen.from - 1);
  return (from: start + 1, to: end < 0 ? text.length : end);
}

/// Changes the beginning of each line, and keeps the cursor at the same letters.
Edit _eachLine(String text, Range chosen, List<String> Function(List<String> lines) how) {
  final (:from, :to) = _linesAt(text, chosen);
  final before = text.substring(from, to).split('\n'), after = how(before);
  var (from: first, to: last) = chosen;
  var startOld = from, startNew = from;
  for (final (i, line) in before.indexed) {
    final now = after[i], by = now.length - line.length, old = startOld, start = startNew;
    int? moved(int end) => end >= old && end - old <= line.length ? start + max(0, end - old + by) : null;
    first = moved(chosen.from) ?? first;
    last = moved(chosen.to) ?? last;
    startOld += line.length + 1;
    startNew += now.length + 1;
  }
  return (from: from, to: to, insert: after.join('\n'), chosen: (from: first, to: last));
}

final _level = RegExp(r'^(#{1,6})\s'), _marks = RegExp(r'^#{1,6}\s+');

/// A heading, a smaller one, an even smaller one, and none again.
Edit heading(String text, Range chosen) => _eachLine(text, chosen, (lines) {
  final level = _level.firstMatch(lines[0])?[1]!.length ?? 0, marks = level >= 3 ? '' : '${'#' * (level + 1)} ';
  return [for (final (i, line) in lines.indexed) i > 0 && line.trim().isEmpty ? line : marks + line.replaceFirst(_marks, '')];
});

final _dot = RegExp(r'^(\s*)[-*+]\s+'), _maybeDot = RegExp(r'^(\s*)(?:[-*+]\s+)?');

Edit list(String text, Range chosen) => _eachLine(text, chosen, (lines) {
  bool isEmpty(String line) => lines.length > 1 && line.trim().isEmpty;
  final isList = lines.every((line) => isEmpty(line) || _dot.hasMatch(line));
  return [
    for (final line in lines)
      if (isEmpty(line)) line
      else if (isList) line.replaceFirstMapped(_dot, (found) => found[1]!)
      else line.replaceFirstMapped(_maybeDot, (found) => '${found[1]}- '),
  ];
});

final _address = RegExp(r'^(https?://|mailto:)\S+$');

/// Chooses what is missing: the address, or the words.
Edit link(String text, Range chosen) {
  final (:from, :to) = _wordAt(text, chosen);
  final words = text.substring(from, to);
  if (_address.hasMatch(words)) return (from: from, to: to, insert: '[]($words)', chosen: _at(from + 1));
  final start = from + words.length + 3;
  return (from: from, to: to, insert: '[$words](https://)', chosen: _at(start, start + 'https://'.length));
}

/// Between words it stands in the line. Alone in its line, it is a large one.
Edit equation(String text, Range chosen) {
  final line = _linesAt(text, chosen), words = text.substring(chosen.from, chosen.to);
  final marks = text.substring(line.from, line.to).trim() == words.trim() ? r'$$' : r'$';
  final start = chosen.from + marks.length;
  return (from: chosen.from, to: chosen.to, insert: marks + words + marks, chosen: _at(start, start + words.length));
}

Way value(String name) => (_, chosen) => (from: chosen.from, to: chosen.to, insert: '{$name}', chosen: _at(chosen.from + name.length + 2));

/// In lines of its own, with an empty one before and after it.
Way _block(String words) => (text, chosen) {
  final line = _linesAt(text, chosen);
  // Behind the line where one is, unless there is nothing in it.
  final isEmpty = text.substring(line.from, line.to).trim().isEmpty;
  final (:from, :to) = isEmpty ? line : _at(line.to);
  final breaks = text.substring(0, from).trim().isEmpty ? 0 : max(0, 2 - (from - _startOf(text, from, '\n')));
  var after = 0;
  while (after < 2 && text.startsWith('\n', to + after)) {
    after++;
  }
  final insert = '\n' * breaks + words + '\n' * (2 - after);
  return (from: from, to: to, insert: insert, chosen: _at(from + insert.length + after));
};

/// A card can have such marks in its own text, so there are more of them around it.
String _inFence(String card) {
  final longest = RegExp('`+').allMatches(card).fold(2, (most, marks) => max(most, marks.end - marks.start));
  final marks = '`' * (longest + 1);
  return '${marks}card\n${card.trimRight()}\n$marks';
}

Way card(String text) => _block(_inFence(text));
Way picture(String path) => _block('![]($path)');

/// Another text for a card that is there.
Edit changeCard(Range place, String text) {
  final insert = _inFence(text);
  return (from: place.from, to: place.to, insert: insert, chosen: _at(place.from + insert.length));
}

/// Without it, and without the empty line that it leaves.
Edit without(String text, Range place) {
  var to = place.to;
  while (to < place.to + 2 && text.startsWith('\n', to)) {
    to++;
  }
  return (from: place.from, to: to, insert: '', chosen: _at(place.from));
}

final _item = RegExp(r'^(\s*)([-*+]|(\d{1,9})([.)]))(\s+)');

/// Enter in a list begins the next item, and in an empty one it ends the list. Nothing if
/// this is no list.
Edit? goOn(String text, Range chosen) {
  final line = _linesAt(text, _at(chosen.from)), item = _item.firstMatch(text.substring(line.from, line.to));
  if (item == null || chosen.from < line.from + item.end) return null;
  if (chosen.from == chosen.to && line.to - line.from == item.end) return (from: line.from, to: line.to, insert: '', chosen: _at(line.from));
  final number = item[3], next = number == null ? item[2] : '${int.parse(number) + 1}${item[4]}';
  final insert = '\n${item[1]}$next${item[5]}';
  return (from: chosen.from, to: chosen.to, insert: insert, chosen: _at(chosen.from + insert.length));
}

final _twoSpaces = RegExp('^ {1,2}');

/// Tab in a list, with 1 for further in and -1 for back. Nothing if this is no list.
Edit? shift(String text, Range chosen, int by) {
  final (:from, :to) = _linesAt(text, chosen);
  if (!text.substring(from, to).split('\n').any(_item.hasMatch)) return null;
  return _eachLine(text, chosen, (lines) => [for (final line in lines) by == 1 ? '  $line' : line.replaceFirst(_twoSpaces, '')]);
}
