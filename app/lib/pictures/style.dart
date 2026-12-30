// How the parts of a drawing look: their own values, the rules in `<style>`, and what they have from
// the part around them.

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui';

import '../look/path.dart';
import 'colours.dart';

/// `translate(…) rotate(…)` and so on, as six numbers: what is at `x, y` goes to
/// `a x + c y + e, b x + d y + f`.
class Turn {
  const Turn(this.a, this.b, this.c, this.d, this.e, this.f);
  const Turn.move(double x, double y) : this(1, 0, 0, 1, x, y);
  const Turn.scale(double x, double y) : this(x, 0, 0, y, 0, 0);
  final double a, b, c, d, e, f;
  static const none = Turn(1, 0, 0, 1, 0, 0);

  /// First `other`, then this.
  Turn after(Turn other) => Turn(
    a * other.a + c * other.b, b * other.a + d * other.b, a * other.c + c * other.d, b * other.c + d * other.d,
    a * other.e + c * other.f + e, b * other.e + d * other.f + f,
  );

  /// How much larger it makes things, over all directions.
  double get size => sqrt((a * d - b * c).abs());
  bool get isFlat => !size.isFinite || size < 1e-12 || ![a, b, c, d, e, f].every((one) => one.isFinite);
  Float64List get matrix => Float64List.fromList([a, b, 0, 0, c, d, 0, 0, 0, 0, 1, 0, e, f, 0, 1]);

  static final _one = RegExp(r'(matrix|translate|scale|rotate|skewX|skewY)\s*\(([^)]*)\)');

  static Turn read(String? text) {
    // A longer one is none that anybody means.
    if (text == null || text.length > 10000) return none;
    var turn = none;
    for (final match in _one.allMatches(text)) {
      final numbers = numbersIn(match[2]!);
      double at(int i, [double other = 0]) => i < numbers.length ? numbers[i] : other;
      if (numbers.isEmpty) continue;
      final radians = at(0) * pi / 180;
      turn = turn.after(switch (match[1]) {
        'matrix' when numbers.length >= 6 => Turn(at(0), at(1), at(2), at(3), at(4), at(5)),
        'translate' => Turn.move(at(0), at(1)),
        'scale' => Turn.scale(at(0), at(1, at(0))),
        'rotate' => Turn.move(at(1), at(2)).after(Turn(cos(radians), sin(radians), -sin(radians), cos(radians), 0, 0)).after(Turn.move(-at(1), -at(2))),
        'skewX' => Turn(1, 0, tan(radians), 1, 0, 0),
        'skewY' => Turn(1, tan(radians), 0, 1, 0, 0),
        _ => none,
      });
    }
    return turn;
  }
}

/// The numbers of a list, up to the first thing that is none. A unit such as `px` or `deg` is passed over.
List<double> numbersIn(String text) {
  final reader = PathNumbers(text), numbers = <double>[];
  try {
    while (!reader.isDone) {
      if (reader.letter() == null) numbers.add(reader.next());
    }
  } on FormatException {
    // What was read until here counts.
  }
  return numbers;
}

final _length = RegExp(r'^\s*([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)\s*(px|pt|pc|mm|cm|in|em|ex|rem|%)?\s*$');

/// A length in the units of the drawing. `whole` is what 100% is.
double? lengthOf(String? text, {double whole = 0, double letter = 16}) {
  final match = text == null || text.length > 100 ? null : _length.firstMatch(text);
  if (match == null) return null;
  final number = double.parse(match[1]!);
  final size = switch (match[2]) {
    'pt' => number * 4 / 3, 'pc' => number * 16, 'mm' => number * 96 / 25.4, 'cm' => number * 96 / 2.54, 'in' => number * 96,
    'em' => number * letter, 'ex' => number * letter / 2, 'rem' => number * 16, '%' => number / 100 * whole,
    _ => number,
  };
  return size.clamp(-PathNumbers.most, PathNumbers.most);
}

/// A colour, or something with this `id`, with a colour for when that is not there. Without both, nothing.
typedef Ink = ({Color? colour, String? id});

/// So long can one value be. Reading a longer one could take very long.
const _longest = 2000;
final _address = RegExp('^\\s*url\\(\\s*["\']?\\s*#([^"\')]*)["\']?\\s*\\)\\s*(.*)\$', dotAll: true);

/// The name in `url(#name)`.
String? idIn(String? text) => text == null || text.length > _longest ? null : _address.firstMatch(text)?[1]?.trim();

/// How a part looks. What is here goes on to the parts in it.
class Wearing {
  Wearing();
  Wearing.of(Wearing other)
    : fill = other.fill, stroke = other.stroke, colour = other.colour, fillAlpha = other.fillAlpha, strokeAlpha = other.strokeAlpha, width = other.width,
      cap = other.cap, join = other.join, miter = other.miter, dashes = other.dashes, dashStart = other.dashStart,
      isEvenOdd = other.isEvenOdd, isClipEvenOdd = other.isClipEvenOdd,
      families = other.families, letter = other.letter, weight = other.weight, isSlanted = other.isSlanted, anchor = other.anchor, isVisible = other.isVisible,
      keepsSpaces = other.keepsSpaces, between = other.between, betweenWords = other.betweenWords, line = other.line,
      isSharp = other.isSharp, isUnderlined = other.isUnderlined;

