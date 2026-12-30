// What a story looks like: which letters are hidden, how the others look, and where something
// else stands instead of them. Knows nothing of widgets.

import 'dart:math';

import 'package:flutter/foundation.dart' show mergeSort;

import 'read.dart';

/// Something about some letters of the text.
sealed class Mark {
  const Mark(this.from, this.to);
  final int from, to;
}

/// Nobody sees these letters.
class Hidden extends Mark {
  const Hidden(super.from, super.to);
}

/// `look` is `bold`, `italic`, `code`, `link`, `faint`, or `raw` for letters that only say what something is.
class Looks extends Mark {
  const Looks(super.from, super.to, this.look, {this.about, this.address});
  final String look;

  /// What shows beside the pointer.
  final String? about;

  /// What opens with Ctrl and a click.
  final String? address;
}

/// This sign stands instead of the letters.
class Sign extends Mark {
  const Sign(super.from, super.to, this.sign);
  final String sign;
}

/// Whole lines. `look` is `heading-1` to `heading-3`, `item`, `quote`, `rule` or `code-block`.
class LineLook extends Mark {
  const LineLook(super.from, super.to, this.look);
  final String look;
}

/// Here stands the inset with this key. The arrow keys go into a block, unless they pass it.
class Put extends Mark {
  const Put(super.from, super.to, this.key, {required this.isBlock, required this.isPassed});
  final String key;
  final bool isBlock, isPassed;
}

typedef Drawing = ({List<Mark> marks, Map<String, Inset> insets});

/// A story from somebody else can have any number of them, and each one costs time.
const _most = {'value': 1000, 'equation': 1000, 'card': 100, 'picture': 100};

/// `chosen` is what is chosen in the text, or nothing if nobody works in it. The letters around
/// it show as they are, so that one can change them.
Drawing draw(List<Piece> pieces, Range? chosen, bool Function(String name) isValue) {
  final marks = <Mark>[], insets = <String, Inset>{}, counts = <String, int>{};
  bool isTouched(int from, int to) => chosen != null && chosen.from <= to && chosen.to >= from;
  void hide(int from, int to) => from < to ? marks.add(Hidden(from, to)) : null;
  void put(Inset inset, {bool isBlock = false}) {
    final Inset(:from, :to, :kind) = inset;
    final many = (counts[kind] ?? 0) + 1;
    if (many > _most[kind]!) return;
    counts[kind] = many;
    final key = '$kind $many', isShown = isTouched(from, to);
    insets[key] = inset;
    // What one writes is above what comes of it. A value says enough by its name.
    // A chart has a form, so the arrow keys do not have to go through its text.
    if (!isShown || isBlock) marks.add(Put(isShown ? to : from, to, key, isBlock: isBlock, isPassed: inset is CardInset));
    if (isShown) marks.add(Looks(from, to, 'raw'));
  }

  for (final piece in pieces) {
    final Piece(:from, :to) = piece;
    final isHere = isTouched(from, to);
    switch (piece) {
      case Heading(:final level):
        marks.add(LineLook(from, to, 'heading-${min(level, 3)}'));
        // Together with the space behind them.
        isHere ? marks.add(Looks(from, from + level, 'faint')) : hide(from, min(from + level + 1, to));
      case Item(:final mark, :final number):
        marks.add(LineLook(from, to, 'item'));
        if (number != null) {
          marks.add(Looks(mark.from, mark.to, 'faint'));
        } else if (!isTouched(mark.from, mark.to)) {
          marks.add(Sign(mark.from, mark.to, '•'));
        }
      case Quote(:final mark):
        marks.add(LineLook(from, to, 'quote'));
        if (!isHere) hide(mark.from, mark.to);
      case Rule():
        if (isHere) break;
        marks.add(LineLook(from, to, 'rule'));
        hide(from, to);
      case CodeBlock():
        marks.add(LineLook(from, to, 'code-block'));
      case Marked(marks: final size, :final look):
        marks.add(Looks(from, to, look));
        if (isHere) break;
        hide(from, from + size);
        hide(to - size, to);
      case Linked(:final words):
        final address = webAddress(piece.address);
        marks.add(address == null
            ? Looks(words.from, words.to, 'raw')
            : Looks(words.from, words.to, 'link', about: 'Ctrl-click opens $address', address: address));
        if (isHere || words.from == words.to) break;
        hide(from, words.from);
        hide(words.to, to);
      case Backslash():
        if (!isTouched(from, to + 1)) hide(from, to);
      case ValueInset(:final name):
        // Braces can also be only braces.
        if (name.contains('.') || isValue(name)) put(piece);
      case EquationInset(:final isBlock):
        put(piece, isBlock: isBlock);
      case CardInset():
        put(piece, isBlock: true);
      case PictureInset():
        put(piece);
    }
  }
  return (marks: marks, insets: insets);
}

