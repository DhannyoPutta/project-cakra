// Some things next to each other, each as wide as it wants. If there is no room for that, all of
// them get narrower by the same share, so what was long loses most.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

class ShrinkingLine extends MultiChildRenderObjectWidget {
  const ShrinkingLine({super.key, this.gap = 0, required super.children});
  final double gap;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderLine(gap);
  @override
  void updateRenderObject(BuildContext context, covariant RenderObject renderObject) => (renderObject as _RenderLine).gap = gap;
}

class _Place extends ContainerBoxParentData<RenderBox> {}

class _RenderLine extends RenderBox with ContainerRenderObjectMixin<RenderBox, _Place>, RenderBoxContainerDefaultsMixin<RenderBox, _Place> {
  _RenderLine(this._gap);

  double _gap;
  set gap(double next) {
    if (next == _gap) return;
    _gap = next;
    markNeedsLayout();
  }

  @override
  void setupParentData(RenderBox child) => child.parentData is _Place ? null : child.parentData = _Place();

  List<Size> _sizes(BoxConstraints room, Size Function(RenderBox child, BoxConstraints room) size) {
    final all = getChildrenAsList(), free = BoxConstraints(maxHeight: room.maxHeight);
    final sizes = [for (final child in all) size(child, free)];
    final wide = sizes.fold(0.0, (sum, one) => sum + one.width), most = max(0.0, room.maxWidth - _gap * max(0, all.length - 1));
    if (wide <= most) return sizes;
    return [for (final (i, child) in all.indexed) size(child, free.copyWith(maxWidth: sizes[i].width * most / wide))];
  }

  Size _whole(BoxConstraints room, List<Size> sizes) => room.constrain(Size(
    sizes.fold(_gap * max(0, sizes.length - 1), (sum, one) => sum + one.width), sizes.fold(0.0, (most, one) => max(most, one.height)),
  ));

  @override
  void performLayout() {
    final sizes = _sizes(constraints, (child, room) {
      child.layout(room, parentUsesSize: true);
      return child.size;
    });
    size = _whole(constraints, sizes);
    var x = 0.0;
    for (final child in getChildrenAsList()) {
      (child.parentData! as _Place).offset = Offset(x, (size.height - child.size.height) / 2);
      x += child.size.width + _gap;
    }
  }

  @override
  Size computeDryLayout(BoxConstraints constraints) => _whole(constraints, _sizes(constraints, (child, room) => child.getDryLayout(room)));

  double _sum(double Function(RenderBox child) of) => getChildrenAsList().fold(_gap * max(0, childCount - 1), (sum, child) => sum + of(child));
  double _most(double Function(RenderBox child) of) => getChildrenAsList().fold(0, (most, child) => max(most, of(child)));

  @override
  double computeMinIntrinsicWidth(double height) => _sum((child) => child.getMinIntrinsicWidth(height));
  @override
  double computeMaxIntrinsicWidth(double height) => _sum((child) => child.getMaxIntrinsicWidth(height));
  @override
  double computeMinIntrinsicHeight(double width) => _most((child) => child.getMinIntrinsicHeight(width));
  @override
  double computeMaxIntrinsicHeight(double width) => _most((child) => child.getMaxIntrinsicHeight(width));

  @override
  double? computeDistanceToActualBaseline(TextBaseline baseline) => defaultComputeDistanceToHighestActualBaseline(baseline);
  @override
  void paint(PaintingContext context, Offset offset) => defaultPaint(context, offset);
  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) => defaultHitTestChildren(result, position: position);
}
