// Gives every sign of an equation its size and its place.
//
// The rules are those of TeX, with the numbers that KaTeX 0.19.4 uses for its fonts (MIT, see
// fonts/KaTeX-LICENSE.txt). All sizes are in parts of the size of the equation's own letters. Down
// is positive for a place, but `height` counts up from the baseline and `depth` down from it.

import 'dart:math';

import 'letters.dart';
import 'shapes.dart';
import 'signs.dart';
import 'tree.dart';

/// `kind` is as in `Known`, or `space`. `lean` is how far a letter leans out at its right, which
/// `width` has already.
sealed class Box {
  Box(this.width, this.height, this.depth);
  double width, height, depth;
  String kind = 'ord';
  double lean = 0, skew = 0;

  /// It is in a script, where most spaces between the parts are gone.
  bool isTight = false;

  /// After it, a line can end.
  bool canBreak = false;

  /// Of a `\middle`, which waits to know how high its brackets are.
  String? middle;
}

/// A letter of a font of KaTeX. Without a `font`, one of the app.
class Letter extends Box {
  Letter(this.text, this.font, this.scale, this.colour, super.width, super.height, super.depth);
  final String text, font;
  final double scale;
  final int? colour;
}

/// Boxes at their places.
class Pile extends Box {
  Pile(this.parts, super.width, super.height, super.depth);
  final List<({double x, double y, Box box})> parts;
}

class Empty extends Box {
  Empty([super.width = 0, super.height = 0, super.depth = 0]);
}

/// A straight line, or a frame with a line of this thickness.
class Rule extends Box {
  Rule(this.colour, double width, double height, {double depth = 0, this.frame, this.isJoined = false, this.isDashed = false}) : super(width, height, depth);
  final int? colour;
  final double? frame;

  /// It goes on from a sign, so that it has to stay where it is.
  final bool isJoined;
  final bool isDashed;
}

/// A drawing from `shapes.dart`: `path` with its first point at the top left, `across` and `down` for
/// each of its parts. Only what is between `from` and `to` shows, if they are there.
class Shape extends Box {
  Shape(this.path, this.colour, double width, double height, {this.across = 0.001, this.down = 0.001, this.moved = 0, this.from, this.to})
    : super(width, height, 0);
  final String path;
  final int? colour;
  final double across, down, moved;
  final double? from, to;
}

/// How wide, high and deep some letter is that the fonts of KaTeX do not have.
typedef Measure = (double, double, double) Function(String text, double scale);

/// A tag, so far below the baseline of its line.
typedef Tagged = ({int line, double down, Box box});

/// Lines of an equation. A line has pieces, between which it can be broken. Its tags come into `tags`.
List<List<Box>> setEquation(List<Node> parts, {required bool isBlock, Measure? measure, List<Tagged>? tags}) {
  final setter = _Setter(measure ?? (text, scale) => (0.6 * scale, 0.7 * scale, 0.2 * scale));
  final way = _Way(level: isBlock ? 0 : 1);
  final lines = <List<Box>>[];
  var line = <Node>[];
  void end() {
    final pieces = <Box>[];
    var piece = <Box>[];
    final boxes = setter._spaced(line, way);
    for (var i = 0; i < boxes.length; i++) {
      piece.add(boxes[i]);
      if (boxes[i].kind != 'bin' && boxes[i].kind != 'rel' && !boxes[i].canBreak) continue;
      while (i + 1 < boxes.length && boxes[i + 1].kind == 'space') {
        piece.add(boxes[++i]);
      }
      // The strike of a \not belongs to the sign after it.
      if (boxes[i] case Letter(text: '\ue020')) continue;
      pieces.add(_row(piece));
      piece = [];
    }
    if (piece.isNotEmpty) pieces.add(_row(piece));
    for (final part in line) {
      if (part is! Grid) continue;
      for (final (i, words) in part.tags.indexed) {
        if (words != null) tags?.add((line: lines.length, down: setter._places[part]![i], box: setter._box(words, way)));
      }
    }
    lines.add(pieces);
    line = [];
  }

  for (final part in parts) {
    if (part is Break) end();
    if (part is! Break && part is! Tag) line.add(part);
  }
  if (line.isNotEmpty || lines.isEmpty) end();
  if (parts.lastOrNull case Tag(:final words)) tags?.add((line: lines.length - 1, down: 0, box: setter._box(words, way)));
  return lines;
}

/// How large the letters of each size are, and which size a script has in each, and a script in it.
const _large = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.2, 1.44, 1.728, 2.074, 2.488];
const _inScript = [(1, 1), (1, 1), (1, 1), (2, 1), (2, 1), (3, 1), (4, 2), (6, 3), (7, 6), (8, 7), (10, 9)];

/// The style around a part. `level` is as in `Styled`, and `size` as in `Sized`.
class _Way {
  const _Way({required this.level, this.size = 6, this.isCramped = false, this.font, this.isBold = false, this.isItalic = false, this.wordFont = 'Main', this.colour});
  final int level, size;
  final bool isCramped, isBold, isItalic;
  final String? font;
  final String wordFont;
  final int? colour;

  int get _own => switch (level) { 2 => _inScript[size - 1].$1, 3 => _inScript[size - 1].$2, _ => size };
  double get scale => _large[_own - 1];

  /// Of the letters that are in no script. What is as long as some of them does not get shorter in one.
  _Way get outside => isTight ? to(level: 1) : this;

  /// How much larger than usual the letters are.
  double get times => scale / const [1.0, 1.0, 0.7, 0.5][level];
  bool get isBlock => level == 0;
  bool get isTight => level >= 2;
  _Sizes get _in => _sizes[_own >= 5 ? 0 : _own >= 3 ? 1 : 2];

