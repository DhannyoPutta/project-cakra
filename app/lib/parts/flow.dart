// Two ways to put many things beside each other: in lines where some of them take the room that is
// left, and in a grid whose columns are as many as have room.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';

class _Place extends ContainerBoxParentData<RenderBox> {
  /// For one that grows.
  double? least, most;
}

/// Beside each other, and in a next line what has no room. Each line is as high as its highest.
class InLines extends MultiChildRenderObjectWidget {
  const InLines({super.key, required super.children, this.gap = Gaps.s, this.between = Gaps.s});

  /// Beside each other, and between two lines.
  final double gap, between;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderInLines(gap, between);

  @override
  void updateRenderObject(BuildContext context, RenderObject renderObject) => (renderObject as _RenderInLines).change(gap, between);
}

/// Takes the room that is left in its line. With `least` as nothing, it has a line for itself.
class Grows extends ParentDataWidget<_Place> {
  const Grows({super.key, required super.child, this.least = 96, this.most = double.infinity});
  final double least, most;

  @override
  void applyParentData(RenderObject renderObject) {
    final place = renderObject.parentData! as _Place;
    if (place.least == least && place.most == most) return;
    place
      ..least = least
      ..most = most;
    renderObject.parent?.markNeedsLayout();
  }

  @override
  Type get debugTypicalAncestorWidgetClass => InLines;
}

/// What has a line for itself.
class Whole extends Grows {
  const Whole({super.key, required super.child}) : super(least: double.infinity);
}

abstract class _RenderMany extends RenderBox with ContainerRenderObjectMixin<RenderBox, _Place>, RenderBoxContainerDefaultsMixin<RenderBox, _Place> {
  _RenderMany(this.gap, this.between);
  double gap, between;

  void change(double gap, double between) {
    if (gap == this.gap && between == this.between) return;
    this.gap = gap;
    this.between = between;
    markNeedsLayout();
  }

  /// `put` says where each is, and is only there when that counts.
  Size layAll(double wide, Size Function(RenderBox child, BoxConstraints limits) lay, void Function(RenderBox child, Offset at)? put);

  @override
  void setupParentData(RenderBox child) {
    if (child.parentData is! _Place) child.parentData = _Place();
  }

  @override
  double computeMinIntrinsicWidth(double height) => getChildrenAsList().fold(0, (most, child) => max(most, child.getMinIntrinsicWidth(height)));

  @override
  double computeMaxIntrinsicWidth(double height) => getChildrenAsList().fold(-gap, (all, child) => all + gap + child.getMaxIntrinsicWidth(height));

  @override
  double computeMinIntrinsicHeight(double width) => computeDryLayout(BoxConstraints(maxWidth: width)).height;

  @override
  double computeMaxIntrinsicHeight(double width) => computeMinIntrinsicHeight(width);

  @override
  Size computeDryLayout(BoxConstraints constraints) => constraints.constrain(layAll(constraints.maxWidth, ChildLayoutHelper.dryLayoutChild, null));

  @override
  void performLayout() =>
      size = constraints.constrain(layAll(constraints.maxWidth, ChildLayoutHelper.layoutChild, (child, at) => (child.parentData! as _Place).offset = at));

  @override
  void paint(PaintingContext context, Offset offset) => defaultPaint(context, offset);

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) => defaultHitTestChildren(result, position: position);
}

class _RenderInLines extends _RenderMany {
  _RenderInLines(super.gap, super.between);

  @override
  Size layAll(double wide, Size Function(RenderBox child, BoxConstraints limits) lay, void Function(RenderBox child, Offset at)? put) {
    var top = 0.0, longest = 0.0;
    var line = <RenderBox>[];
    final sizes = <RenderBox, Size>{};
    double need(RenderBox child) => switch ((child.parentData! as _Place).least) { final least? => min(least, wide), _ => sizes[child]!.width };
    void end() {
      if (line.isEmpty) return;
      var left = wide - gap * (line.length - 1) - line.fold(0.0, (all, child) => all + need(child));
      final growing = [for (final child in line) if ((child.parentData! as _Place).least != null) child];
      for (final (i, child) in growing.indexed) {
        final own = min(max(need(child), (child.parentData! as _Place).most!), need(child) + max(0.0, left) / (growing.length - i));
        left -= own - need(child);
        sizes[child] = lay(child, BoxConstraints.tightFor(width: own));
      }
      final high = line.fold(0.0, (most, child) => max(most, sizes[child]!.height));
      var at = 0.0;
      if (top > 0) top += between;
      for (final child in line) {
        final own = sizes[child]!;
        put?.call(child, Offset(at, top + (high - own.height) / 2));
        at += own.width + gap;
      }
      longest = max(longest, at - gap);
      top += high;
      line = [];
    }

    var used = 0.0;
    for (final child in getChildrenAsList()) {
      if ((child.parentData! as _Place).least == null) sizes[child] = lay(child, BoxConstraints(maxWidth: wide));
      final own = need(child);
      // Dust must not begin a line.
      if (line.isNotEmpty && used + gap + own > wide + 0.01) end();
      used = line.isEmpty ? own : used + gap + own;
      line.add(child);
    }
    end();
    return Size(wide.isFinite ? wide : longest, top);
  }
}

/// In columns that are all as wide, and at least `least`. What stands in a row is as high as the
/// highest of it.
class InColumns extends MultiChildRenderObjectWidget {
  const InColumns({super.key, required super.children, this.least = 0, this.most = double.infinity, this.count, this.gap = Gaps.s, this.keepsEmpty = false});

  /// How narrow a column may be, and how wide what stands in it.
  final double least, most;
  final double gap;

  /// So many columns, whatever room there is.
  final int? count;

  /// The room of columns that nothing stands in stays empty.
  final bool keepsEmpty;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderInColumns(gap, least, most, count, keepsEmpty);

  @override
  void updateRenderObject(BuildContext context, RenderObject renderObject) {
    final render = renderObject as _RenderInColumns..change(gap, gap);
    if (render.least == least && render.most == most && render.count == count && render.keepsEmpty == keepsEmpty) return;
    render
      ..least = least
      ..most = most
      ..count = count
      ..keepsEmpty = keepsEmpty
      ..markNeedsLayout();
  }
}

class _RenderInColumns extends _RenderMany {
  _RenderInColumns(double gap, this.least, this.most, this.count, this.keepsEmpty) : super(gap, gap);
  double least, most;
  int? count;
  bool keepsEmpty;

  @override
  Size layAll(double wide, Size Function(RenderBox child, BoxConstraints limits) lay, void Function(RenderBox child, Offset at)? put) {
    final children = getChildrenAsList();
    if (children.isEmpty) return Size(wide.isFinite ? wide : 0, 0);
    var many = count ?? max(1, ((wide + gap) / (min(least, wide) + gap)).floor());
    if (count == null && !keepsEmpty) many = min(many, children.length);
    final own = (wide - gap * (many - 1)) / many;
    var top = 0.0;
    for (var from = 0; from < children.length; from += many) {
      final row = children.sublist(from, min(children.length, from + many)), limits = BoxConstraints.tightFor(width: min(own, most));
      final sizes = [for (final child in row) lay(child, limits)], high = sizes.fold(0.0, (most, size) => max(most, size.height));
      if (from > 0) top += gap;
      for (final (i, child) in row.indexed) {
        if (sizes[i].height != high) lay(child, limits.copyWith(minHeight: high));
        put?.call(child, Offset(i * (own + gap), top));
      }
      top += high;
    }
    return Size(wide, top);
  }
}
