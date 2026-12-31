// Shows equations with the letters of KaTeX.
//
// `Equation` is one on its own line. `equationSpans` gives one as parts of a text, which can go on
// in the next line after a sign such as `=`, as KaTeX does it.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../look/path.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import 'read.dart';
import 'set.dart';

/// The letters of KaTeX look small next to those of the app.
const _larger = 1.21;

/// What was set, or why not. A story asks for the same ones each time a letter is typed.
typedef _Done = ({List<List<Box>> lines, List<Tagged> tags, String? wrong});
final _done = <(String, bool), _Done>{};
const _mostDone = 300;

_Done _set(String text, bool isBlock) {
  if (_done[(text, isBlock)] case final done?) return done;
  if (_done.length >= _mostDone) _done.clear();
  try {
    final tags = <Tagged>[], lines = setEquation(readEquation(text, isBlock: isBlock), isBlock: isBlock, measure: _measure, tags: tags);
    return _done[(text, isBlock)] = (lines: lines, tags: tags, wrong: null);
  } on Mistake catch (mistake) {
    return _done[(text, isBlock)] = (lines: const [], tags: const [], wrong: mistake.why);
  }
}

/// Why it cannot be drawn, as the end of "It cannot be drawn: …". `null` when it can.
String? wrongWith(String text, {required bool isBlock}) => _set(text, isBlock).wrong;

TextStyle _styleOf(String font, double size, Color? colour) => TextStyle(
  fontFamily: font.isEmpty ? Fonts.text : 'KaTeX_$font', fontFamilyFallback: font.isEmpty ? Fonts.others : null,
  fontSize: size, color: colour, height: 1, decoration: TextDecoration.none, fontWeight: FontWeight.normal, letterSpacing: 0, wordSpacing: 0,
);

(double, double, double) _measure(String text, double scale) {
  final painter = TextPainter(text: TextSpan(text: text, style: _styleOf('', 100, null)), textDirection: TextDirection.ltr)..layout();
  final width = painter.width / 100;
  painter.dispose();
  return (width * scale, 0.75 * scale, 0.2 * scale);
}

/// Cuts what an equation paints far from its place, over the words and buttons around it. Two letters are enough for all
/// that is usual: a sum without its height, a sign that leans, words next to it on a line of its own.
class _Near extends CustomClipper<Rect> {
  const _Near(this.em);
  final double em;
  @override
  Rect getClip(Size size) => (Offset.zero & size).inflate(2 * em);
  @override
  bool shouldReclip(_Near oldClipper) => em != oldClipper.em;
}

/// An equation in the middle of its own line. A longer one than the place can be moved.
class Equation extends StatelessWidget {
  const Equation(this.text, {super.key, this.size = Fonts.size, this.colour});
  final String text;

  /// Of the words around it.
  final double size;
  final Color? colour;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    final (:lines, :tags, :wrong) = _set(text, true);
    if (wrong != null) return Text.rich(TextSpan(children: _instead(text, wrong, look, size)), textAlign: TextAlign.center);
    return Semantics(label: text, excludeSemantics: true, child: ClipRect(
      clipper: _Near(size * _larger), child: tags.isEmpty ? _middle(look, [for (final line in lines) joined(line)]) : _tagged(look, lines, tags),
    ));
  }

  Widget _drawn(Look look, List<Box> lines) =>
      Column(mainAxisSize: MainAxisSize.min, spacing: size / 2, children: [for (final line in lines) _Drawn(line, size * _larger, colour ?? look.colours.text)]);

  Widget _middle(Look look, List<Box> lines) =>
      Center(child: SingleChildScrollView(scrollDirection: Axis.horizontal, child: _drawn(look, lines)));

  /// With its tags at the right end of the place, each on the line of its row.
  Widget _tagged(Look look, List<List<Box>> lines, List<Tagged> tags) {
    final wide = tags.map((tag) => tag.box.width).reduce(max), bodies = <Box>[], sides = <Box>[];
    for (final (i, line) in lines.indexed) {
      final body = joined(line), own = tags.where((tag) => tag.line == i);
      // Both have the same height, so that they stay next to each other.
      final height = own.fold(body.height, (most, tag) => max(most, tag.box.height - tag.down));
      final depth = own.fold(body.depth, (most, tag) => max(most, tag.box.depth + tag.down));
      bodies.add(Pile([(x: 0, y: 0, box: body)], body.width, height, depth));
      sides.add(Pile([for (final tag in own) (x: wide - tag.box.width, y: tag.down, box: tag.box)], wide, height, depth));
    }
    final side = wide * size * _larger, gap = SizedBox(width: size);
    return LayoutBuilder(builder: (context, constraints) {
      final isNarrow = constraints.maxWidth < 4 * (side + size) || !constraints.hasBoundedWidth;
      if (isNarrow) {
        return Center(child: SingleChildScrollView(
          scrollDirection: Axis.horizontal, child: Row(mainAxisSize: MainAxisSize.min, children: [_drawn(look, bodies), gap, _drawn(look, sides)]),
        ));
      }
      // As much room at the left, so that the equation stays in the middle.
      return Row(children: [SizedBox(width: side), gap, Expanded(child: _middle(look, bodies)), gap, _drawn(look, sides)]);
    });
  }
}