  _Way to({int? level, int? size, bool? isCramped, String? font, bool? isBold, bool? isItalic, String? wordFont, int? colour}) => _Way(
    level: level ?? this.level, size: size ?? this.size, isCramped: isCramped ?? this.isCramped, font: font ?? this.font, isBold: isBold ?? this.isBold,
        isItalic: isItalic ?? this.isItalic,
    wordFont: wordFont ?? this.wordFont, colour: colour ?? this.colour,
  );
  _Way get cramped => to(isCramped: true);
  _Way get above => to(level: const [2, 2, 3, 3][level]);
  _Way get below => above.cramped;
  _Way get over => to(level: const [1, 2, 3, 3][level]);
  _Way get under => over.cramped;
}

/// The names are those of TeX, from its appendix G.
class _Sizes {
  const _Sizes({
    required this.quad, required this.num1, required this.num2, required this.num3, required this.denom1, required this.denom2, required this.sup1,
    required this.sup2, required this.sup3,
    required this.sub1, required this.sub2, required this.supDrop, required this.subDrop, required this.delim1, required this.delim2, required this.rule,
    required this.op4, required this.op5,
  });
  final double quad, num1, num2, num3, denom1, denom2, sup1, sup2, sup3, sub1, sub2, supDrop, subDrop, delim1, delim2, rule, op4, op5;
}

const _sizes = [
  _Sizes(
    quad: 1, num1: 0.677, num2: 0.394, num3: 0.444, denom1: 0.686, denom2: 0.345, sup1: 0.413, sup2: 0.363, sup3: 0.289,
    sub1: 0.15, sub2: 0.247, supDrop: 0.386, subDrop: 0.05, delim1: 2.39, delim2: 1.01, rule: 0.04, op4: 0.6, op5: 0.1,
  ),
  _Sizes(
    quad: 1.171, num1: 0.732, num2: 0.384, num3: 0.471, denom1: 0.752, denom2: 0.344, sup1: 0.503, sup2: 0.431, sup3: 0.286,
    sub1: 0.143, sub2: 0.286, supDrop: 0.353, subDrop: 0.071, delim1: 1.7, delim2: 1.157, rule: 0.049, op4: 0.611, op5: 0.143,
  ),
  _Sizes(
    quad: 1.472, num1: 0.925, num2: 0.387, num3: 0.504, denom1: 1.025, denom2: 0.532, sup1: 0.504, sup2: 0.404, sup3: 0.294,
    sub1: 0.2, sub2: 0.4, supDrop: 0.494, subDrop: 0.1, delim1: 1.98, delim2: 1.42, rule: 0.049, op4: 0.611, op5: 0.143,
  ),
];
const _xHeight = 0.431, _axis = 0.25, _op1 = 0.111, _op2 = 0.166, _op3 = 0.2, _pointsInOne = 10.0, _script = 0.05, _noBracket = 0.12;

/// A line of a fraction is no thicker, because the space around it grows with it.
const _thickest = 3.0;

typedef _Metrics = ({double depth, double height, double italic, double skew, double width});

final Map<String, Map<int, _Metrics>> _known = {};

_Metrics? _metrics(String text, String font) {
  final all = _known[font] ??= {
    for (final letter in (lettersOf[font] ?? '').split(';'))
      if (letter.split(' ') case [final code, final depth, final height, final italic, final skew, final width])
        int.parse(code, radix: 16): (
          depth: _number(depth), height: _number(height), italic: _number(italic), skew: _number(skew), width: _number(width),
        ),
  };
  return text.isEmpty ? null : all[text.runes.first];
}

double _number(String text) => double.parse(text.startsWith('-.') ? '-0${text.substring(1)}' : text.startsWith('.') ? '0$text' : text);

/// Pieces of a line that is not broken.
Box joined(List<Box> pieces) => _row(pieces);

/// In a row from the left. It is never lower than the baseline or higher than it.
Pile _row(List<Box> boxes) {
  var x = 0.0, height = 0.0, depth = 0.0;
  final parts = <({double x, double y, Box box})>[];
  for (final box in boxes) {
    parts.add((x: x, y: 0, box: box));
    x += box.width;
    height = max(height, box.height);
    depth = max(depth, box.depth);
  }
  return Pile(parts, x, height, depth);
}

/// Over each other, each so far below the baseline as it says, in the middle unless they are at a place.
Pile _stack(List<({double down, Box box})> boxes, {double? at, double least = 0}) {
  final width = boxes.fold(least, (most, one) => max(most, one.box.width));
  return Pile(
    [for (final (:down, :box) in boxes) (x: at ?? (width - box.width) / 2, y: down, box: box)],
    width, boxes.fold(0, (most, one) => max(most, one.box.height - one.down)), boxes.fold(0, (most, one) => max(most, one.box.depth + one.down)),
  );
}

/// Thin, middle or thick space between two kinds, in mu.
double _between(String before, String after, bool isTight) {
  const none = <String, double>{};
  const wide = <String, Map<String, double>>{
    'ord': {'op': 3, 'bin': 4, 'rel': 5, 'inner': 3},
    'op': {'ord': 3, 'op': 3, 'rel': 5, 'inner': 3},
    'bin': {'ord': 4, 'op': 4, 'open': 4, 'inner': 4},
    'rel': {'ord': 5, 'op': 5, 'open': 5, 'inner': 5},
    'close': {'op': 3, 'bin': 4, 'rel': 5, 'inner': 3},
    'punct': {'ord': 3, 'op': 3, 'rel': 5, 'open': 3, 'close': 3, 'punct': 3, 'inner': 3},
    'inner': {'ord': 3, 'op': 3, 'bin': 4, 'rel': 5, 'open': 3, 'punct': 3, 'inner': 3},
  };
  const tight = <String, Map<String, double>>{'ord': {'op': 3}, 'op': {'ord': 3, 'op': 3}, 'close': {'op': 3}, 'inner': {'op': 3}};
  return ((isTight ? tight : wide)[before] ?? none)[after] ?? 0;
}

class _Setter {
  _Setter(this.measure);
  final Measure measure;

  /// How far below the baseline each row is, of what has tags.
  final _places = <Grid, List<double>>{};

  // ---- Rows.

