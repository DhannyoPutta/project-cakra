import 'colours.dart';

/// One line. It never changes, so what is known of it can stay until it goes.
class CodeLine {
  CodeLine(this.text);
  final String text;

  /// The colours of its words, once they are known, and what was open before and after them.
  List<Part>? parts;
  String? opened, leftOpen;

  /// How many letters of the code font it is wide.
  late final int cells = cellsIn(text, text.length);

  late final String spaces = RegExp(r'^[ \t]*').stringMatch(text)!;
  bool get isBlank => spaces.length == text.length;

  /// The same line with an `x` for each letter of a text and a space for each one of a comment, so that brackets in them do not count.
  late final String bare = [for (final (text, kind) in parts!) kind == 'comment' ? ' ' * text.length : kind == 'text' ? 'x' * text.length : text].join();

  @override
  String toString() => text;
}

const tabSize = 4;

/// How wide this half of a sign is, if so many cells are before it.
int _cellsOf(int code, int before) {
  if (code == 0x09) return tabSize - before % tabSize;
  if (code < 0x1100 || code >= 0xD800 && code < 0xE000) return 1;
  return code >= 0x1160 && code < 0x2E80 ? 1 : 2;
}

/// How far the first [end] letters go, in letters of the code font.
int cellsIn(String text, int end) {
  int cells = 0;
  for (int i = 0; i < end; i++) {
    cells += _cellsOf(text.codeUnitAt(i), cells);
  }
  return cells;
}

/// How many letters fit into so many cells.
int lettersIn(String text, int cells) {
  int at = 0, before = 0;
  while (at < text.length && before < cells) {
    before += _cellsOf(text.codeUnitAt(at++), before);
  }
  // Not between the two halves of a sign such as 😀.
  if (at > 0 && at < text.length && text.codeUnitAt(at) >= 0xDC00 && text.codeUnitAt(at) < 0xE000) at++;
  return at;
}

class CodeLinePosition implements Comparable<CodeLinePosition> {
  const CodeLinePosition({required this.index, required this.offset});

  /// The line and the letter in it, both from 0.
  final int index, offset;

  @override
  int compareTo(CodeLinePosition other) => index != other.index ? index.compareTo(other.index) : offset.compareTo(other.offset);

  @override
  bool operator ==(Object other) => other is CodeLinePosition && other.index == index && other.offset == offset;

  @override
  int get hashCode => Object.hash(index, offset);

  @override
  String toString() => '$index:$offset';
}

class CodeLineSelection {
  const CodeLineSelection({required this.base, required this.extent});
  const CodeLineSelection.at(CodeLinePosition position) : base = position, extent = position;
  CodeLineSelection.collapsed({required int index, required int offset}) : this.at(CodeLinePosition(index: index, offset: offset));

  /// Where it began, and where the cursor is.
  final CodeLinePosition base, extent;

  CodeLinePosition get start => base.compareTo(extent) <= 0 ? base : extent;
  CodeLinePosition get end => base.compareTo(extent) <= 0 ? extent : base;
  bool get isCollapsed => base == extent;

  @override
  bool operator ==(Object other) => other is CodeLineSelection && other.base == base && other.extent == extent;

  @override
  int get hashCode => Object.hash(base, extent);

  @override
  String toString() => '$base-$extent';
}