/// An equation between other words.
List<InlineSpan> equationSpans(String text, Look look, {double size = Fonts.size, Color? colour}) {
  final (:lines, tags: _, :wrong) = _set(text, false);
  if (wrong != null) return _instead(text, wrong, look, size);
  var isFirst = true;
  final spans = <InlineSpan>[];
  for (final (i, line) in lines.indexed) {
    if (i > 0) spans.add(const TextSpan(text: '\n'));
    for (final piece in line) {
      final drawn = ClipRect(clipper: _Near(size * _larger), child: _Drawn(piece, size * _larger, colour ?? look.colours.text));
      spans.add(WidgetSpan(
        alignment: PlaceholderAlignment.baseline, baseline: TextBaseline.alphabetic,
        // Only one piece says what the whole is.
        child: isFirst ? Semantics(label: text, excludeSemantics: true, child: drawn) : ExcludeSemantics(child: drawn),
      ));
      isFirst = false;
    }
  }
  return spans;
}

List<InlineSpan> _instead(String text, String wrong, Look look, double size) => [
  TextSpan(text: text, style: look.words(size: size, isCode: true)),
  TextSpan(text: ' It cannot be drawn: $wrong.', style: look.words(size: size, colour: look.colours.extreme)),
];

class _Drawn extends LeafRenderObjectWidget {
  const _Drawn(this.box, this.size, this.colour);
  final Box box;
  final double size;
  final Color colour;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderDrawn(box, size, colour);

  @override
  void updateRenderObject(BuildContext context, _RenderDrawn renderObject) => renderObject.change(box, size, colour);
}

class _RenderDrawn extends RenderBox {
  _RenderDrawn(this._box, this._em, this._colour);
  Box _box;
  double _em;
  Color _colour;

  /// Everything there is to paint. Made when it is painted for the first time.
  List<void Function(Canvas, Offset)>? _strokes;
  final _letters = <TextPainter>[];

  void change(Box box, double em, Color colour) {
    if (box == _box && em == _em && colour == _colour) return;
    final isSameSize = em == _em && box == _box;
    _box = box;
    _em = em;
    _colour = colour;
    _forget();
    isSameSize ? markNeedsPaint() : markNeedsLayout();
  }

  void _forget() {
    for (final letter in _letters) {
      letter.dispose();
    }
    _letters.clear();
    _strokes = null;
  }

  @override
  void dispose() {
    _forget();
    super.dispose();
  }

  Size get _own => Size(max(0, _box.width * _em), (_box.height + _box.depth) * _em);

  @override
  Size computeDryLayout(BoxConstraints constraints) => constraints.constrain(_own);
  @override
  void performLayout() => size = constraints.constrain(_own);
  @override
  double computeMinIntrinsicWidth(double height) => _own.width;
  @override
  double computeMaxIntrinsicWidth(double height) => _own.width;
  @override
  double computeMinIntrinsicHeight(double width) => _own.height;
  @override
  double computeMaxIntrinsicHeight(double width) => _own.height;
  @override
  double computeDistanceToActualBaseline(TextBaseline baseline) => _box.height * _em;
  @override
  double computeDryBaseline(BoxConstraints constraints, TextBaseline baseline) => _box.height * _em;
  @override
  bool hitTestSelf(Offset position) => true;