/// One line of the story, or something that has its own lines. What `parts` say comes after each
/// other. `looks` are those of whole lines.
class Block {
  const Block(this.from, this.to, this.looks, this.parts);
  final int from, to;
  final Set<String> looks;
  final List<Part> parts;

  /// The key of the inset that is all of it.
  String? get inset => switch (parts) { [InsetPart(isBlock: true, :final key)] => key, _ => null };
}

sealed class Part {
  const Part(this.from, this.to);

  /// Where it is in the text. What shows can have other letters than that, or none.
  final int from, to;
}

/// `looks` are those of `Looks`.
class WordsPart extends Part {
  const WordsPart(super.from, super.to, this.text, this.looks, {this.about, this.address});
  final String text;
  final Set<String> looks;
  final String? about, address;
}

/// The sign of a list.
class SignPart extends Part {
  const SignPart(super.from, super.to, this.sign);
  final String sign;
}

class InsetPart extends Part {
  const InsetPart(super.from, super.to, this.key, {required this.isBlock});
  final String key;
  final bool isBlock;
}

/// The story as lines from top to bottom. What is hidden is in none of them.
List<Block> blocksOf(String text, Drawing drawing) {
  final marks = [...drawing.marks];
  mergeSort(marks, compare: (a, b) => a.from - b.from);
  final blocks = <Block>[], next = <Put>[];
  // Those that begin before this line and can reach into it.
  var running = <Mark>[], at = 0, from = 0;
  while (from <= text.length) {
    final end = text.indexOf('\n', from), to = end < 0 ? text.length : end;
    while (at < marks.length && marks[at].from <= to) {
      running.add(marks[at++]);
    }
    final own = running;
    running = [for (final mark in running) if (mark.to > to) mark];
    // What has its own lines begins with one, or stands below the last of its text.
    final block = own.whereType<Put>().where((put) => put.isBlock && put.from < put.to).firstOrNull;
    if (block != null) {
      blocks.add(_blockOf(block));
      running.remove(block);
      final after = text.indexOf('\n', block.to);
      from = after < 0 ? text.length + 1 : after + 1;
      continue;
    }
    next.addAll([for (final put in own.whereType<Put>()) if (put.isBlock) put]);
    blocks.add(Block(from, to, {for (final mark in own.whereType<LineLook>()) if (mark.from <= to) mark.look}, _partsOf(text, from, to, own)));
    blocks.addAll(next.map(_blockOf));
    next.clear();
    from = to + 1;
  }
  return blocks;
}

Block _blockOf(Put put) => Block(put.from, put.to, const {}, [InsetPart(put.from, put.to, put.key, isBlock: true)]);

List<Part> _partsOf(String text, int from, int to, List<Mark> marks) {
  final parts = <Part>[];
  final looks = [for (final mark in marks) if (mark is Looks && mark.from < mark.to) mark];
  final cuts = [for (final mark in marks) if (mark is Hidden || mark is Sign || (mark is Put && !mark.isBlock)) mark];
  final edges = {for (final mark in looks) ...[mark.from, mark.to]}.where((edge) => edge > from && edge < to).toList()..sort();
  var place = from, atEdge = 0, atLook = 0, open = <Looks>[];
  void words(int until) {
    while (place < until) {
      while (atEdge < edges.length && edges[atEdge] <= place) {
        atEdge++;
      }
      final end = atEdge < edges.length ? min(edges[atEdge], until) : until, here = place;
      open = [for (final look in open) if (look.to > here) look];
      while (atLook < looks.length && looks[atLook].from <= here) {
        final look = looks[atLook++];
        if (look.to > here) open.add(look);
      }
      final link = open.where((look) => look.address != null).lastOrNull;
      parts.add(WordsPart(here, end, text.substring(here, end), {for (final look in open) look.look}, about: link?.about, address: link?.address));
      place = end;
    }
  }

  for (final cut in cuts) {
    if (cut.to <= place) continue;
    words(min(max(cut.from, place), to));
    // What is within something else that does not show, does not show either.
    if (cut is Sign) parts.add(SignPart(cut.from, cut.to, cut.sign));
    if (cut is Put) parts.add(InsetPart(cut.from, cut.to, cut.key, isBlock: false));
    place = min(cut.to, to);
  }
  words(to);
  return parts;
}

final _scheme = RegExp(r'^(https?://|mailto:)[^\s]+$', caseSensitive: false), _host = RegExp(r'^([a-z0-9._~-]+|\[[0-9a-f:.]+\])$');