  /// Every part of a list, with the spaces that TeX puts between their kinds. What is around the list
  /// can have a kind too.
  List<Box> _spaced(List<Node> nodes, _Way way, {bool isFenced = false}) {
    final boxes = [for (final node in nodes) ..._parts(node, way)];
    var before = isFenced ? 'open' : 'start';
    Box? last;
    for (final box in boxes) {
      if (box.kind == 'space') continue;
      if (last?.kind == 'bin' && const {'rel', 'close', 'punct'}.contains(box.kind)) {
        last!.kind = 'ord';
      } else if (box.kind == 'bin' && const {'start', 'bin', 'open', 'rel', 'op', 'punct'}.contains(before)) {
        box.kind = 'ord';
      }
      (last, before) = (box, box.kind);
    }
    if (last?.kind == 'bin') last!.kind = 'ord';

    // The spaces are those of the style around them, or of the only part, as in KaTeX.
    final quad = switch (nodes) { [Styled(:final level)] => way.to(level: level), [Sized(:final size)] => _sized(way, size), _ => way }._in.quad;
    final spaced = <Box>[];
    before = isFenced ? 'open' : 'start';
    var afterLast = 0;
    for (final box in boxes) {
      if (box.kind != 'space') {
        final space = _between(before, box.kind, box.isTight);
        if (space > 0) spaced.insert(afterLast, Empty(space * quad / 18 * way.scale)..kind = 'space');
        before = box.kind;
      }
      spaced.add(box);
      if (box.kind != 'space') afterLast = spaced.length;
    }
    return spaced;
  }

  Pile _rowOf(List<Node> nodes, _Way way) => _row(_spaced(nodes, way));

  /// One part as a whole.
  Box _box(Node? node, _Way way) {
    if (node == null) return Empty();
    if (node is Group) return _finish(_rowOf(node.parts, way), node.kind, way);
    if (node is Styled || node is Sized || node is Coloured || node is Choice) {
      final row = _rowOf([node], way);
      return _finish(row, row.parts.lastOrNull?.box.kind ?? 'ord', way);
    }
    final boxes = _parts(node, way);
    if (boxes.length == 1) return boxes.single;
    return _finish(_row(boxes), boxes.lastOrNull?.kind ?? 'ord', way);
  }

  Box _finish(Box box, String kind, _Way way) => box
    ..kind = kind
    ..isTight = way.isTight;

  Box _space(double size, String unit, _Way way, {bool canBreak = false}) {
    final width = switch (unit) {
      'mu' => size * way._in.quad / 18 * way.scale,
      'ex' => size * _xHeight * way.outside.scale,
      'pt' => size / _pointsInOne,
      _ => size * way.outside._in.quad * way.outside.scale,
    };
    return Empty(width)
      ..kind = 'space'
      ..canBreak = canBreak;
  }

  // ---- Letters.

  /// `null` when this font does not have it.
  Letter? _letter(String text, String font, _Way way, {double? scale}) {
    final metrics = _metrics(text, font);
    if (metrics == null) return null;
    final size = scale ?? way.scale;
    final lean = metrics.italic * size;
    return Letter(text, font, size, way.colour, metrics.width * size + lean, metrics.height * size, metrics.depth * size)
      ..lean = lean
      ..skew = metrics.skew * size
      ..isTight = way.isTight;
  }

  Box _sign(Sign sign, _Way way) {
    if (sign.isWord) return _word(sign.text, way);
    final Sign(:text, :kind, :isAms) = sign;
    final usual = isAms ? 'AMS-Regular' : kind == 'letter' ? 'Math-Italic' : 'Main-Regular';
    final fonts = [
      if (way.font == 'bold') ...[if (kind == 'letter') 'Math-BoldItalic', 'Main-Bold']
      else if (way.font case final font? when kind == 'letter' || kind == 'ord') font,
      usual,
    ];
    for (final font in fonts) {
      final letter = _letter(text, font, way);
      if (letter == null) continue;
      if (font == 'Main-Italic') _straight(letter);
      return letter..kind = kind == 'letter' ? 'ord' : kind;
    }
    return _strange(text, way);
  }

  /// Without the room for its lean, which is only for what stands as a sign.
  void _straight(Letter letter) {
    letter.width -= letter.lean;
    letter.lean = 0;
  }

  Box _strange(String text, _Way way) {
    final (width, height, depth) = measure(text, way.scale);
    return Letter(text, '', way.scale, way.colour, width, height, depth)..isTight = way.isTight;
  }

  Box _word(String text, _Way way) {
    final font = way.wordFont == 'Main' ? 'Main-${way.isBold ? 'Bold' : way.isItalic ? 'Italic' : 'Regular'}' : '${way.wordFont}-Regular';
    if (accented[text] case (final mark, final plain)?) {
      final body = _word(plain, way), over = _word(mark, way);
      // A capital is higher than the letters that the marks of the font are made for.
      final up = max(0.0, body.height - (_metrics('x', font) ?? _metrics('x', 'Main-Regular')!).height * way.scale);
      final parts = [(x: 0.0, y: 0.0, box: body), (x: (body.width - over.width) / 2, y: mark == '¸' ? 0.0 : -up, box: over)];
      return Pile(parts, body.width, max(body.height, over.height + up), max(body.depth, over.depth))..isTight = way.isTight;
    }
    if (text == ' ') return Empty(((_metrics('\u00a0', font) ?? _metrics(' ', font))?.width ?? 0.25) * way.scale)..isTight = way.isTight;
    final letter = _letter(text, font, way) ?? _letter(text, 'Main-Regular', way) ?? _letter(text, 'AMS-Regular', way);
    if (letter == null) return _strange(text, way);
    _straight(letter);
    return letter;
  }

  // ---- What each part of the tree becomes.

  /// It is as large in a script as anywhere else.
  static _Way _sized(_Way way, int size) => way.outside.to(size: size);

