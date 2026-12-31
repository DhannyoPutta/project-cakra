// Paints what is on the canvas: the grid, the wires, the cards and the beginnings of the stories.
// Nothing here is built from widgets, so that moving, zooming and dragging only paint again.

import 'dart:ui' as ui;

import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart' show CustomPainter;

import '../look/path.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import 'cards.dart';
import 'face.dart';
import 'grid.dart';
import 'scene.dart';
import 'view.dart';

/// Shift goes from one strong line of the grid to the next.
const strongLine = 5;

/// How strong a card is where a wire cannot end, and one that is held.
const closedStrength = 0.38, heldStrength = 0.9;

/// Of what the project was before a mistake.
const oldStrength = 0.55;

/// How far the word of a wire is above its arrow.
const _aboveArrow = 11.0;

/// What stands out of a card: its connection points, a frame around it and the words above that.
const _around = 28.0;

/// The drawings that are kept: those of the cards, the notes and the words on wires.
class Drawings {
  final faces = Faces();
  final _notes = <String, (String, Size, ui.Picture)>{};
  final _words = <String, (TextPainter, TextPainter)>{};
  Look? _look;

  void show(Scene scene, Look look, Map<String, ui.Image> pictures) {
    // A new one can say the same as the one before.
    (String, String?) colours(Look look) => (look.side, look.looks.canvas[look.side]);
    final isSame = _look != null && colours(look) == colours(_look!);
    faces.show(scene.cards, isSame ? _look! : look, pictures);
    if (isSame) return;
    _look = look;
    _forget();
  }

  void _forget() {
    for (final (_, _, picture) in _notes.values) {
      picture.dispose();
    }
    for (final (rim, word) in _words.values) {
      rim.dispose();
      word.dispose();
    }
    _notes.clear();
    _words.clear();
  }

  void dispose() {
    faces.dispose();
    _forget();
  }

  /// The word of a wire, with a rim in the colour of the board, so that no wire runs through it.
  void _drawWord(Canvas canvas, String label, Offset middle, double strength) {
    final (rim, word) = _words[label] ??= _layWord(label);
    final at = Offset(middle.dx - word.width / 2, middle.dy - _aboveArrow - word.computeDistanceToActualBaseline(TextBaseline.alphabetic));
    if (strength < 1) canvas.saveLayer((at & word.size).inflate(Shapes.lineRim), Paint()..color = Color.fromRGBO(0, 0, 0, strength));
    rim.paint(canvas, at);
    word.paint(canvas, at);
    if (strength < 1) canvas.restore();
  }

  (TextPainter, TextPainter) _layWord(String label) {
    final OnCanvas(:back, :soft) = _look!.canvas;
    final style = _look!.words(size: Fonts.small, isCode: true, colour: soft);
    final rim = Paint()
      ..color = back
      ..style = PaintingStyle.stroke
      ..strokeWidth = Shapes.lineRim
      ..strokeJoin = StrokeJoin.round;
    // A style with a brush of its own takes no colour.
    final around = TextStyle(fontFamily: style.fontFamily, fontFamilyFallback: style.fontFamilyFallback, fontSize: style.fontSize, height: style.height, leadingDistribution: style.leadingDistribution, foreground: rim);
    return (layText(label, around), layText(label, style));
  }

  void _drawNote(Canvas canvas, String name, String words, Rect box) {
    var kept = _notes[name];
    if (kept == null || kept.$1 != words || kept.$2 != box.size) {
      kept?.$3.dispose();
      kept = _notes[name] = (words, box.size, _recordNote(name, words, box.size));
    }
    canvas
      ..save()
      ..translate(box.left, box.top)
      ..drawPicture(kept.$3)
      ..restore();
  }

  ui.Picture _recordNote(String name, String words, Size size) {
    final recorder = ui.PictureRecorder(), canvas = Canvas(recorder), colours = _look!.colours, box = Offset.zero & size;
    const left = 10.0, line = 15.0;
    canvas.drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(Shapes.round)), Paint()..color = colours.story);
    frame(canvas, box, Shapes.line, colours.tagEdge);
    final style = _look!.words(size: Fonts.tag, line: line), room = size.width - 2 * left;
    layText(name, style.copyWith(fontWeight: Fonts.strong), room: room)
      ..paint(canvas, const Offset(left, 5))
      ..dispose();
    layText(words, style.copyWith(color: colours.soft), room: room, lines: 2)
      ..paint(canvas, const Offset(left, 5 + line))
      ..dispose();
    return recorder.endRecording();
  }
}

