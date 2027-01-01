// The colours of the marks and of the pitches, and how the waves are drawn into a lane.

import 'dart:async';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

import '../../look/mixing.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/photo.dart' show paintPhoto;
import 'told.dart';

/// Of a kind of marks. Never orange, which says that something is wrong. Kinds after the third one
/// share the last colour, and their words tell them apart.
Color colourOf(int kind, Look look) => switch (kind) {
  0 => look.colours.seriesTeal, 1 => look.colours.wirePurple, 2 => look.colours.wirePink, _ => look.colours.seriesGrey,
};

/// What is so many decibels below the loudest value gets the weakest colour. An ear does not hear it beside that either.
const _quietest = 64.0;

/// The pitches as a picture, one dot for each place and row. `loudest` is how much of the largest
/// possible wave the loudest value has, and it gets the strongest colour everywhere in the file.
Future<ui.Image> pictureOf(Strengths said, Look look, {required double loudest}) {
  final colours = look.colours, top = 255 + 40 * log(loudest) / ln10, bottom = top - 2 * _quietest;
  Color at(double share) => share <= Shapes.amountMain
      ? mix(colours.amountLow, colours.amountMain, share / Shapes.amountMain) : mix(colours.amountMain, colours.amountHigh, (share - Shapes.amountMain) / (1 - Shapes.amountMain));
  final table = Uint32List(256);
  for (var level = 1; level < 256; level++) {
    final colour = at(((level - bottom) / (top - bottom)).clamp(0.0, 1.0)).toARGB32();
    table[level] = 0xff000000 | (colour & 0xff) << 16 | colour & 0xff00 | colour >> 16 & 0xff;
  }
  final dots = Uint32List(said.strong.length);
  for (var i = 0; i < dots.length; i++) {
    dots[i] = table[said.strong[i]];
  }
  final done = Completer<ui.Image>();
  paintPhoto(dots.buffer.asUint8List(), said.places, said.rows, done.complete);
  return done.future;
}

/// From where to where one sees.
typedef Sight = ({double from, double to});

/// Where the values of a channel stand: the lowest one of its scale at the bottom of the lane.
class Lane {
  const Lane(this.box, this.low, this.high);
  final Rect box;
  final double low, high;

  double yOf(double value) => box.bottom - (value - low) / (high - low) * box.height;
}

/// Where on the screen a wave reaches an edge: `full` is the end of what the file can hold, and
/// `cut` the end of the scale of the lane.
class Edges {
  final full = (top: <double>[], bottom: <double>[]), cut = (top: <double>[], bottom: <double>[]);
}

/// Draws short lines at the edges of a lane where a wave does not end by itself.
void paintEdges(Canvas canvas, Rect box, Edges edges, {required Color full, required Color cut}) {
  for (final (all, colour, high) in [(edges.cut, cut, 2.0), (edges.full, full, 3.0)]) {
    for (final (some, y) in [(all.top, box.top - 1 + high / 2), (all.bottom, box.bottom + 1 - high / 2)]) {
      final dots = Float32List(some.length * 4);
      for (final (i, x) in some.indexed) {
        dots.setAll(i * 4, [x - 1, y, x + 1, y]);
      }
      canvas.drawRawPoints(ui.PointMode.lines, dots, Paint()
        ..color = colour
        ..strokeWidth = high);
    }
  }
}