  /// More than one, when its parts belong to the row around it.
  List<Box> _parts(Node node, _Way way) {
    switch (node) {
      case Styled(:final level, :final parts):
        return [for (final part in parts) ..._parts(part, way.to(level: level))];
      case Sized(:final size, :final parts):
        return [for (final part in parts) ..._parts(part, _sized(way, size))];
      case Coloured(:final colour, :final parts):
        return [for (final part in parts) ..._parts(part, way.to(colour: colour))];
      case Phantom(:final parts, hasWidth: true, hasHeight: true):
        return [for (final part in parts) ..._parts(part, way).map((box) => Empty(box.width, box.height, box.depth)..kind = box.kind..isTight = box.isTight)];
      case Choice(:final ways):
        return [for (final part in switch (ways[way.level]) { Group(:final parts) => parts, final one => [one] }) ..._parts(part, way)];
      case Space(:final size, :final unit, :final canBreak):
        return [_space(size, unit, way, canBreak: canBreak)];
      case Strut(:final height):
        return [Empty(0, height * way.outside.scale)..kind = 'space'];
      case Break() || Tag():
        return const [];
      default:
        return [_one(node, way)];
    }
  }

  Box _one(Node node, _Way way) => switch (node) {
    final Sign sign => _sign(sign, way),
    final Group group => _box(group, way),
    final Scripts scripts => _scripts(scripts, way),
    final Fraction fraction => _finish(_fraction(fraction, way), 'ord', way),
    final Root root => _finish(_root(root, way), 'ord', way),
    final Operator operator => _finish(_operator(operator, null, null, way), 'op', way),
    Fenced(:final left, :final parts, :final right) => _finish(_fenced(left, parts, right, way), 'inner', way),
    Middle(:final sign) => Empty()..kind = 'middle'..middle = sign,
    Big(:final sign, :final size, :final kind) => _finish(sign.isEmpty ? Empty() : _bigBracket(sign, size, way), kind, way),
    final Accent accent => _finish(_accent(accent, way), 'ord', way),
    Wide(:final name, :final body) => _finish(_wide(name, body, way), 'ord', way),
    Line(:final body, :final isOver) => _finish(_line(body, isOver, way), 'ord', way),
    final Brace brace => _finish(_brace(brace, null, way), 'inner', way),
    LongArrow(:final name, :final above, :final below) => _finish(_longArrow(name, above, below, way), 'rel', way),
    Fonted(font: 'name', :final parts) => _finish(_name(parts, way), 'ord', way),
    Fonted(:final font, :final parts) => _finish(_rowOf(parts, way.to(font: font)), 'ord', way),
    Words(:final font, :final parts) => _finish(_rowOf(parts, _wordsWay(font, way)), 'ord', way),
    Phantom(:final parts, :final hasWidth) => _finish(_smashed(_rowOf(parts, way), hasWidth), 'ord', way),
    Lap(:final side, :final body) => _finish(_lap(side, _box(body, way)), 'ord', way),
    final Boxed boxed => _finish(_boxed(boxed, way), 'ord', way),
    final Struck struck => _finish(_struck(struck, way), 'ord', way),
    final Bar bar => _finish(_bar(bar, way), 'ord', way),
    Smashed(:final body, :final hasHeight, :final hasDepth) => _finish(_smash(_box(body, way), hasHeight, hasDepth), 'ord', way),
    final Grid grid => _finish(_grid(grid, way), 'ord', way),
    Styled() || Sized() || Coloured() || Choice() || Space() || Strut() || Break() || Tag() => _finish(_row(_parts(node, way)), 'ord', way),
  };

  static _Way _wordsWay(String font, _Way way) => switch (font) {
    r'\textbf' => way.to(isBold: true),
    r'\textmd' => way.to(isBold: false),
    r'\textit' => way.to(isItalic: true),
    r'\textup' => way.to(isItalic: false),
    r'\emph' => way.to(isItalic: !way.isItalic),
    r'\textsf' => way.to(wordFont: 'SansSerif'),
    r'\texttt' => way.to(wordFont: 'Typewriter'),
    r'\textrm' || r'\textnormal' => way.to(wordFont: 'Main'),
    _ => way,
  };

  static Box _smashed(Box box, bool hasWidth) => hasWidth ? Empty(box.width) : Empty(0, box.height, box.depth);

  static Box _lap(String side, Box box) {
    final x = switch (side) { 'l' => -box.width, 'c' => -box.width / 2, _ => 0.0 };
    return Pile([(x: x, y: 0, box: box)], 0, box.height, box.depth);
  }

  /// The name of an operator stands, and its - is one between words.
  Box _name(List<Node> parts, _Way way) => _rowOf([
    for (final part in parts) part is Sign && !part.isWord ? Sign(switch (part.text) { '−' => '-', '∗' => '*', final text => text }, 'ord') : part,
  ], way.to(font: 'Main-Regular'));

  /// One sign alone, also in braces.
  static bool _isOneSign(Node? node) => switch (node) {
    Sign(:final isWord) => !isWord,
    Group(:final parts, kind: 'ord') => parts.length == 1 && _isOneSign(parts.single),
    Coloured(:final parts) => parts.length == 1 && _isOneSign(parts.single),
    Fonted(:final font, :final parts) => font != 'name' && parts.length == 1 && _isOneSign(parts.single),
    _ => false,
  };

  // ---- Scripts.

  Box _scripts(Scripts scripts, _Way way) {
    final Scripts(:base, :above, :below) = scripts;
    switch (base) {
      case final Operator operator when operator.hasLimits && (way.isBlock || operator.isAlways):
        return _finish(_operator(operator, above, below, way), 'op', way);
      case final Brace brace when brace.isOver ? below == null : above == null:
        return _finish(_brace(brace, above ?? below, way), 'inner', way);
      case Accent(:final body) when _isOneSign(body):
        // The scripts are as high as they would be without the accent.
        final accented = _box(base, way);
        return _finish(_withScripts(accented, above, below, way, plain: _box(body, way), isSign: true), 'ord', way);
      default:
        final box = _box(base, way);
        return _finish(_withScripts(box, above, below, way, isSign: _isOneSign(base)), base == null ? 'ord' : box.kind, way);
    }
  }

