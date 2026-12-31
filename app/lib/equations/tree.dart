// What an equation is made of.

sealed class Node {
  const Node();
}

/// One letter or sign. `kind` is as in `Known`. In words, it stands and has no spaces around it.
class Sign extends Node {
  const Sign(this.text, this.kind, {this.isAms = false, this.isWord = false});
  final String text, kind;
  final bool isAms, isWord;
}

/// `{…}`. With another `kind` than `ord`, it has the spaces of that kind around it.
class Group extends Node {
  const Group(this.parts, {this.kind = 'ord'});
  final List<Node> parts;
  final String kind;
}

class Scripts extends Node {
  const Scripts(this.base, {this.above, this.below});
  final Node? base, above, below;
}

/// Also `\binom`, without a line and with brackets. `level` is the style it asks for, see `Styled`, and
/// `line` how thick its line is, if not as usual.
class Fraction extends Node {
  const Fraction(this.above, this.below, {this.hasLine = true, this.left = '', this.right = '', this.level, this.line, this.isContinued = false});
  final Node above, below;
  final bool hasLine, isContinued;
  final String left, right;
  final int? level;
  final Space? line;
}

class Root extends Node {
  const Root(this.body, [this.index]);
  final Node body;
  final Node? index;
}

/// A large sign such as the one of a sum, or a word or a group such as `lim`.
class Operator extends Node {
  const Operator({this.sign, this.parts = const [], this.hasLimits = false, this.isAlways = false, this.isShifted = true});
  final String? sign;
  final List<Node> parts;

  /// Its scripts stand over and under it, in a block or `isAlways`.
  final bool hasLimits, isAlways;

  /// One sign alone is centred to the line in the middle of a fraction.
  final bool isShifted;
  Operator withLimits(bool has) => Operator(sign: sign, parts: parts, hasLimits: has, isAlways: has, isShifted: isShifted);
}

/// `\left( … \right)`. Nothing at a side is ''.
class Fenced extends Node {
  const Fenced(this.left, this.parts, this.right);
  final String left, right;
  final List<Node> parts;
}

/// `\middle|`, as high as the brackets around it.
class Middle extends Node {
  const Middle(this.sign);
  final String sign;
}

/// `\big(`: `size` from 1 to 4.
class Big extends Node {
  const Big(this.sign, this.size, this.kind);
  final String sign, kind;
  final int size;
}

class Accent extends Node {
  const Accent(this.mark, this.body);
  final String mark;
  final Node body;
}

/// An accent as wide as what it is on. `name` is the command without its backslash.
class Wide extends Node {
  const Wide(this.name, this.body);
  final String name;
  final Node body;
}

class Line extends Node {
  const Line(this.body, {required this.isOver});
  final Node body;
  final bool isOver;
}

class Brace extends Node {
  const Brace(this.body, {required this.isOver});
  final Node body;
  final bool isOver;
}

/// An arrow as long as the words on it.
class LongArrow extends Node {
  const LongArrow(this.name, this.above, this.below);
  final String name;
  final Node above;
  final Node? below;
}

/// The rest of a group in another style. `level` is 0 in a block, 1 in a line, 2 in a script and 3 in a script of it.
class Styled extends Node {
  const Styled(this.level, this.parts);
  final int level;
  final List<Node> parts;
}

/// The rest of a group in other letters: `size` from 1 for `\tiny` to 11 for `\Huge`, 6 is the usual one.
class Sized extends Node {
  const Sized(this.size, this.parts);
  final int size;
  final List<Node> parts;
}

/// One of four, by the style around it.
class Choice extends Node {
  const Choice(this.ways);
  final List<Node> ways;
}

/// `font` is one of KaTeX, or `bold` for the bold one of whatever would be there.
class Fonted extends Node {
  const Fonted(this.font, this.parts);
  final String font;
  final List<Node> parts;
}

class Coloured extends Node {
  const Coloured(this.colour, this.parts);

  /// As `0xrrggbb`. `null` when nobody knows the name.
  final int? colour;
  final List<Node> parts;
}

/// `\text{…}`: `font` is the command.
class Words extends Node {
  const Words(this.font, this.parts);
  final String font;
  final List<Node> parts;
}

/// `unit` is `mu`, `em`, `ex` or `pt`.
class Space extends Node {
  const Space(this.size, this.unit, {this.canBreak = false});
  final double size;
  final String unit;
  final bool canBreak;
}

/// Only makes its line higher, in em.
class Strut extends Node {
  const Strut(this.height);
  final double height;
}

/// Takes the room of something without showing it, or only its width or its height.
class Phantom extends Node {
  const Phantom(this.parts, {this.hasWidth = true, this.hasHeight = true});
  final List<Node> parts;
  final bool hasWidth, hasHeight;
}

/// Shows and takes no width. `side` is `l`, `c` or `r`.
class Lap extends Node {
  const Lap(this.side, this.body);
  final String side;
  final Node body;
}

/// With a frame, a colour behind it, or both. A colour is `null` when nobody knows its name, or for that of the letters.
class Boxed extends Node {
  const Boxed(this.body, {this.isFramed = true, this.isFilled = false, this.frame, this.fill});
  final Node body;
  final bool isFramed, isFilled;
  final int? frame, fill;
}

/// With a line through it: `mark` is `/`, `\`, `x` for both of them or `-`.
class Struck extends Node {
  const Struck(this.mark, this.body);
  final String mark;
  final Node body;
}

/// A black rectangle, `shift` above the line.
class Bar extends Node {
  const Bar(this.across, this.up, this.shift);
  final Space across, up;
  final Space? shift;
}

/// Shows, and for what is around it is not high, not deep, or both.
class Smashed extends Node {
  const Smashed(this.body, {required this.hasHeight, required this.hasDepth});
  final Node body;
  final bool hasHeight, hasDepth;
}

/// A new line of the whole equation.
class Break extends Node {
  const Break();
}

/// `\tag{1}`: some words at the right end of the whole equation. It comes last.
class Tag extends Node {
  const Tag(this.words);
  final Words words;
}

/// How a column stands: `l`, `c` or `r`, with the space before and after it in em. `null` is the usual one.
typedef Column = ({String side, double? before, double? after});

/// Rows and columns, as in a matrix.
class Grid extends Node {
  const Grid({
    required this.rows, required this.columns, required this.gaps, required this.level, this.lines = const [], this.bars = const {},
    this.tags = const [], this.stretch = 1, this.isSmall = false, this.isLoose = false, this.hasSides = false,
  });
  final List<List<List<Node>>> rows;
  final List<Column> columns;

  /// What is added below each row, and the lines before each row and after the last. `true` is a dashed one.
  final List<Space?> gaps;
  final List<List<bool>> lines;

  /// The lines that stand before a column, and after the last.
  final Map<int, List<bool>> bars;

  /// The words at the right end of each row, `null` for one without them.
  final List<Words?> tags;
  final int level;
  final double stretch;

  /// `isLoose` has more space between the rows, `hasSides` space at both ends.
  final bool isSmall, isLoose, hasSides;
}
