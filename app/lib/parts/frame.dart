// The edge around everything that is typed into or opens a list. It is as high as a button, so
// both stand in one row.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'press.dart';

class Frame extends StatelessWidget {
  const Frame({
    super.key, required this.child, this.isLow = false, this.isOff = false, this.isWrong = false, this.isActive = false, this.isOver = false,
    this.isLong = false,
    this.width,
  });

  final Widget child;
  final bool isLow, isOff, isWrong, isOver;

  /// Somebody types into it or chooses from its list. Then the edge is twice as thick.
  final bool isActive;

  /// It is as high as what is in it, which has the room around it by itself.
  final bool isLong;
  final double? width;

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours;
    return CustomPaint(
      foregroundPainter: isActive ? RingPainter(isWrong ? colours.extreme : colours.main, round: Shapes.roundButton, away: -Shapes.line) : null,
      child: Container(
        width: width, height: isLong ? null : isLow ? Heights.low : Heights.row, padding: isLong ? null : const EdgeInsets.symmetric(horizontal: Gaps.s),
        decoration: BoxDecoration(
          color: isOff ? colours.fieldOff : isOver ? colours.hover : colours.well,
          border: Border.all(color: isWrong ? colours.extreme : isOff ? colours.edge : colours.tagEdge, width: Shapes.line),
          borderRadius: BorderRadius.circular(Shapes.roundButton),
        ),
        child: child,
      ),
    );
  }
}
