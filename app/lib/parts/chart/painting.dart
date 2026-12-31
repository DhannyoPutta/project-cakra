// How everything in a chart looks: which line, colour and strength each kind of shape has. The
// places come from `plot.dart`.

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/painting.dart';

import '../../look/theme.dart';
import 'letters.dart';
import 'paper.dart';
import 'pieces.dart';
import 'plot.dart';

/// Half as wide as a point of very many.
const _small = 1.8;

/// How strong the inside of these shapes is, so that one still sees what is behind.
const _strengths = {'zone': 0.18, 'area': 0.28, 'streams': 0.38, 'boxes': 0.4, 'bubbles': 0.55};

/// Over all that is not meant now.
const _dark = 0.74;

/// The lines across, behind everything.
List<Piece> linesOf(Plot plot, Paper paper) => [
  for (final y in plot.lines) PathPiece('M0,${y}H${plot.right}', stroke: paper.colours.gridStrong, thick: Shapes.line),
];

/// All that does not move, without the lines across and a cloud.
List<Piece> marksOf(Plot plot, Paper paper) {
  final marks = [
    for (final shape in plot.shapes)
      if (_piecesOf(shape, paper, plot.opacity) case final own when own.isNotEmpty)
        ...shape is Drawn && shape.window != null ? [GroupPiece(own, window: shape.window)] : own,
  ];
  return [if (plot.window case final window?) GroupPiece(marks, window: window) else ...marks, ...labelsOf(plot.labels, paper)];
}

/// The same pieces for far away, where nobody can read the words.
List<Piece> withoutWords(List<Piece> pieces) => [
  for (final one in pieces)
    if (one case GroupPiece(:final pieces, :final at, :final scale, :final opacity, :final window, :final round))
      GroupPiece(withoutWords(pieces), at: at, scale: scale, opacity: opacity, window: window, round: round)
    else if (one is! WordsPiece)
      one,
];

List<Piece> labelsOf(List<Label> labels, Paper paper) => [
  for (final Label(:x, :y, :words, :anchor, :isClear, :isOver, :ink, :isCalm) in labels)
    WordsPiece(
      x, y, words, lettersIn(ink != null ? paper.show(ink) : isClear ? paper.colours.text : paper.colours.soft, isStrong: ink != null && !isCalm), anchor: anchor,
      rim: isOver ? paper.colours.card : null, rimWide: Shapes.lineWirePicked,
    ),
];

List<Piece> _piecesOf(Shape shape, Paper paper, double? opacity) {
  switch (shape) {
    case Cloud() || FieldShape():
      return const [];
    case CellShape(:final box, :final paint, :final words):
      return [
        BoxPiece(box, round: Shapes.roundWell, fill: paper.show(paint.fill)),
        for (final (i, one) in words.indexed)
          WordsPiece(
            box.x + box.wide / 2, box.y + box.high / 2 + 4.5 + (i - (words.length - 1) / 2) * 15, one,
            lettersIn(paper.show(paint.ink), isStrong: i == 0 && words.length > 1), anchor: 'middle',
          ),
      ];
    case Drawn(:final kind, :final path, :final thick):
      final colours = paper.colours, own = shape.colour == '' ? null : paper.show(shape.colour);
      if (path.isEmpty) return const [];
      final (strength, inside) = (_strengths[kind], own ?? const Color(0xff000000));
      final fill = strength == null ? inside : inside.withValues(alpha: inside.a * strength);
      PathPiece line(double wide, {Color? colour, List<double>? dashes, bool isRound = false, bool hasRoundEnds = false}) =>
          PathPiece(path, stroke: colour ?? own, thick: thick ?? wide, dashes: dashes, isRound: isRound, hasRoundEnds: hasRoundEnds);
      final piece = switch (kind) {
        'line' => line(Shapes.lineSeries, isRound: true, hasRoundEnds: true),
        'hollow' => line(Shapes.lineSeries),
        'dashes' => line(Shapes.lineRule, dashes: Shapes.dashRule),
        'longDashes' => line(Shapes.line, dashes: Shapes.dashLong, isRound: true),
        'threads' => line(Shapes.line, colour: own?.withValues(alpha: 0.45), isRound: true),
        'looseThreads' => line(Shapes.line, colour: own?.withValues(alpha: 0.45), dashes: Shapes.dashRule, isRound: true),
        'scales' => line(Shapes.lineRule, colour: colours.tagEdge),
        'upright' => line(Shapes.line, colour: colours.gridStrong),
        'whiskers' => line(Shapes.lineWhisker),
        'middles' => line(Shapes.lineChosen, colour: colours.amountHigh),
        'reaches' => line(Shapes.lineWhisker, colour: colours.text),
        'specks' => line(Shapes.pointSmall, colour: own?.withValues(alpha: 0.8), hasRoundEnds: true),
        'far' => line(Shapes.point, hasRoundEnds: true),
        'rule' => line(Shapes.lineRule, colour: own ?? colours.text, dashes: Shapes.dashRule),
        'event' => line(Shapes.lineRule, colour: own ?? colours.note, dashes: Shapes.dashRule),
        'wells' => PathPiece(path, fill: colours.well),
        // A thin edge between two that touch each other.
        'signs' || 'hexagons' => PathPiece(path, fill: fill, stroke: colours.card, thick: Shapes.line),
        'bubbles' => PathPiece(path, fill: fill, stroke: own, thick: Shapes.line),
        _ => PathPiece(path, fill: fill, isApart: shape.isThin),
      };
      final isCalm = opacity != null && opacity < 1 && kind != 'rule' && kind != 'event' && kind != 'zone';
      return [
        // Nothing behind a box may shine through it.
        if (kind == 'boxes') PathPiece(path, fill: colours.card),
        if (isCalm) GroupPiece([piece], opacity: opacity) else piece,
      ];
  }
}