Paint _stroke(Color colour, double width) => Paint()
  ..color = colour
  ..style = PaintingStyle.stroke
  ..strokeWidth = width;

/// What it needs to paint besides the scene. `focused` is the card with the keyboard, if somebody uses that.
class World {
  const World({required this.scene, required this.drawings, required this.look, required this.pixel, required this.focused, required this.secondsOf, this.strength = 1});
  final Scene scene;
  final Drawings drawings;
  final Look look;

  /// How many dots of the screen one pixel is.
  final double pixel;
  final String? focused;

  /// How long the step of a card runs by now.
  final double Function(Card card) secondsOf;

  /// Below 1, all that is on the ground is dim.
  final double strength;

  void _onBoard(Canvas canvas, void Function() paint) {
    canvas
      ..save()
      ..translate(scene.view.at.dx, scene.view.at.dy)
      ..scale(scene.view.zoom);
    paint();
    canvas.restore();
  }

  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = look.canvas.back);
    _paintGrid(canvas, size);
    if (strength < 1) canvas.saveLayer(Offset.zero & size, Paint()..color = Color.fromRGBO(0, 0, 0, strength));
    _onBoard(canvas, () {
      final seen = seenIn(scene.view, size);
      if (scene.drag case final drag?) _paintLanding(canvas, drag);
      _paintWires(canvas, [for (final MapEntry(:key, :value) in scene.ways.entries) if (!scene.moves(key) && value.box.overlaps(seen)) (key, value)]);
      _paintWires(canvas, scene.heldWays);
      _paintCards(canvas, seen);
      for (final MapEntry(key: name, value: box) in scene.notes.entries) {
        // The one of a card that is dragged would be in the way.
        if (name != scene.held?.name && box.overlaps(seen)) drawings._drawNote(canvas, name, scene.stories[name]!, box);
      }
      for (final (from, to) in scene.loose) {
        final (first, second) = pullsOf(stopAt(from), to);
        final way = Path()
          ..moveTo(from.dx, from.dy)
          ..cubicTo(first.dx, first.dy, second.dx, second.dy, to.dx, to.dy);
        canvas.drawPath(dashed(way, Shapes.dash), _stroke(look.canvas.main, Shapes.lineWire));
      }
    });
    if (strength < 1) canvas.restore();
  }

  /// The card that is dragged is above everything else, also above the charts.
  void paintHeld(Canvas canvas) {
    final card = scene.byName[scene.held?.name];
    if (card != null && card.chart == null) _onBoard(canvas, () => _paintFaded(canvas, [card], heldStrength * strength));
  }

  /// Every line is on whole dots of the screen, so that all are equally sharp.
  void _paintGrid(Canvas canvas, Size size) {
    void lines(double step, Color colour) {
      final points = <Offset>[];
      double exact(double at) => (at * pixel).floor() / pixel + 0.5;
      for (var x = scene.view.at.dx % step; x < size.width; x += step) {
        points.addAll([Offset(exact(x), 0), Offset(exact(x), size.height)]);
      }
      for (var y = scene.view.at.dy % step; y < size.height; y += step) {
        points.addAll([Offset(0, exact(y)), Offset(size.width, exact(y))]);
      }
      canvas.drawPoints(ui.PointMode.lines, points, _stroke(colour, Shapes.line));
    }

    final step = square * scene.view.zoom;
    // Far away, the fine lines would only be grey.
    if (step >= square / 2) lines(step, look.canvas.gridFine);
    lines(strongLine * step, look.canvas.gridStrong);
  }

  /// Where the card would land, and with which cards it would be level there.
  void _paintLanding(Canvas canvas, Drag drag) {
    final line = _stroke(look.canvas.main, Shapes.line), all = Path();
    all.addRRect(RRect.fromRectAndRadius(drag.landing.deflate(Shapes.line / 2), const Radius.circular(Shapes.round)));
    for (final (:from, :to) in levelWith(drag.landing, drag.others)) {
      all
        ..moveTo(from.dx, from.dy)
        ..lineTo(to.dx, to.dy);
    }
    canvas.drawPath(dashed(all, Shapes.dash), line);
  }

  void _paintWires(Canvas canvas, List<(Wire, Way)> wires) {
    final Scene(:chosen, :picked) = scene;
    final OnCanvas(:wire, :main, :text) = look.canvas;
    // One with a colour keeps it, and only gets thicker or calmer.
    ({Paint plain, Paint calm, Paint own, Paint clicked}) paintsOf(Color? colour) => (
      plain: _stroke(colour ?? wire, Shapes.lineWire), calm: _stroke((colour ?? wire).withValues(alpha: Shapes.calmWire), Shapes.lineWire),
      own: _stroke(colour ?? main, colour == null ? Shapes.lineWire : Shapes.lineWireOwn), clicked: _stroke(colour ?? text, Shapes.lineWirePicked),
    );
    final usual = paintsOf(null), coloured = {for (final name in scene.colours.values.toSet()) name: paintsOf(look.canvas.wires[name])};
    for (final (wire, way) in wires) {
      final isOwn = wire.from == chosen || wire.to == chosen;
      final (:plain, :calm, :own, :clicked) = coloured[scene.colours[wire]] ?? usual;
      canvas.drawPath(way.path, wire == picked ? clicked : isOwn ? own : isCalm(wire, chosen, picked) ? calm : plain);
    }
    // The words come last, so that no wire is drawn over them.
    for (final (wire, way) in wires) {
      if (wire.label case final label?) drawings._drawWord(canvas, label, middleOf(way.points), isCalm(wire, chosen, picked) ? Shapes.calmWire : 1);
    }
  }

  void _paintCards(Canvas canvas, Rect seen) {
    final far = seen.inflate(_around), held = scene.held?.name, closed = <Card>[];
    for (final card in scene.cards) {
      if (card.chart != null || card.name == held || !scene.boxes[card.name]!.overlaps(far)) continue;
      // The one that the wire comes from is no place for it, but one looks at it.
      final isClosed = scene.closed.contains(card.name) && card.name != scene.pulled?.from.step;
      isClosed ? closed.add(card) : _paintCard(canvas, card);
    }
    _paintFaded(canvas, closed, closedStrength);
  }

  /// All in one layer, because each layer takes time.
  void _paintFaded(Canvas canvas, List<Card> cards, double strength) {
    if (cards.isEmpty) return;
    final all = cards.map((card) => scene.placeOf(card.name) & card.size).reduce((one, other) => one.expandToInclude(other));
    canvas.saveLayer(all.inflate(_around), Paint()..color = Color.fromRGBO(0, 0, 0, strength));
    for (final card in cards) {
      _paintCard(canvas, card);
    }
    canvas.restore();
  }

  void _paintCard(Canvas canvas, Card card) {
    final at = scene.placeOf(card.name), box = Offset.zero & card.size, colours = look.colours, isFar = scene.isFar;
    canvas
      ..save()
      ..translate(at.dx, at.dy)
      ..drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(Shapes.round)), Paint()..color = colours.card);
    final isChosen = card.name == scene.chosen || card.name == scene.target, isFailed = card.foot.tone == 'extreme';
    frame(canvas, box, isChosen || isFailed ? Shapes.lineChosen : Shapes.line, isChosen ? colours.main : isFailed ? colours.extreme : look.canvas.edge);
    // Larger than it is, the image would not be sharp, and then there are few cards.
    drawings.faces.of(card).draw(canvas, isFar: isFar, isZooming: scene.isZooming && scene.view.zoom <= 1);
    if (!isFar && card.name == scene.overFold && !scene.isHolding) drawFoldOver(canvas, card, look);
    if (!isFar && card.foot.seconds != null) drawClock(canvas, card, look, secondsOf(card));
    if (card.name == focused) paintRing(canvas, box, look.canvas.text);
    canvas.restore();
  }
}

/// Around the card that has the keyboard.
void paintRing(Canvas canvas, Rect box, Color colour) => canvas.drawRRect(
  RRect.fromRectAndRadius(box.inflate(1.5 * Shapes.focus), const Radius.circular(Shapes.round + 1.5 * Shapes.focus)),
  _stroke(colour, Shapes.focus),
);

/// Paints the world whenever something on it moves.
class WorldPainter extends CustomPainter {
  WorldPainter(this.world, {this.isHeld = false}) : super(repaint: world.scene);
  final World world;

  /// Whether it is only for the card that is dragged.
  final bool isHeld;

  @override
  void paint(Canvas canvas, Size size) => isHeld ? world.paintHeld(canvas) : world.paint(canvas, size);

  @override
  bool shouldRepaint(WorldPainter old) => old.world != world;
  @override
  bool hitTest(Offset position) => !isHeld;
}