/// The address as a browser reads it, in plain letters: others can look like another page.
/// Nothing else is ever opened, such as something that would run.
String? webAddress(String address) {
  final uri = _scheme.hasMatch(address) ? Uri.tryParse(address) : null;
  if (uri == null) return null;
  if (uri.scheme == 'mailto') return '$uri';
  final host = _plainHost(uri.host);
  if (host == null) return null;
  return '${uri.replace(host: host, path: uri.path.isEmpty ? '/' : uri.path)}';
}

String? _plainHost(String host) {
  try {
    final plain = Uri.decodeComponent(host).toLowerCase().split('.').map((part) => part.runes.every((letter) => letter < 128) ? part : 'xn--${_inPlainLetters(part)}').join('.');
    return _host.hasMatch(plain) ? plain : null;
  } on Object {
    return null;
  }
}

/// How names of computers with other letters are written (RFC 3492).
String _inPlainLetters(String part) {
  const base = 36, least = 1, most = 26;
  String digit(int value) => String.fromCharCode(value < 26 ? value + 97 : value + 22);
  int adapt(int delta, int many, {required bool isFirst}) {
    var left = isFirst ? delta ~/ 700 : delta ~/ 2, steps = 0;
    left += left ~/ many;
    for (; left > (base - least) * most ~/ 2; steps += base) {
      left ~/= base - least;
    }
    return steps + base * left ~/ (left + 38);
  }

  final letters = part.runes.toList(), plain = [for (final letter in letters) if (letter < 128) letter];
  final written = StringBuffer(String.fromCharCodes(plain));
  if (plain.isNotEmpty) written.write('-');
  var done = plain.length, now = 128, delta = 0, bias = 72;
  while (done < letters.length) {
    final next = letters.where((letter) => letter >= now).reduce(min);
    delta += (next - now) * (done + 1);
    now = next;
    for (final letter in letters) {
      if (letter < now) delta++;
      if (letter != now) continue;
      var rest = delta;
      for (var k = base; ; k += base) {
        final limit = (k - bias).clamp(least, most);
        if (rest < limit) break;
        written.write(digit(limit + (rest - limit) % (base - limit)));
        rest = (rest - limit) ~/ (base - limit);
      }
      written.write(digit(rest));
      bias = adapt(delta, done + 1, isFirst: done == plain.length);
      delta = 0;
      done++;
    }
    delta++;
    now++;
  }
  return '$written';
}

/// They turn the letters after them around, so that a text looks like another one.
final _turning = RegExp('[\u202a-\u202e\u2066-\u2069]');
final _spaces = RegExp(r'\s+'), _end = RegExp(r'[.!?:…#]$');

/// So many letters are enough for the board.
const _longest = 160;

/// How a story begins, in plain words. `valueOf` gives what stands for a value.
String beginning(String text, List<Piece> pieces, String? Function(String name) valueOf) {
  final without = <({int from, int to, String instead})>[];
  void cut(int from, int to, [String instead = '']) => without.add((from: from, to: to, instead: instead));
  for (final piece in pieces) {
    final Piece(:from, :to) = piece;
    switch (piece) {
      case Heading(:final level):
        cut(from, min(from + level + 1, to));
        // Or it would run into what comes after it.
        if (!_end.hasMatch(text.substring(from, to).trimRight())) cut(to, to, '.');
      case Item(:final mark, :final number):
        if (number == null) cut(mark.from, mark.to, '•');
      case Quote(:final mark):
        cut(mark.from, mark.to);
      case Rule() || CardInset() || CodeBlock() || PictureInset() || Backslash():
        cut(from, to);
      case EquationInset(:final isBlock):
        cut(from, to, isBlock ? '' : piece.text);
      case Marked(:final marks):
        cut(from, from + marks);
        cut(to - marks, to);
      case Linked(:final words):
        cut(from, words.from);
        cut(words.to, to);
      case ValueInset(:final name):
        final value = valueOf(name);
        if (value != null) cut(from, to, value);
    }
  }
  mergeSort(without, compare: (a, b) => a.from != b.from ? a.from - b.from : b.to - a.to);
  final words = StringBuffer();
  var at = 0;
  for (final (:from, :to, :instead) in without) {
    if (from < at) continue;
    words..write(text.substring(at, from))..write(instead);
    at = to;
  }
  words.write(text.substring(at));
  final whole = '$words'.replaceAll(_turning, '').replaceAll(_spaces, ' ').trim();
  if (whole.length <= _longest) return whole;
  final runes = whole.substring(0, _longest).runes;
  return '${String.fromCharCodes(runes.take(runes.length - 1)).trimRight()}…';
}