  Ink fill = (colour: const Color(0xff000000), id: null), stroke = (colour: null, id: null);
  Color colour = const Color(0xff000000);
  double fillAlpha = 1, strokeAlpha = 1, miter = 4, letter = 16, between = 0, betweenWords = 0;

  /// These can be a part of the size of the drawing, so they stay text until it is known.
  String width = '1', dashStart = '0';
  String? dashes;
  StrokeCap cap = StrokeCap.butt;
  StrokeJoin join = StrokeJoin.miter;
  bool isEvenOdd = false, isClipEvenOdd = false, isSlanted = false, isVisible = true, keepsSpaces = false, isSharp = false, isUnderlined = false;
  List<String> families = const ['serif'];
  int weight = 400;

  /// `start`, `middle` or `end`, and which line of the letters is at `y`.
  String anchor = 'start', line = 'auto';

  Ink _ink(String value, Ink before) {
    if (value == 'none') return (colour: null, id: null);
    if (value.toLowerCase() == 'currentcolor') return (colour: colour, id: null);
    if (_address.firstMatch(value) case final match?) {
      final other = match[2]!.trim();
      return (colour: other.isEmpty || other == 'none' ? null : readColour(other), id: match[1]!.trim());
    }
    final read = readColour(value);
    return read == null ? before : (colour: read, id: null);
  }

  static double? _share(String value) {
    final read = lengthOf(value, whole: 1);
    return read?.clamp(0.0, 1.0);
  }

  /// What is not known or no value stays as it was.
  void put(String name, String value) {
    if (value == 'inherit' || value.length > _longest) return;
    switch (name) {
      case 'fill':
        fill = _ink(value, fill);
      case 'stroke':
        stroke = _ink(value, stroke);
      case 'color':
        colour = readColour(value) ?? colour;
      case 'fill-opacity':
        fillAlpha = _share(value) ?? fillAlpha;
      case 'stroke-opacity':
        strokeAlpha = _share(value) ?? strokeAlpha;
      case 'stroke-width':
        width = value;
      case 'stroke-linecap':
        cap = switch (value) { 'round' => StrokeCap.round, 'square' => StrokeCap.square, _ => StrokeCap.butt };
      case 'stroke-linejoin':
        join = switch (value) { 'round' => StrokeJoin.round, 'bevel' => StrokeJoin.bevel, _ => StrokeJoin.miter };
      case 'stroke-miterlimit':
        miter = max(1, double.tryParse(value) ?? miter);
      case 'stroke-dasharray':
        dashes = value == 'none' ? null : value;
      case 'stroke-dashoffset':
        dashStart = value;
      case 'fill-rule':
        isEvenOdd = value == 'evenodd';
      case 'clip-rule':
        isClipEvenOdd = value == 'evenodd';
      case 'visibility':
        isVisible = value == 'visible';
      case 'text-anchor':
        anchor = value;
      case 'dominant-baseline' || 'alignment-baseline':
        line = value;
      case 'letter-spacing':
        between = lengthOf(value, letter: letter) ?? 0;
      case 'word-spacing':
        betweenWords = lengthOf(value, letter: letter) ?? 0;
      case 'white-space':
        keepsSpaces = value.startsWith('pre') || value == 'break-spaces';
      case 'image-rendering':
        isSharp = const {'pixelated', 'crisp-edges', 'optimizeSpeed', '-webkit-optimize-contrast'}.contains(value);
      case 'text-decoration' || 'text-decoration-line':
        isUnderlined = value.contains('underline');
      case 'font-family':
        final read = [for (final one in value.split(',')) one.replaceAll(RegExp('["\']'), '').trim()]..removeWhere((one) => one.isEmpty);
        if (read.isNotEmpty) families = read;
      case 'font-size':
        letter = switch (value) {
          'xx-small' => 9, 'x-small' => 10, 'small' => 13, 'medium' => 16, 'large' => 18, 'x-large' => 24, 'xx-large' => 32,
          'smaller' => letter / 1.2, 'larger' => letter * 1.2,
          _ => max(0, lengthOf(value, whole: letter, letter: letter) ?? letter),
        };
      case 'font-weight':
        weight = switch (value) {
          'normal' => 400, 'bold' => 700, 'bolder' => weight < 400 ? 400 : weight < 600 ? 700 : 900, 'lighter' => weight < 600 ? 100 : weight < 800 ? 400 : 700,
          _ => (double.tryParse(value) ?? weight).clamp(1, 1000).round(),
        };
      case 'font-style':
        isSlanted = value.startsWith('italic') || value.startsWith('oblique');
      case 'font':
        _font(value);
    }
  }

  static final _short = RegExp(r'^(.*?)(?:^|\s)([\d.]+(?:px|pt|pc|mm|cm|in|em|ex|rem|%)|(?:xx?-)?(?:small|large)|medium)(?:\s*/\s*\S+)?\s+(.+)$');