/// Draws what a channel has between two places. Each place becomes a line from its lowest to its
/// highest value. Values that are far enough apart are dots with a line between them.
Edges paintWave(Canvas canvas, Lane lane, Drawn drawn, StripWindow window, Sight sight, Color colour, {({double low, double high})? full, double from = 0, double? to}) {
  final box = lane.box, wide = box.width, right = to ?? wide, long = sight.to - sight.from, edges = Edges();
  if (right <= from || long <= 0) return edges;
  canvas
    ..save()
    ..clipRect(Rect.fromLTRB(box.left + from, box.top - 1, box.left + right, box.bottom + 1));
  double xOf(double place) => box.left + (place - sight.from) / long * wide;
  final paint = Paint()..color = colour;
  void see(double x, double low, double high) {
    if (full != null && low <= full.low) edges.full.bottom.add(x);
    if (full != null && high >= full.high) edges.full.top.add(x);
    if (low < lane.low) edges.cut.bottom.add(x);
    if (high > lane.high) edges.cut.top.add(x);
  }

  final low = drawn.low, high = drawn.high;
  if (low != null && high != null) {
    final each = window.wide / long * wide, first = xOf(window.from);
    final start = max(0, ((box.left + from - first) / each).floor()), end = min(low.length, ((box.left + right - first) / each).ceil() + 1);
    if (end > start) {
      // As one batch of triangles: thousands of lines with smooth edges take longer than a frame.
      final bars = Float32List((end - start) * 12), half = max(1, each) / 2;
      var many = 0, before = double.nan, beforeTo = double.nan;
      for (var i = start; i < end; i++) {
        var least = low[i].toDouble(), most = high[i].toDouble();
        if (least.isNaN) {
          before = double.nan;
          continue;
        }
        final x = first + (i + 0.5) * each;
        see(x, least, most);
        // Neighbours touch each other, because the values between them were there too.
        final (own, ownTo) = (least, most);
        if (!before.isNaN) {
          if (least > beforeTo) least = beforeTo;
          if (most < before) most = before;
        }
        (before, beforeTo) = (own, ownTo);
        var top = lane.yOf(most).clamp(box.top, box.bottom), bottom = lane.yOf(least).clamp(box.top, box.bottom);
        if (bottom - top < _thin) (top, bottom) = ((top + bottom - _thin) / 2, (top + bottom + _thin) / 2);
        final left = x - half, side = x + half;
        bars[many] = bars[many + 4] = bars[many + 10] = left;
        bars[many + 2] = bars[many + 6] = bars[many + 8] = side;
        bars[many + 1] = bars[many + 3] = bars[many + 7] = top;
        bars[many + 5] = bars[many + 9] = bars[many + 11] = bottom;
        many += 12;
      }
      if (many > 0) {
        final all = ui.Vertices.raw(ui.VertexMode.triangles, Float32List.sublistView(bars, 0, many));
        canvas.drawVertices(all, BlendMode.src, paint);
        all.dispose();
      }
    }
  }
  paint
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  for (final piece in drawn.pieces) {
    final each = piece.every / long * wide, first = xOf(piece.at), values = piece.values;
    final start = max(0, ((box.left + from - first) / each).floor()), end = min(values.length, ((box.left + right - first) / each).ceil() + 1);
    // What is no number breaks the line.
    for (var i = start; i < end;) {
      while (i < end && values[i].isNaN) {
        i++;
      }
      final begin = i;
      while (i < end && !values[i].isNaN) {
        i++;
      }
      if (i == begin) continue;
      final points = Float32List((i - begin) * 2);
      for (var k = begin; k < i; k++) {
        final x = first + k * each, value = values[k].toDouble();
        see(x, value, value);
        points[(k - begin) * 2] = x;
        points[(k - begin) * 2 + 1] = lane.yOf(value).clamp(box.top, box.bottom);
      }
      // One curve, and not a line with two round ends for each step of it.
      final curve = Path()..moveTo(points[0], points[1]);
      for (var k = 2; k < points.length; k += 2) {
        curve.lineTo(points[k], points[k + 1]);
      }
      canvas.drawPath(curve, paint
        ..style = PaintingStyle.stroke
        ..strokeWidth = _thin);
      if (each >= _dotsFrom || i - begin == 1) canvas.drawRawPoints(ui.PointMode.points, points, paint..strokeWidth = min(_dot, max(3, each * 0.6)));
    }
  }
  canvas.restore();
  return edges;
}

const _thin = 1.3, _dot = 5.0, _dotsFrom = 5.0;