  Pile _withScripts(Box base, Node? above, Node? below, _Way way, {Box? plain, required bool isSign}) {
    final sizes = way._in, scale = way.scale;
    final measured = plain ?? base;
    final high = above == null ? null : _box(above, way.above), low = below == null ? null : _box(below, way.below);
    var up = 0.0, down = 0.0;
    if (high != null) {
      up = max(isSign ? 0 : measured.height - way.above._in.supDrop * way.above.scale, high.depth + 0.25 * _xHeight * scale);
      up = max(up, (way.isBlock && !way.isCramped ? sizes.sup1 : way.isCramped ? sizes.sup3 : sizes.sup2) * scale);
    }
    if (low != null) down = isSign ? 0 : measured.depth + way.below._in.subDrop * way.below.scale;
    if (high != null && low != null) {
      down = max(down, sizes.sub2 * scale);
      final most = 4 * sizes.rule * scale;
      if ((up - high.depth) - (low.height - down) < most) {
        down = most - (up - high.depth) + low.height;
        final more = 0.8 * _xHeight * scale - (up - high.depth);
        if (more > 0) {
          up += more;
          down -= more;
        }
      }
    } else if (low != null) {
      down = max(down, max(sizes.sub1 * scale, low.height - 0.8 * _xHeight * scale));
    }
    // What is below comes back under a letter that leans.
    final back = measured.lean;
    final width = max(high?.width ?? 0, (low?.width ?? 0) - (low == null ? 0 : back)) + _script;
    return Pile(
      [(x: 0, y: 0, box: base), if (high != null) (x: base.width, y: -up, box: high), if (low != null) (x: base.width - back, y: down, box: low)],
      base.width + width,
      max(base.height, max(high == null ? 0 : high.height + up, low == null ? 0 : low.height - down)),
      max(base.depth, max(high == null ? 0 : high.depth - up, low == null ? 0 : low.depth + down)),
    );
  }

  Box _operator(Operator operator, Node? above, Node? below, _Way way) {
    final Operator(:sign, :parts, :isShifted) = operator;
    final scale = way.scale;
    final Box base;
    if (sign != null) {
      base = _letter(sign, way.isBlock ? 'Size2-Regular' : 'Size1-Regular', way) ?? _strange(sign, way);
    } else {
      final boxes = _spaced(parts, way);
      base = boxes.length == 1 && boxes.single is Letter ? boxes.single : _row(boxes);
    }
    // The middle of one sign is where the line of a fraction is.
    final shift = base is Letter && isShifted ? (base.height - base.depth) / 2 - _axis * scale : 0.0;
    final lean = base is Letter && isShifted ? base.lean : 0.0;
    // KaTeX does not say that it moved, and places what is next to it by where it was.
    if (above == null && below == null) return shift == 0 ? base : Pile([(x: 0, y: shift, box: base)], base.width, base.height, base.depth)..lean = lean;

    final sizes = way._in;
    final high = above == null ? null : _box(above, way.above), low = below == null ? null : _box(below, way.below);
    final width = [base.width, if (high != null) high.width + lean, if (low != null) low.width - lean].reduce(max);
    var top = base.height - shift, bottom = base.depth + shift;
    final boxes = [(x: (width - base.width) / 2, y: shift, box: base)];
    if (high != null) {
      final gap = max(_op1 * scale, _op3 * scale - high.depth);
      boxes.add((x: (width - high.width - lean) / 2 + lean, y: -(top + gap + high.depth), box: high));
      top += gap + high.depth + high.height + sizes.op5 * scale;
    }
    if (low != null) {
      final gap = max(_op2 * scale, sizes.op4 * scale - low.height);
      boxes.add((x: (width - low.width + lean) / 2 - lean, y: bottom + gap + low.height, box: low));
      bottom += gap + low.height + low.depth + sizes.op5 * scale;
    }
    final stack = Pile(boxes, width, max(0, top), max(0, bottom));
    return low != null && lean != 0 && !_isOneSign(below) ? _row([Empty(lean), stack]) : stack;
  }

  // ---- Fractions and roots.

  Box _fraction(Fraction fraction, _Way around) {
    final Fraction(:hasLine, :left, :right, :isContinued) = fraction;
    final way = around.to(level: fraction.level), scale = way.scale, sizes = way._in;
    final above = _box(fraction.above, way.over), below = _box(fraction.below, way.under);
    if (isContinued) {
      above
        ..height = max(above.height, 0.85 * scale)
        ..depth = max(above.depth, 0.35 * scale);
    }
    final rule = switch (fraction.line) { Space(:final size, :final unit) when hasLine => min(_space(size, unit, way).width, _thickest), _ => sizes.rule * scale }, axis = _axis * scale;
    var up = (way.isBlock ? sizes.num1 : hasLine ? sizes.num2 : sizes.num3) * scale, down = (way.isBlock ? sizes.denom1 : sizes.denom2) * scale;
    final clear = rule * (hasLine ? (way.isBlock ? 3 : 1) : (way.isBlock ? 7 : 3));
    if (hasLine) {
      up += max(0, clear - ((up - above.depth) - (axis + rule / 2)));
      down += max(0, clear - ((axis - rule / 2) - (below.height - down)));
    } else {
      final lack = clear - ((up - above.depth) - (below.height - down));
      if (lack > 0) {
        up += lack / 2;
        down += lack / 2;
      }
    }
    final width = max(above.width, below.width);
    final body = _stack([(down: down, box: below), if (hasLine) (down: rule / 2 - axis, box: Rule(way.colour, width, rule)), (down: -up, box: above)]);
    final size = way.isBlock ? sizes.delim1 : (way.level == 3 ? way.to(level: 2)._in : sizes).delim2;
    return _row([
      left.isEmpty ? Empty(_noBracket) : _bracket(left, size, way),
      body,
      if (!isContinued) right.isEmpty ? Empty(_noBracket) : _bracket(right, size, way),
    ]);
  }

