// Boxes next to each other, as many as there is room for, and the rest below them.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

class FitGrid extends StatelessWidget {
  const FitGrid({super.key, required this.least, required this.gap, required this.children, this.isEven = true});

  /// None is narrower than this, except where the whole grid is.
  final double least;
  final double gap;
  final List<Widget> children;

  /// Boxes next to each other are as high as the highest of them.
  final bool isEven;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, room) {
    final many = max(1, min(children.length, ((room.maxWidth + gap) / (least + gap)).floor()));
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: gap, children: [
      for (var first = 0; first < children.length; first += many)
        _Row(many: many, gap: gap, isEven: isEven, children: children.sublist(first, min(first + many, children.length))),
    ]);
  });
}

/// A `Row` in an `IntrinsicHeight` would do it too, but not with a `LayoutBuilder` in a box.
class _Row extends MultiChildRenderObjectWidget {
  const _Row({required this.many, required this.gap, required this.isEven, required super.children});
  final int many;
  final double gap;
  final bool isEven;

  @override
  _RenderRow createRenderObject(BuildContext context) => _RenderRow(many, gap, isEven);

  @override
  void updateRenderObject(BuildContext context, _RenderRow row) {
    if (row.many == many && row.gap == gap && row.isEven == isEven) return;
    row
      ..many = many
      ..gap = gap
      ..isEven = isEven
      ..markNeedsLayout();
  }
}

class _Place extends ContainerBoxParentData<RenderBox> {}

class _RenderRow extends RenderBox with ContainerRenderObjectMixin<RenderBox, _Place>, RenderBoxContainerDefaultsMixin<RenderBox, _Place> {
  _RenderRow(this.many, this.gap, this.isEven);
  int many;
  double gap;
  bool isEven;

  @override
  void setupParentData(RenderBox child) => child.parentData = child.parentData is _Place ? child.parentData : _Place();

  @override
  void performLayout() {
    final wide = (constraints.maxWidth - gap * (many - 1)) / many, boxes = getChildrenAsList();
    var high = 0.0;
    for (final (i, box) in boxes.indexed) {
      box.layout(BoxConstraints.tightFor(width: wide), parentUsesSize: true);
      (box.parentData! as _Place).offset = Offset(i * (wide + gap), 0);
      high = max(high, box.size.height);
    }
    for (final box in boxes) {
      if (isEven && box.size.height < high) box.layout(BoxConstraints(minWidth: wide, maxWidth: wide, minHeight: high), parentUsesSize: true);
    }
    size = constraints.constrain(Size(constraints.maxWidth, high));
  }

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) => defaultHitTestChildren(result, position: position);

  @override
  void paint(PaintingContext context, Offset offset) => defaultPaint(context, offset);
}
