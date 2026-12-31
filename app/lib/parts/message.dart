// What the app says by itself: that something happened and what one can do about it, or why a
// place is empty.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'button.dart';
import 'marking.dart';

class Message extends StatelessWidget {
  const Message({super.key, required this.kind, required this.child, this.isSaid = false, this.about, this.acts = const []});

  /// `news` for something new, `note` for something to notice, or `wrong` for a mistake.
  final String kind;

  /// The sentence, mostly a `Text` or a `Named`.
  final Widget child;

  /// A screen reader says it as soon as it is there.
  final bool isSaid;

  /// What it is about as a whole, if nothing around it says that.
  final String? about;

  /// Buttons for what one can do, at the right.
  final List<Widget> acts;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Semantics(
      container: true, explicitChildNodes: about != null || acts.isNotEmpty, label: about,
      child: CustomPaint(
        painter: _EdgePainter(
          back: colours.card, edge: colours.edge, side: switch (kind) { 'note' => colours.note, 'wrong' => colours.extreme, _ => colours.main },
        ),
        child: Container(
          constraints: const BoxConstraints(minHeight: 42), width: double.infinity,
          padding: const EdgeInsets.fromLTRB(Gaps.m + Shapes.lineMessage, Gaps.xs + Shapes.line, Gaps.m + Shapes.line, Gaps.xs + Shapes.line),
          child: Align(heightFactor: 1, alignment: Alignment.centerLeft, child: DefaultTextStyle(
            style: look.words(size: Fonts.calm, line: Fonts.line),
            child: _WithActs(children: [Marking(child: Semantics(liveRegion: isSaid ? true : null, child: child)), if (acts.isNotEmpty) Buttons(children: acts)]),
          )),
        ),
      ),
    );
  }
}

/// A round edge that is thicker and has another colour at the left.
class _EdgePainter extends CustomPainter {
  const _EdgePainter({required this.back, required this.edge, required this.side});
  final Color back, edge, side;

  @override
  void paint(Canvas canvas, Size size) {
    final all = Offset.zero & size, outer = RRect.fromRectAndRadius(all, const Radius.circular(Shapes.roundButton));
    final hole = const EdgeInsets.fromLTRB(Shapes.lineMessage, Shapes.line, Shapes.line, Shapes.line).deflateRect(all);
    // What is inside of an edge is rounder by its thickness, as in CSS.
    const left = Radius.elliptical(Shapes.roundButton - Shapes.lineMessage, Shapes.roundButton - Shapes.line),
      right = Radius.circular(Shapes.roundButton - Shapes.line);
    final inner = RRect.fromRectAndCorners(hole, topLeft: left, bottomLeft: left, topRight: right, bottomRight: right);
    final around = Path()
      ..fillType = PathFillType.evenOdd
      ..addRRect(outer)
      ..addRRect(inner);
    canvas
      ..drawRRect(outer, Paint()..color = back)
      ..save()
      ..clipRect(Rect.fromLTRB(Shapes.lineMessage, 0, size.width, size.height))
      ..drawPath(around, Paint()..color = edge)
      ..restore()
      ..save()
      ..clipRect(Rect.fromLTRB(0, 0, Shapes.lineMessage, size.height))
      ..drawPath(around, Paint()..color = side)
      ..restore();
  }

  @override
  bool shouldRepaint(_EdgePainter old) => old.back != back || old.edge != edge || old.side != side;
}

/// Words with their buttons at the right, or below them where the words would have too little room.
class _WithActs extends MultiChildRenderObjectWidget {
  const _WithActs({required super.children});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderWithActs();
}

class _Place extends ContainerBoxParentData<RenderBox> {}

class _RenderWithActs extends RenderBox with ContainerRenderObjectMixin<RenderBox, _Place>, RenderBoxContainerDefaultsMixin<RenderBox, _Place> {
  static const _least = 200.0;

  @override
  void setupParentData(RenderBox child) {
    if (child.parentData is! _Place) child.parentData = _Place();
  }

  @override
  double computeMinIntrinsicWidth(double height) => max(firstChild!.getMinIntrinsicWidth(height), lastChild!.getMinIntrinsicWidth(height));