  Box _root(Root root, _Way way) {
    final scale = way.scale, sizes = way._in, body = _box(root.body, way.cramped);
    if (body.height == 0) body.height = _xHeight * scale;
    final thin = sizes.rule * scale, rule = 0.04 * scale;
    var clear = thin + (way.isBlock ? _xHeight * scale : thin) / 4;
    // Its signs are chosen as for usual letters, and then as large as these are.
    final times = way.times, least = (body.height + body.depth + clear + thin) / times;
    // How high the sign is, how far it goes to the right, and what draws it.
    final double high, wide;
    final Box Function(double width) sign;
    Letter drawn(String font, double size) => _letter('√', font, way, scale: size)!;
    if (least < 1) {
      final size = least / (scale / times) < 1 ? scale : least / (scale / times) < 1.4 ? scale / 0.7 : times;
      (high, wide) = (size, 0.833 * size);
      sign = (width) => _rootOf(drawn('Main-Regular', size), wide, width, rule, way);
    } else {
      final large = [1.2, 1.8, 2.4, 3.0].indexWhere((size) => size > least) + 1;
      if (large > 0) {
        (high, wide) = ([1.2, 1.8, 2.4, 3.0][large - 1] * times, times);
        sign = (width) => _rootOf(drawn('Size$large-Regular', times), wide, width, rule, way);
      } else {
        (high, wide) = (least * times, 1.056 * scale);
        sign = (width) {
          final path = tallRoot(high / scale * 1000, (wide + width) / scale * 1000);
          return Shape(path, way.colour, wide + width, high, across: scale / 1000, down: scale / 1000);
        };
      }
    }
    final room = high - rule - body.height - body.depth;
    if (room > clear) clear = (clear + room) / 2;
    final under = high - body.height - clear - rule;
    final whole = Pile(
      [(x: 0, y: under, box: sign(body.width)), (x: wide, y: 0, box: body)],
      wide + body.width, body.height + clear + 2 * rule, max(body.depth, under),
    );
    if (root.index case final index?) {
      final small = _box(index, way.to(level: 3, isCramped: false)), up = 0.6 * (whole.height - whole.depth);
      final x = 5 / 18 * scale, before = x + small.width - 10 / 18 * scale;
      return Pile(
        [(x: x, y: -up, box: small), (x: before, y: 0, box: whole)],
        before + whole.width, max(whole.height, small.height + up), max(whole.depth, small.depth - up),
      );
    }
    return whole;
  }

  /// The sign of a root with its line. Its foot is on the baseline of the box.
  static Box _rootOf(Letter sign, double wide, double width, double rule, _Way way) {
    final high = sign.height + sign.depth;
    // The line starts a bit inside of the sign, so that no gap shows.
    final inside = 0.02 * sign.scale;
    return Pile([
      (x: 0, y: -sign.depth, box: sign),
      (x: wide - inside, y: rule - high, box: Rule(way.colour, width + inside, rule, isJoined: true)),
    ], wide + width, high, 0);
  }

  // ---- Brackets that grow.

  Box _fenced(String left, List<Node> parts, String right, _Way way) {
    final boxes = _spaced(parts, way, isFenced: true);
    var height = 0.0, depth = 0.0;
    for (final box in boxes) {
      height = max(height, box.height);
      depth = max(depth, box.depth);
    }
    final far = max(height - _axis * way.scale, depth + _axis * way.scale);
    final size = max(far / 500 * 901, 2 * far - 0.5);
    Box bracket(String sign) => sign.isEmpty ? Empty(_noBracket) : _bracket(sign, size, way);
    return _row([bracket(left), for (final box in boxes) box.middle == null ? box : bracket(box.middle!), bracket(right)]);
  }