/// The chosen one again, over all the rest.
List<Piece> chosenOf(Hit hit, Plot plot, Paper paper) {
  final colours = paper.colours, at = hit.at;
  Piece dot(double x, double y, double half, String colour) => PathPiece(
    'M${x - half},${y}a$half,$half 0 1 1 ${2 * half},0a$half,$half 0 1 1 ${-2 * half},0z', fill: paper.show(colour), stroke: colours.card, thick: Shapes.lineChosen,
  );
  return switch (hit.chosen) {
    ChosenBox(:final box) => [
      BoxPiece((x: box.x, y: box.y, wide: box.wide, high: max(1, box.high)), round: Shapes.roundWell, stroke: colours.frame, thick: Shapes.lineSeries),
    ],
    ChosenPath(:final path) => [PathPiece(path, stroke: colours.frame, thick: Shapes.lineSeries)],
    ChosenLit(:final shapes, :final labels) => [
      BoxPiece((x: 0, y: 0, wide: plot.width, high: plot.height), fill: colours.card.withValues(alpha: _dark)),
      for (final shape in shapes) ..._piecesOf(shape, paper, null),
      ...labelsOf(labels, paper),
    ],
    ChosenDot(:final colour) => [dot(at.x, at.y, 5, colour)],
    ChosenPlace(:final spots) => [
      PathPiece('M${at.x},${plot.top}V${plot.bottom}', stroke: colours.soft, thick: Shapes.line),
      for (final (:x, :y, :colour) in spots) dot(x, y, 4, colour),
    ],
  };
}

/// What shows when the button comes up after a drag.
List<Piece> draggedOf(double from, double to, Plot plot, Paper paper) {
  final Plot(:top, :bottom) = plot;
  final main = paper.colours.main;
  return [
    BoxPiece((x: min(from, to), y: top, wide: (to - from).abs(), high: bottom - top), fill: main.withValues(alpha: 0.2)),
    PathPiece('M$from,${top}V${bottom}M$to,${top}V$bottom', stroke: main, thick: Shapes.line),
  ];
}

bool hasCloud(Plot plot) => plot.shapes.any((shape) => shape is Cloud || shape is FieldShape);

/// Very many points or cells as one image, so that nothing has to be painted again while the pointer
/// moves. `sharp` is how many pixels of the screen one of the app has.
ui.Image cloudOf(Plot plot, Paper paper, double sharp) {
  final recorder = ui.PictureRecorder(), canvas = Canvas(recorder)..scale(sharp);
  final opacity = plot.opacity ?? 1.0, many = plot.shapes.fold(0, (all, shape) => all + (shape is Cloud ? shape.spots.length ~/ 2 : 0));
  // The less room each has, the more of them have to be on one place to be seen well.
  final strength = many == 0 ? 1.0 : opacity * (0.09 * sqrt(plot.width * plot.height / many)).clamp(0.08, 0.7);
  for (final shape in plot.shapes) {
    if (shape case Cloud(:final spots, :final colour)) {
      canvas.drawRawPoints(ui.PointMode.points, Float32List.fromList(spots), Paint()
        ..color = paper.show(colour).withValues(alpha: strength)
        ..strokeWidth = 2 * _small
        ..strokeCap = StrokeCap.round);
    } else if (shape is FieldShape) {
      _paintField(canvas, shape, paper, sharp, opacity);
    }
  }
  final picture = recorder.endRecording();
  final image = picture.toImageSync(max(1, (plot.width * sharp).ceil()), max(1, (plot.height * sharp).ceil()));
  picture.dispose();
  return image;
}

/// Each cell begins at a whole pixel of the screen, or thin lines would show between them.
void _paintField(Canvas canvas, FieldShape field, Paper paper, double sharp, double opacity) {
  double whole(double at) => (at * sharp + 0.5).floor() / sharp;
  final xs = field.across.map(whole).toList(), ys = field.up.map(whole).toList(), rows = ys.length - 1;
  final paint = Paint()..isAntiAlias = false;
  for (final (i, fill) in field.fills.indexed) {
    final column = i ~/ rows, row = i % rows;
    final colour = paper.show(fill);
    canvas.drawRect(Rect.fromLTRB(xs[column], ys[row + 1], xs[column + 1], ys[row]), paint..color = colour.withValues(alpha: colour.a * opacity));
  }
}
