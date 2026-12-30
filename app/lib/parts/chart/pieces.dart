// What a picture is made of. The same pieces are painted in the app and written into a file, so
// that both look the same.

import 'dart:ui' as ui;

import 'package:flutter/rendering.dart' show CustomPainter;
import 'package:flutter/painting.dart';

import '../../look/path.dart' show dashed;
import 'outline.dart';
import 'plot.dart' show Box;

sealed class Piece {
  const Piece();
  void paint(Canvas canvas);

  /// Does the work that can go wrong, so that it does while the chart is built and not while it is painted.
  void prepare() {}
}

Paint _line(Color colour, double thick) => Paint()
  ..color = colour
  ..strokeWidth = thick
  ..style = PaintingStyle.stroke;

Rect rectOf(Box box) => Rect.fromLTWH(box.x, box.y, box.wide, box.high);

/// Paints pieces. Whoever saves a drawing of the app takes them from here.
abstract class PiecedIn extends CustomPainter {
  const PiecedIn({super.repaint});
  List<Piece> piecesIn(Size size);

  @override
  void paint(Canvas canvas, Size size) {
    for (final piece in piecesIn(size)) {
      piece.paint(canvas);
    }
  }
}

/// The same for pieces that know themselves how large they are.
abstract class Pieced extends PiecedIn {
  const Pieced({super.repaint});
  List<Piece> get pieces;

  @override
  List<Piece> piecesIn(Size size) => pieces;
}

class PiecesPainter extends Pieced {
  const PiecesPainter(this.pieces);
  @override
  final List<Piece> pieces;

  @override
  bool shouldRepaint(PiecesPainter old) => !identical(old.pieces, pieces);
}

/// Changes no colour. Without any filter, Flutter would paint straight onto the rest after all.
const _asItIs = ColorFilter.matrix([1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0]);

class PathPiece extends Piece {
  PathPiece(this.path, {this.fill, this.stroke, this.thick = 1, this.dashes, this.isRound = false, this.hasRoundEnds = false, this.isApart = false});
  final String path;
  final Color? fill, stroke;
  final double thick;
  final List<double>? dashes;

  /// Where two of its lines meet.
  final bool isRound;
  final bool hasRoundEnds;

  /// It is painted by itself first, and then laid over the rest. Thin things that share pixels need
  /// that, or a graphics card adds up their colours.
  final bool isApart;
  late final Path _outline = outlineOf(path);
  late final Path _edge = dashes == null ? _outline : dashed(_outline, dashes!);

  @override
  void prepare() => _edge;

  @override
  void paint(Canvas canvas) {
    if (isApart) canvas.saveLayer(_outline.getBounds().inflate(thick), Paint()..colorFilter = _asItIs);
    if (fill case final fill?) canvas.drawPath(_outline, Paint()..color = fill);
    if (stroke case final stroke?) {
      canvas.drawPath(_edge, _line(stroke, thick)
        ..strokeCap = hasRoundEnds ? StrokeCap.round : StrokeCap.butt
        ..strokeJoin = isRound ? StrokeJoin.round : StrokeJoin.miter);
    }
    if (isApart) canvas.restore();
  }
}

class BoxPiece extends Piece {
  const BoxPiece(this.box, {this.round = 0, this.fill, this.ramp, this.stroke, this.thick = 1});
  final Box box;
  final double round, thick;
  final Color? fill, stroke;

  /// Instead of one colour.
  final LinearGradient? ramp;

  @override
  void paint(Canvas canvas) {
    final rect = rectOf(box), whole = RRect.fromRectAndRadius(rect, Radius.circular(round));
    if (ramp case final ramp?) canvas.drawRRect(whole, Paint()..shader = ramp.createShader(rect));
    if (fill case final fill?) canvas.drawRRect(whole, Paint()..color = fill);
    if (stroke case final stroke?) canvas.drawRRect(whole, _line(stroke, thick));
  }
}

class WordsPiece extends Piece {
  WordsPiece(this.x, this.y, this.words, this.style, {this.anchor = 'start', this.rim, this.rimWide = 0});
  final double x;

  /// Where the letters stand on, and not where their box begins.
  final double y;
  final String words;
  final TextStyle style;

  /// Whether `x` is their `start`, `middle` or `end`.
  final String anchor;

  /// Around the letters, so that one can read them on a line.
  final Color? rim;
  final double rimWide;

  void _paint(Canvas canvas, TextStyle style) {
    final painter = TextPainter(text: TextSpan(text: words, style: style), textDirection: TextDirection.ltr, maxLines: 1)..layout();
    final left = x - switch (anchor) { 'middle' => painter.width / 2, 'end' => painter.width, _ => 0 };
    painter
      ..paint(canvas, Offset(left, y - painter.computeDistanceToActualBaseline(TextBaseline.alphabetic)))
      ..dispose();
  }

  @override
  void paint(Canvas canvas) {
    if (rim case final rim?) {
      // A style has one colour or a pen, and never both.
      _paint(canvas, TextStyle(
        fontFamily: style.fontFamily, fontFamilyFallback: style.fontFamilyFallback, fontSize: style.fontSize, fontWeight: style.fontWeight, height: style.height,
        fontFeatures: style.fontFeatures, foreground: _line(rim, rimWide)..strokeJoin = StrokeJoin.round,
      ));
    }
    _paint(canvas, style);
  }
}

/// Points or an image. Whoever made `image` also ends it.
class ImagePiece extends Piece {
  const ImagePiece(this.box, this.image);
  final Box box;
  final ui.Image image;

  @override
  void paint(Canvas canvas) {
    final size = Size(image.width.toDouble(), image.height.toDouble());
    canvas.drawImageRect(image, Offset.zero & size, rectOf(box), Paint()..filterQuality = FilterQuality.medium);
  }
}

class GroupPiece extends Piece {
  const GroupPiece(this.pieces, {this.at = Offset.zero, this.scale = 1, this.opacity = 1, this.window, this.round = 0});
  final List<Piece> pieces;

  /// How far all of it is moved.
  final Offset at;
  final double scale, opacity;

  /// Nothing outside of it shows. It moves along. `round` are its corners.
  final Box? window;
  final double round;

  @override
  void prepare() {
    for (final piece in pieces) {
      piece.prepare();
    }
  }

  @override
  void paint(Canvas canvas) {
    canvas
      ..save()
      ..translate(at.dx, at.dy)
      ..scale(scale);
    if (window case final window?) canvas.clipRRect(RRect.fromRectAndRadius(rectOf(window), Radius.circular(round)));
    if (opacity < 1) canvas.saveLayer(null, Paint()..color = Color.fromRGBO(0, 0, 0, opacity));
    for (final piece in pieces) {
      piece.paint(canvas);
    }
    if (opacity < 1) canvas.restore();
    canvas.restore();
  }
}
