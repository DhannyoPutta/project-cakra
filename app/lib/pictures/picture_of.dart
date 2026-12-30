// Shows a drawing as large as there is room, in its own proportions.

import 'package:flutter/widgets.dart';

import 'svg.dart';

class PictureOf extends StatelessWidget {
  const PictureOf(this.drawing, {super.key, this.label = ''});

  /// Who read it disposes it.
  final Drawing drawing;

  /// What a screen reader says.
  final String label;

  @override
  Widget build(BuildContext context) => Semantics(
    image: true, label: label,
    child: FittedBox(
      child: SizedBox.fromSize(size: drawing.size, child: RepaintBoundary(child: CustomPaint(painter: _Painter(drawing)))),
    ),
  );
}

class _Painter extends CustomPainter {
  const _Painter(this.drawing);
  final Drawing drawing;

  @override
  void paint(Canvas canvas, Size size) => drawing.paint(canvas, size);
  @override
  bool shouldRepaint(_Painter old) => old.drawing != drawing;
}
