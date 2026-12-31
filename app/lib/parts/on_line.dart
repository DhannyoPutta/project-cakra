// Signs that stand in a line of text. They are higher than it, and make it no higher.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';

/// The last sign ends where the words below it end, so its ground stands out a little.
class OnLine extends SingleChildRenderObjectWidget {
  const OnLine({super.key, required super.child});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderOnLine();
}

class _RenderOnLine extends RenderShiftedBox {
  _RenderOnLine() : super(null);
  static const _out = Gaps.xs;

  double _wide(double own) => max(0, own - _out);

  @override
  double computeMinIntrinsicWidth(double height) => _wide(super.computeMinIntrinsicWidth(double.infinity));
  @override
  double computeMaxIntrinsicWidth(double height) => _wide(super.computeMaxIntrinsicWidth(double.infinity));
  @override
  double computeMinIntrinsicHeight(double width) => Fonts.line;
  @override
  double computeMaxIntrinsicHeight(double width) => Fonts.line;
  @override
  Size computeDryLayout(BoxConstraints constraints) => constraints.constrain(Size(_wide(child!.getDryLayout(const BoxConstraints()).width), Fonts.line));

  @override
  void performLayout() {
    final child = this.child!..layout(const BoxConstraints(), parentUsesSize: true);
    size = constraints.constrain(Size(_wide(child.size.width), Fonts.line));
    (child.parentData! as BoxParentData).offset = Offset(0, (size.height - child.size.height) / 2);
  }
}

/// Shows its child whole, or takes no room at all: half a number says something wrong. A screen reader
/// hears it all the same.
class OrNothing extends SingleChildRenderObjectWidget {
  const OrNothing({super.key, required super.child});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderOrNothing();
}

class _RenderOrNothing extends RenderProxyBox {
  bool _fits = true;

  Size _sizeIn(BoxConstraints room, Size own) => own.width <= room.maxWidth ? room.constrain(own) : room.smallest;

  @override
  Size computeDryLayout(BoxConstraints constraints) => _sizeIn(constraints, child!.getDryLayout(BoxConstraints(maxHeight: constraints.maxHeight)));

  @override
  void performLayout() {
    final own = (child!..layout(BoxConstraints(maxHeight: constraints.maxHeight), parentUsesSize: true)).size;
    _fits = own.width <= constraints.maxWidth;
    size = _sizeIn(constraints, own);
  }

  @override
  void paint(PaintingContext context, Offset offset) => _fits ? super.paint(context, offset) : null;
}