  @override
  double computeMaxIntrinsicWidth(double height) =>
      firstChild!.getMaxIntrinsicWidth(height) + (childCount > 1 ? Gaps.m + lastChild!.getMaxIntrinsicWidth(height) : 0);

  @override
  double computeMinIntrinsicHeight(double width) => computeDryLayout(BoxConstraints(maxWidth: width)).height;

  @override
  double computeMaxIntrinsicHeight(double width) => computeMinIntrinsicHeight(width);

  @override
  Size computeDryLayout(BoxConstraints constraints) => _layout(constraints, ChildLayoutHelper.dryLayoutChild, null);

  @override
  void performLayout() => size = constraints.constrain(_layout(constraints, ChildLayoutHelper.layoutChild,
    (child, at) => (child.parentData! as _Place).offset = at));

  Size _layout(BoxConstraints constraints, Size Function(RenderBox child, BoxConstraints limits) lay, void Function(RenderBox child, Offset at)? put) {
    final wide = constraints.maxWidth, words = firstChild!, acts = childCount > 1 ? lastChild! : null;
    if (acts == null) {
      final own = lay(words, BoxConstraints(maxWidth: wide));
      put?.call(words, Offset.zero);
      return Size(wide.isFinite ? wide : own.width, own.height);
    }
    final buttons = lay(acts, BoxConstraints(maxWidth: wide)), left = wide - buttons.width - Gaps.m, isBeside = left >= _least;
    final own = lay(words, BoxConstraints(maxWidth: isBeside ? left : wide));
    final width = wide.isFinite ? wide : own.width + Gaps.m + buttons.width;
    if (!isBeside) {
      put?.call(words, Offset.zero);
      put?.call(acts, Offset(0, own.height + Gaps.s));
      return Size(width, own.height + Gaps.s + buttons.height);
    }
    final high = max(own.height, buttons.height);
    put?.call(words, Offset(0, (high - own.height) / 2));
    put?.call(acts, Offset(width - buttons.width, (high - buttons.height) / 2));
    return Size(width, high);
  }

  @override
  void paint(PaintingContext context, Offset offset) => defaultPaint(context, offset);

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) => defaultHitTestChildren(result, position: position);
}

/// In a place where nothing is yet.
class Empty extends StatelessWidget {
  const Empty({super.key, required this.children, this.part, this.isFailed = false, this.act});

  /// Sentences that say why, below each other.
  final List<Widget> children;

  /// How far it is, from 0 to 1, if it only is not ready yet.
  final double? part;
  final bool isFailed;

  /// The button for what helps.
  final Widget? act;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Container(
      constraints: const BoxConstraints(minWidth: 216, maxWidth: 420, minHeight: 116),
      padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m),
      decoration: BoxDecoration(
        color: colours.card, border: Border.all(color: isFailed ? colours.extreme : colours.edge, width: Shapes.line),
        borderRadius: BorderRadius.circular(Shapes.roundPanel),
      ),
      child: DefaultTextStyle(
        style: look.words(size: Fonts.calm, line: Fonts.line, colour: colours.soft), textAlign: TextAlign.center,
        child: Column(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, spacing: Gaps.s, children: [
          ...children,
          if (part case final part?) Far(part),
          ?act,
        ]),
      ),
    );
  }
}

/// A line that fills up.
class Far extends StatelessWidget {
  const Far(this.part, {super.key});

  /// From 0 to 1.
  final double part;

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours, share = part.clamp(0.0, 1.0);
    return Semantics(
      container: true, role: SemanticsRole.progressBar, label: 'How far it is', value: '${(100 * share).floor()}', minValue: '0', maxValue: '100',
      child: Container(
        width: 140, height: 4, alignment: Alignment.centerLeft, decoration: BoxDecoration(color: colours.track,
          borderRadius: BorderRadius.circular(Shapes.roundBar)),
        child: FractionallySizedBox(widthFactor: share, heightFactor: 1, child: DecoratedBox(
          decoration: BoxDecoration(color: colours.main, borderRadius: BorderRadius.circular(Shapes.roundBar)),
        )),
      ),
    );
  }
}