  @override
  void paint(PaintingContext context, Offset offset) {
    final strokes = _strokes ??= _strokesOf(_box);
    for (final stroke in strokes) {
      stroke(context.canvas, offset);
    }
  }

  List<void Function(Canvas, Offset)> _strokesOf(Box box) {
    final strokes = <void Function(Canvas, Offset)>[];
    _collect(box, 0, _box.height, strokes);
    return strokes;
  }

  Color _in(int? colour) => colour == null ? _colour : Color(0xff000000 | colour);

  /// `x` and `y` are where its baseline starts, in em.
  void _collect(Box box, double x, double y, List<void Function(Canvas, Offset)> strokes) {
    switch (box) {
      case Empty():
        break;
      case Pile(:final parts):
        for (final part in parts) {
          _collect(part.box, x + part.x, y + part.y, strokes);
        }
      case Letter(:final text, :final font, :final scale, :final colour):
        final letter = TextPainter(text: TextSpan(text: text, style: _styleOf(font, scale * _em, _in(colour))), textDirection: TextDirection.ltr)..layout();
        _letters.add(letter);
        final place = Offset(x * _em, y * _em - letter.computeDistanceToActualBaseline(TextBaseline.alphabetic));
        strokes.add((canvas, offset) => letter.paint(canvas, offset + place));
      case Rule(:final colour, :final frame?):
        final line = max(1.0, frame * _em), paint = Paint()..color = _in(colour)..style = PaintingStyle.stroke..strokeWidth = line;
        final rect = Rect.fromLTRB(x * _em, (y - box.height) * _em, (x + box.width) * _em, (y + box.depth) * _em).deflate(line / 2);
        strokes.add((canvas, offset) => canvas.drawRect(rect.shift(offset), paint));
      case Rule(:final colour, isDashed: true):
        final paint = Paint()..color = _in(colour), rect = Rect.fromLTRB(x * _em, (y - box.height) * _em, (x + box.width) * _em, y * _em);
        strokes.add((canvas, offset) {
          for (final piece in _dashes(_sharp(rect.shift(offset)))) {
            canvas.drawRect(piece, paint);
          }
        });
      case Rule(:final colour, :final isJoined):
        final paint = Paint()..color = _in(colour), rect = Rect.fromLTRB(x * _em, (y - box.height) * _em, (x + box.width) * _em, (y + box.depth) * _em);
        strokes.add((canvas, offset) => canvas.drawRect(isJoined ? rect.shift(offset) : _sharp(rect.shift(offset)), paint));
      case Shape(:final colour, :final from, :final to):
        final paint = Paint()..color = _in(colour), left = x * _em, top = (y - box.height) * _em;
        final path = readPath(box.path, across: box.across * _em, down: box.down * _em, at: Offset(left + box.moved * _em, top));
        // As wide as the place, but what is drawn may be a bit lower or higher than it.
        final clip = from == null ? null : Rect.fromLTRB(left + from * _em, top - _em, left + to! * _em, y * _em + _em);
        strokes.add((canvas, offset) {
          canvas.save();
          canvas.translate(offset.dx, offset.dy);
          if (clip != null) canvas.clipRect(clip);
          canvas.drawPath(path, paint);
          canvas.restore();
        });
    }
  }

  /// Pieces three times as long as the line is thick, with nearly as much between them. It starts and ends with one.
  static Iterable<Rect> _dashes(Rect line) {
    final isUp = line.width < line.height, long = isUp ? line.height : line.width, piece = 3 * (isUp ? line.width : line.height);
    final count = ((long / piece - 1) / 2).ceil().clamp(1, 1000), step = (long - piece) / count;
    return [
      for (var i = 0; i <= count; i++)
        isUp ? Rect.fromLTWH(line.left, line.top + i * step, line.width, piece) : Rect.fromLTWH(line.left + i * step, line.top, piece, line.height),
    ];
  }

  /// A thin line is at least one pixel thick and starts at a whole one. Between two, it would be grey.
  static Rect _sharp(Rect line) {
    if (line.width < line.height) return Rect.fromLTWH(line.left.roundToDouble(), line.top, max(1, line.width), line.height);
    return Rect.fromLTWH(line.left, line.top.roundToDouble(), line.width, max(1, line.height));
  }
}
