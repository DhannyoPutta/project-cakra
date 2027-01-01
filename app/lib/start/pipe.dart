// The steps of an example with their wires, as a small drawing. They go from left to right in columns.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';

class Pipe extends StatelessWidget {
  const Pipe({super.key, required this.columns, required this.wires});

  /// Where a name is empty, the place stays free, so that a wire can go through.
  final List<List<String>> columns;
  final List<(String, String)> wires;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), style = look.words(size: Fonts.small, line: Fonts.lineSmall);
    final names = {
      for (final name in columns.expand((column) => column))
        if (name.isNotEmpty) name: TextPainter(text: TextSpan(text: name, style: style), textDirection: TextDirection.ltr, maxLines: 1)..layout(),
    };
    final high = columns.map((column) => column.length).reduce(max) * (_high + _between) - _between, boxes = <String, Rect>{};
    var x = 0.0;
    for (final column in columns) {
      final wide = column.map((name) => names[name]?.width ?? 0).reduce(max) + 2 * _room;
      var y = (high - column.length * (_high + _between) + _between) / 2;
      for (final name in column) {
        if (name.isNotEmpty) boxes[name] = Rect.fromLTWH(x, y, wide, _high);
        y += _high + _between;
      }
      x += wide + _gap;
    }
    return Semantics(image: true, label: 'Steps: ${names.keys.join(', ')}', child: FittedBox(
      fit: BoxFit.scaleDown,
      child: CustomPaint(size: Size(x - _gap, high), painter: _PipePainter(names, boxes, wires, look)),
    ));
  }

  static const _high = 24.0, _between = Gaps.xl, _room = 7.0, _gap = 20.0;
}

class _PipePainter extends CustomPainter {
  const _PipePainter(this.names, this.boxes, this.wires, this.look);
  final Map<String, TextPainter> names;
  final Map<String, Rect> boxes;
  final List<(String, String)> wires;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final wire = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = Shapes.linePicture
      ..color = look.canvas.main;
    for (final (from, to) in wires) {
      final a = boxes[from]!.centerRight, b = boxes[to]!.centerLeft, middle = (a.dx + b.dx) / 2;
      canvas.drawPath(Path()..moveTo(a.dx, a.dy)..cubicTo(middle, a.dy, middle, b.dy, b.dx, b.dy), wire);
    }
    for (final MapEntry(key: name, value: box) in boxes.entries) {
      final round = RRect.fromRectAndRadius(box.deflate(Shapes.line / 2), const Radius.circular(Shapes.roundWell)), words = names[name]!;
      canvas
        ..drawRRect(round, Paint()..color = look.colours.card)
        ..drawRRect(round, Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = Shapes.line
          ..color = look.canvas.edge);
      words.paint(canvas, box.center - Offset(words.width, words.height) / 2);
    }
  }

  @override
  bool shouldRepaint(_PipePainter old) => old.look != look || old.boxes != boxes;
}