  /// `italic bold 10px Arial, sans-serif`.
  void _font(String value) {
    final match = _short.firstMatch(value.length > 500 ? '' : value.replaceAll('\n', ' '));
    if (match == null) return;
    isSlanted = false;
    weight = 400;
    for (final word in match[1]!.split(' ')) {
      if (word == 'italic' || word == 'oblique') isSlanted = true;
      if (word == 'bold' || word == 'bolder' || word == 'lighter' || RegExp(r'^\d+$').hasMatch(word)) put('font-weight', word);
    }
    put('font-size', match[2]!);
    put('font-family', match[3]!);
  }
}

/// What a value can be written as in a part itself, without `style`.
const outside = {
  'fill', 'stroke', 'color', 'fill-opacity', 'stroke-opacity', 'stroke-width', 'stroke-linecap', 'stroke-linejoin', 'stroke-miterlimit',
  'stroke-dasharray', 'stroke-dashoffset', 'fill-rule',
  'clip-rule', 'visibility', 'text-anchor', 'dominant-baseline', 'alignment-baseline', 'letter-spacing', 'word-spacing',
  'image-rendering', 'text-decoration', 'font-family', 'font-size',
  'font-weight', 'font-style', 'opacity', 'clip-path', 'mask', 'filter', 'display', 'stop-color', 'stop-opacity', 'overflow', 'transform', 'vector-effect',
  'marker', 'marker-start', 'marker-mid', 'marker-end', 'mix-blend-mode',
};

typedef _Rule = ({String? element, String? id, List<String> classes, int weight, List<(String, String)> values});

/// The rules of `<style>`: those for an element, a class or an id, or for all three at once.
class Rules {
  final _byKey = <String, List<_Rule>>{};
  int _count = 0;

  /// There was one of another kind, such as for one part in another.
  bool hasOthers = false;

  static const _most = 1000;
  static final _selector = RegExp(r'^(\*|[a-zA-Z][\w-]*)?((?:[.#][\w-]+)*)$'), _piece = RegExp(r'[.#][\w-]+'), _spaces = RegExp(r'\s+');

  void read(String text) {
    final blocks = _withoutRemarks(text).split('}');
    var open = 0;
    for (final block in blocks.take(blocks.length - 1)) {
      final pieces = block.split('{'), isAlone = open == 0 && pieces.length == 2;
      open = max(0, open + pieces.length - 2);
      // Rules in a rule are for paper or for small screens, as `@media` has them.
      if (!isAlone) {
        hasOthers = true;
        continue;
      }
      final names = pieces.first.split(';').last;
      final values = valuesIn(pieces.last);
      for (final name in names.split(',')) {
        final match = name.length > 200 ? null : _selector.firstMatch(name.trim());
        if (match == null || match[0]!.isEmpty || _count >= _most) {
          hasOthers = true;
          continue;
        }
        final element = match[1] == '*' ? null : match[1];
        String? id;
        final classes = <String>[];
        for (final piece in _piece.allMatches(match[2]!)) {
          piece[0]!.startsWith('#') ? id = piece[0]!.substring(1) : classes.add(piece[0]!.substring(1));
        }
        final weight = ((id == null ? 0 : 100) + classes.length * 10 + (element == null ? 0 : 1)) * _most + _count++;
        final key = id != null ? '#$id' : classes.isNotEmpty ? '.${classes.first}' : element ?? '*';
        (_byKey[key] ??= []).add((element: element, id: id, classes: classes, weight: weight, values: values));
      }
    }
  }

  static String _withoutRemarks(String text) {
    final plain = StringBuffer();
    for (var at = 0; at < text.length;) {
      final start = text.indexOf('/*', at), end = start < 0 ? -1 : text.indexOf('*/', start + 2);
      plain.write(text.substring(at, start < 0 ? null : start));
      if (end < 0) break;
      at = end + 2;
    }
    return plain.toString().replaceAll('<!--', ' ').replaceAll('-->', ' ');
  }

  static List<(String, String)> valuesIn(String text) => [
    for (final one in text.split(';')) if (one.indexOf(':') case final colon when colon > 0)
      (one.substring(0, colon).trim(), one.substring(colon + 1).replaceFirst('!important', '').trim()),
  ];

  /// What the rules say about a part, the strongest last. `onWork` gets how much there was to do.
  Iterable<(String, String)> about(String element, String? id, String? classes, void Function(int) onWork) {
    if (_byKey.isEmpty) return const [];
    final own = classes == null ? const <String>[] : classes.split(_spaces).take(100).toList();
    final found = <_Rule>[];
    for (final key in {'*', element, if (id != null) '#$id', for (final one in own) '.$one'}) {
      for (final rule in _byKey[key] ?? const <_Rule>[]) {
        onWork(1);
        if (rule.element != null && rule.element != element || rule.id != null && rule.id != id || !rule.classes.every(own.contains)) continue;
        onWork(5 + rule.values.length);
        found.add(rule);
      }
    }
    if (found.length > 1) found.sort((a, b) => a.weight - b.weight);
    return found.expand((rule) => rule.values);
  }
}
