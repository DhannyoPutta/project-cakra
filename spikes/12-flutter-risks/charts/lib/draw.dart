// Draws a chart, and says what is under the pointer.

import 'package:flutter/widgets.dart';

import 'chart.dart';
import 'look.dart' as look;

const _tabular = [FontFeature.tabularFigures()];

/// A text of 13 on lines of 20, as on the cards of the page.
TextStyle calm({Color? colour, double size = 13, double line = 20, FontWeight? weight}) =>
    TextStyle(fontFamily: look.words, fontSize: size, height: line / size, leadingDistribution: TextLeadingDistribution.even, color: colour ?? look.text, fontWeight: weight, fontFeatures: _tabular);

class Drawing extends CustomPainter {
  Drawing(this.chart, this.plot, this.at);
  final Chart chart;
  final Plot plot;
  final double? at;

  /// Each word with its place, for the test.
  static Iterable<(Label, TextPainter, Offset)> placed(Plot plot) sync* {
    for (final label in plot.labels) {
      final painter = TextPainter(text: TextSpan(text: label.words, style: tag.copyWith(fontFeatures: _tabular)), textDirection: TextDirection.ltr)..layout();
      yield (label, painter, Offset(label.x - painter.width * label.anchor, label.y - painter.computeDistanceToActualBaseline(TextBaseline.alphabetic)));
    }
  }

  @override
  void paint(Canvas canvas, Size size) {
    final Plot(:xOf, :yOf) = plot;
    final grid = Paint()..color = look.gridStrong;
    for (final y in plot.lines) {
      canvas.drawLine(Offset(0, y), Offset(plot.right, y), grid);
    }
    for (final mark in chart.marks) {
      final colour = hues[mark.hue]!;
      switch (mark.way) {
        case 'bars':
          for (final box in plot.boxes[mark]!) {
            canvas.drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(2)), Paint()..color = colour);
          }
        case 'dots':
          for (final (at, value, _) in mark.points) {
            if (value != null) canvas.drawCircle(Offset(xOf(at), yOf(value)), 2.5, Paint()..color = colour);
          }
        case 'area':
          for (final run in runsOf(mark.points)) {
            final path = Path()..addPolygon([for (final (at, low, _) in run) Offset(xOf(at), yOf(low!)), for (final (at, _, high) in run.reversed) Offset(xOf(at), yOf(high ?? 0))], true);
            canvas.drawPath(path, Paint()..color = colour.withValues(alpha: 0.28));
          }
        case _:
          final pen = Paint()..color = colour..style = PaintingStyle.stroke..strokeWidth = 1.8..strokeCap = StrokeCap.round..strokeJoin = StrokeJoin.round;
          for (final run in runsOf(mark.points)) {
            canvas.drawPath(Path()..addPolygon([for (final (at, value, _) in run) Offset(xOf(at), yOf(value!))], false), pen);
          }
      }
    }
    for (final (_, painter, place) in placed(plot)) {
      painter.paint(canvas, place);
    }
    if (at case final at?) {
      canvas.drawLine(Offset(xOf(at), plot.top), Offset(xOf(at), plot.bottom), Paint()..color = look.soft);
      for (final mark in chart.marks.where((mark) => mark.way != 'bars')) {
        for (final (_, value, _) in mark.points.where((point) => point.$1 == at)) {
          if (value == null) continue;
          canvas.drawCircle(Offset(xOf(at), yOf(value)), 5, Paint()..color = look.card);
          canvas.drawCircle(Offset(xOf(at), yOf(value)), 4, Paint()..color = hues[mark.hue]!);
        }
      }
    }
  }

  @override
  bool shouldRepaint(Drawing old) => old.plot != plot || old.at != at;
}

/// The parts of a line without gaps.
List<List<(double, double?, double?)>> runsOf(List<(double, double?, double?)> points) {
  final runs = <List<(double, double?, double?)>>[[]];
  for (final point in points) {
    if (point.$2 != null) {
      runs.last.add(point);
    } else if (runs.last.isNotEmpty) {
      runs.add([]);
    }
  }
  return runs.where((run) => run.isNotEmpty).toList();
}

class ChartView extends StatefulWidget {
  const ChartView(this.chart, this.plot, {super.key});
  final Chart chart;
  final Plot plot;
  @override
  State<ChartView> createState() => _ChartViewState();
}

class _ChartViewState extends State<ChartView> {
  double? at;

  @override
  Widget build(BuildContext context) {
    final plot = widget.plot;
    return MouseRegion(
      onHover: (event) {
        final x = event.localPosition.dx;
        final near = plot.ats.reduce((best, one) => (plot.xOf(one) - x).abs() < (plot.xOf(best) - x).abs() ? one : best);
        if (near != at) setState(() => at = near);
      },
      onExit: (_) => setState(() => at = null),
      child: Stack(clipBehavior: Clip.none, children: [
        CustomPaint(size: plot.size, painter: Drawing(widget.chart, plot, at)),
        if (at case final at?) _tip(plot, at),
      ]),
    );
  }

  Widget _tip(Plot plot, double at) {
    final isRight = plot.xOf(at) + 14 + 200 <= plot.size.width;
    return Positioned(left: isRight ? plot.xOf(at) + 14 : null, right: isRight ? null : plot.size.width - plot.xOf(at) + 14, top: 0, child: Tip(plot.tell(at)));
  }
}

class Tip extends StatelessWidget {
  const Tip(this.told, {super.key});
  final Told told;
  @override
  Widget build(BuildContext context) => IgnorePointer(
    child: Container(
      constraints: const BoxConstraints(minWidth: 130, maxWidth: 270),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(color: const Color(0xff262626), border: Border.all(color: const Color(0xff5a5a5a)), borderRadius: BorderRadius.circular(6)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        Text(told.head, style: calm(weight: FontWeight.w600)),
        for (final (:name, :words, :colour) in told.rows)
          Row(mainAxisSize: MainAxisSize.min, children: [
            if (colour != null) Container(width: 8, height: 8, margin: const EdgeInsets.only(right: 6), color: colour),
            Text('$name  ', style: calm(colour: look.soft)),
            Text(words, style: calm()),
          ]),
      ]),
    ),
  );
}