  static const _never = {'⟨', '⟩', '/', r'\'}, _always = {'∣', '∥', '↑', '↓', '↕', '⇑', '⇓', '⇕'};

  /// The smallest one that is as high as `size`, in the middle.
  Box _bracket(String sign, double size, _Way way) {
    for (var level = min(3, max(way.level, 1)); level >= 1; level--) {
      final scale = _Way(level: level).scale, metrics = _metrics(sign, 'Main-Regular')!;
      if ((metrics.height + metrics.depth) * scale > size) return _middled(_letter(sign, 'Main-Regular', way, scale: scale)!, scale, way);
    }
    if (!_always.contains(sign)) {
      for (var i = 1; i <= 4; i++) {
        final letter = _letter(sign, 'Size$i-Regular', way, scale: 1)!;
        if (letter.height + letter.depth > size || i == 4 && _never.contains(sign)) return _middled(letter, 1, way);
      }
    }
    return _tall(sign, size, way, _axis * way.scale);
  }

  static Box _middled(Letter letter, double scale, _Way way) {
    final shift = (scale - way.scale) * _axis;
    return shift == 0 ? letter : Pile([(x: 0, y: shift, box: letter)], letter.width, letter.height - shift, letter.depth + shift);
  }

  Box _bigBracket(String sign, int size, _Way way) =>
      _always.contains(sign) ? _tall(sign, [1.2, 1.8, 2.4, 3.0][size - 1], way, _axis) : _letter(sign, 'Size$size-Regular', way, scale: 1)!;

  /// From pieces of a font, or as one drawing.
  Box _tall(String sign, double size, _Way way, double axis) {
    final (:font, :top, :middle, :repeat, :bottom) = piecesOf(sign);
    double high(String part) => part.isEmpty ? 0 : _metrics(part, font)!.height + _metrics(part, font)!.depth;
    final least = high(top) + high(middle) + high(bottom), times = middle.isEmpty ? 1 : 2;
    final whole = least + max(0, ((size - least) / (times * high(repeat))).ceil()) * times * high(repeat), depth = whole / 2 - axis;
    if (tallShape(sign, ((whole - high(top) - high(bottom)) * 1000).roundToDouble()) case (final path, final width)?) {
      return Pile([(x: 0, y: depth, box: Shape(path, way.colour, width, whole))], width, whole - depth, depth);
    }
    const lap = 0.008;
    final between = (whole - least) / times + 2 * lap, parts = <({double x, double y, Box box})>[];
    var y = depth;
    void piece(String part) {
      final letter = _letter(part, font, way, scale: 1)!;
      parts.add((x: 0, y: y - letter.depth, box: letter));
      y -= letter.height + letter.depth - lap;
    }

    void stem() {
      parts.add((x: 0, y: y, box: Shape(stemOf(repeat, between * 1000), way.colour, 0, between)));
      y -= between - lap;
    }

    piece(bottom);
    stem();
    if (middle.isNotEmpty) {
      piece(middle);
      stem();
    }
    piece(top);
    return Pile(parts, _metrics(repeat, font)!.width, whole - depth, depth);
  }

  // ---- Over and under something.

  Box _accent(Accent accent, _Way way) {
    final body = _box(accent.body, way.cramped), scale = way.scale;
    final skew = _isOneSign(accent.body) ? _skewOf(body) : 0.0;
    final mark = accent.mark == 'vec'
        ? Shape(shapes['vec']!, way.colour, 0.471 * scale, 0.714 * scale, across: scale / 1000, down: scale / 1000)
        : _letter(accent.mark, 'Main-Regular', way)!;
    if (mark is Letter) _straight(mark);
    final y = min(body.height, _xHeight * scale) - body.height;
    final x = body.width / 2 + skew - mark.width / 2;
    return Pile([(x: 0, y: 0, box: body), (x: x, y: y, box: mark)], body.width, max(body.height, mark.height - y), body.depth);
  }

  static double _skewOf(Box box) => switch (box) {
    Pile(parts: [final only]) => _skewOf(only.box),
    _ => box.skew,
  };

  Box _wide(String name, Node inner, _Way way) {
    final scale = way.scale, isUnder = name.startsWith('under'), body = _box(inner, isUnder ? way : way.cramped);
    final skew = !isUnder && _isOneSign(inner) ? _skewOf(body) : 0.0;
    final Box mark;
    if (accentShapes[name] case final sizes?) {
      final count = inner is Group ? inner.parts.length : 1;
      final (:path, :width, :height, :high) = sizes[count > 5 ? 3 : const [0, 0, 1, 1, 2, 2][count]];
      final room = body.width - 2 * max(0.0, skew);
      mark = Shape(shapes[path]!, way.colour, room, high * scale, across: room / width, down: high * scale / height);
      return Pile([(x: 0, y: 0, box: body), (x: 2 * max(0.0, skew), y: -body.height, box: mark)], body.width, body.height + mark.height, body.depth);
    }
    mark = _stretched(name, max(body.width, 0.888 * scale), way);
    return _stack([(down: 0, box: body), (down: isUnder ? body.depth + mark.height : -body.height, box: mark)]);
  }

  /// A drawing that is long enough: its ends at both sides, and a long line between them.
  static Pile _stretched(String name, double width, _Way way) {
    final (:paths, :high) = stretchShapes[name]!;
    final scale = way.scale;
    return Pile([
      for (final (i, path) in paths.indexed) (x: 0, y: 0, box: Shape(
        shapes[path]!, way.colour, width, high * scale, across: scale / 1000, down: scale / 1000,
        // The drawings are 400 em long: the first shows its start, the last its end, and one between them its middle.
        moved: paths.length == 1 && !endsAt.contains(path) || paths.length > 1 && i == 0 ? 0
            : i == paths.length - 1 ? width - 400 * scale : width / 2 - 200 * scale,
        from: i == 0 ? 0 : paths.length == 3 && i == 1 ? width / 4 : width * (paths.length == 3 ? 0.75 : 0.5),
        to: i == paths.length - 1 ? width : paths.length == 3 && i == 1 ? width * 0.75 : width * (paths.length == 3 ? 0.25 : 0.5),
      )),
    ], width, high * scale, 0);
  }

  Box _line(Node inner, bool isOver, _Way way) {
    final body = _box(inner, isOver ? way.cramped : way), rule = way._in.rule * way.scale;
    return Pile(
      [(x: 0, y: 0, box: body), (x: 0, y: isOver ? -(body.height + 3 * rule) : body.depth + 4 * rule, box: Rule(way.colour, body.width, rule))],
      body.width, body.height + (isOver ? 5 * rule : 0), body.depth + (isOver ? 0 : 5 * rule),
    );
  }

  Box _brace(Brace brace, Node? words, _Way way) {
    final Brace(:body, :isOver) = brace;
    final scale = way.scale, inner = _box(body, way.to(level: 0));
    final mark = _stretched(isOver ? 'overbrace' : 'underbrace', max(inner.width, 1.6 * scale), way), gap = 0.1 * scale;
    final braced = _stack([(down: 0, box: inner), (down: isOver ? -(inner.height + gap) : inner.depth + gap + mark.height, box: mark)]);
    if (words == null) return braced;
    final label = _box(words, isOver ? way.above : way.below), more = 0.2 * scale;
    return _stack([(down: 0, box: braced), (down: isOver ? -(braced.height + more + label.depth) : braced.depth + more + label.height, box: label)]);
  }

  Box _longArrow(String name, Node above, Node? below, _Way way) {
    final scale = way.scale;
    Box padded(Node words, _Way at) {
      final box = _box(words, at);
      return Pile([(x: 0.5 * at.scale, y: 0, box: box)], box.width + at.scale, box.height, box.depth);
    }

    final high = padded(above, way.above), low = below == null ? null : padded(below, way.below);
    final arrow = _stretched(name, [high.width, low?.width ?? 0.0, longest(name) * scale].reduce(max), way);
    final axis = _axis * scale, half = arrow.height / 2, gap = 0.111 * scale;
    return _stack([
      (down: -axis - half - gap - (high.depth > 0.25 * scale ? high.depth : 0), box: high),
      (down: half - axis, box: arrow),
      if (low != null) (down: -axis + low.height + half + gap, box: low),
    ]);
  }

  Box _boxed(Boxed boxed, _Way way) {
    final Boxed(:isFramed, :isFilled, :frame, :fill) = boxed;
    final body = _box(boxed.body, way), scale = way.scale, rule = 0.04 * scale, room = 0.3 * scale, more = room + (isFramed ? rule : 0);
    final width = body.width + 2 * room, height = body.height + more, depth = body.depth + more;
    return Pile([
      if (isFilled) (x: 0, y: 0, box: Rule(fill, width, height, depth: depth, isJoined: true)),
      (x: room, y: 0, box: body),
      if (isFramed) (x: 0, y: 0, box: Rule(frame ?? way.colour, width, height, depth: depth, frame: rule)),
    ], width, height, depth);
  }

  Box _struck(Struck struck, _Way way) {
    final Struck(:mark, body: inner) = struck;
    final body = _box(inner, way), scale = way.scale;
    if (mark == '-') {
      const thick = 0.08;
      final line = (x: 0.0, y: (thick / 2 - 0.5 * _xHeight) * scale, box: Rule(way.colour, body.width, thick * scale));
      return Pile([(x: 0, y: 0, box: body), line], body.width, max(body.height, (0.5 * _xHeight + 0.04) * scale), body.depth);
    }
    // The line goes over the edges: of one sign above and below, and of a longer one at its sides.
    final isOne = _isOneSign(inner), up = isOne ? 0.2 * scale : 0.0, side = isOne ? 0.0 : 0.2 * scale;
    final width = body.width + 2 * side, height = body.height + body.depth + 2 * up, long = sqrt(width * width + height * height);
    if (long <= 0) return body;
    final x = 0.023 * scale * height / long, y = 0.023 * scale * width / long;
    Box line(bool isUp) {
      final start = isUp ? height : 0.0, end = isUp ? 0.0 : height, turn = isUp ? 1.0 : -1.0;
      final corners = [(x, start + turn * y), (width + x, end + turn * y), (width - x, end - turn * y), (-x, start - turn * y)];
      final path = 'M${[for (final (across, down) in corners) '${(across * 1000).toStringAsFixed(2)} ${(down * 1000).toStringAsFixed(2)}'].join('L')}z';
      return Shape(path, way.colour, width, height);
    }

    return Pile([
      (x: 0, y: 0, box: body),
      if (mark != r'\') (x: -side, y: body.depth + up, box: line(true)),
      if (mark != '/') (x: -side, y: body.depth + up, box: line(false)),
    ], body.width, body.height, body.depth);
  }

  Box _bar(Bar bar, _Way way) {
    double size(Space space) => _space(space.size, space.unit, way).width;
    final width = max(0.0, size(bar.across)), height = size(bar.up), shift = bar.shift == null ? 0.0 : size(bar.shift!);
    // One without a width is only there to make a line higher.
    if (width == 0 || height <= 0) return Empty(width, height + shift, -shift);
    return Pile([(x: 0, y: -shift, box: Rule(way.colour, width, height))], width, height + shift, -shift);
  }

  static Box _smash(Box box, bool hasHeight, bool hasDepth) =>
      Pile([(x: 0, y: 0, box: box)], box.width, hasHeight ? box.height : 0, hasDepth ? box.depth : 0);

  // ---- Rows and columns.

  Box _grid(Grid grid, _Way way) {
    final scale = way.scale, rule = 0.04 * scale, apart = grid.isSmall ? 0.2778 * 0.7 : 0.5 * scale;
    final skip = grid.stretch * 1.2 * scale, inner = way.to(level: grid.level);
    final rows = <({double y, List<Box> cells})>[], lines = <({double y, bool isDashed})>[];
    var total = 0.0;
    void linesBefore(int row) {
      for (final (i, isDashed) in (grid.lines.elementAtOrNull(row) ?? const <bool>[]).indexed) {
        if (i > 0) total += 0.25 * scale;
        lines.add((y: total, isDashed: isDashed));
      }
    }

    linesBefore(0);
    for (final (i, row) in grid.rows.indexed) {
      final cells = [for (final cell in row) _rowOf(cell, inner)];
      var height = 0.7 * skip, depth = 0.3 * skip, gap = 0.0;
      for (final cell in cells) {
        height = max(height, cell.height);
        depth = max(depth, cell.depth);
      }
      if (grid.gaps.elementAtOrNull(i) case Space(:final size, :final unit)?) {
        gap = _space(size, unit, way).width;
        if (gap > 0) {
          depth = max(depth, gap + 0.3 * skip);
          gap = 0;
        }
      }
      if (grid.isLoose && i < grid.rows.length - 1) depth += 0.3 * scale;
      total += height;
      rows.add((y: total, cells: cells));
      total += depth + gap;
      linesBefore(i + 1);
    }

    final middle = total / 2 + _axis * scale;
    if (grid.tags.isNotEmpty) _places[grid] = [for (final row in rows) row.y - middle];
    final parts = <({double x, double y, Box box})>[];
    var x = 0.0;
    void bars(int column) {
      for (final (i, isDashed) in (grid.bars[column] ?? const <bool>[]).indexed) {
        if (i > 0) x += 0.2 * scale;
        parts.add((x: x - rule / 2, y: total - middle, box: Rule(way.colour, rule, total, isDashed: isDashed)));
      }
    }

    final count = rows.fold(0, (most, row) => max(most, row.cells.length));
    for (var column = 0; column < count; column++) {
      final (:side, :before, :after) = grid.columns.elementAtOrNull(column) ?? (side: 'c', before: null, after: null);
      bars(column);
      if (column > 0 || grid.hasSides) x += before == null ? apart : before * scale;
      final width = rows.fold(0.0, (most, row) => max(most, row.cells.elementAtOrNull(column)?.width ?? 0));
      for (final (:y, :cells) in rows) {
        final cell = cells.elementAtOrNull(column);
        if (cell == null) continue;
        parts.add((x: x + switch (side) { 'l' => 0, 'r' => width - cell.width, _ => (width - cell.width) / 2 }, y: y - middle, box: cell));
      }
      x += width;
      if (column < count - 1 || grid.hasSides) x += after == null ? apart : after * scale;
    }
    for (var column = count; column <= grid.columns.length; column++) {
      bars(column);
    }
    parts.addAll([for (final line in lines) (x: 0, y: line.y - middle, box: Rule(way.colour, x, rule, isDashed: line.isDashed))]);
    return Pile(parts, x, max(0, middle + (lines.firstOrNull?.y == 0 ? rule : 0)), max(0, total - middle));
  }
}
