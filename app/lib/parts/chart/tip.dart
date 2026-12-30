// The box with the values, beside a mark and never on it. It lies above everything, also above the
// edge of its card.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../above.dart' show Over, shadowOf;
import '../button.dart';
import 'paper.dart';
import 'plot.dart' show Spot;
import 'words.dart' show Fact, Told;

/// What a screen reader says of it.
String saidOf(Told told) => [told.head, for (final row in told.rows) '${row.name} ${row.words}'].join(', ');

/// Shows a box over the page beside a place of `child`, as long as there is something to tell.
class Telling extends StatefulWidget {
  const Telling({super.key, required this.now, required this.child});

  /// What to say now, and where. Whoever changes it gives a new one.
  final ValueNotifier<Telt?> now;
  final Widget child;

  @override
  State<Telling> createState() => _TellingState();
}

/// `at` is on the child, which is so `wide`. One that stays has a cross, and `onClose` is what that does.
typedef Telt = ({Told told, Spot at, bool isBelow, double wide, Paper paper, VoidCallback? onClose});

class _TellingState extends State<Telling> {
  final _link = LayerLink(), _portal = OverlayPortalController();

  void _hear() {
    // Nothing of it exists before somebody comes near.
    if (widget.now.value != null && !_portal.isShowing) _portal.show();
  }

  @override
  void initState() {
    super.initState();
    widget.now.addListener(_hear);
  }

  @override
  void didUpdateWidget(Telling old) {
    super.didUpdateWidget(old);
    if (old.now == widget.now) return;
    old.now.removeListener(_hear);
    widget.now.addListener(_hear);
  }

  @override
  void dispose() {
    widget.now.removeListener(_hear);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => CompositedTransformTarget(
    link: _link,
    child: OverlayPortal(
      controller: _portal, child: widget.child,
      overlayChildBuilder: (context) => ValueListenableBuilder(
        valueListenable: widget.now,
        builder: (context, now, _) => now == null
            ? const SizedBox()
            : Positioned(
                left: 0, top: 0,
                child: CompositedTransformFollower(
                  link: _link, showWhenUnlinked: false,
                  child: _Beside(
                    at: now.at, isBelow: now.isBelow, wide: now.wide,
                    child: ExcludeSemantics(child: IgnorePointer(ignoring: now.onClose == null, child: RepaintBoundary(child: Over(child: Tip(now.told, now.paper, onClose: now.onClose))))),
                  ),
                ),
              ),
      ),
    ),
  );
}

class Tip extends StatefulWidget {
  const Tip(this.told, this.paper, {super.key, this.onClose});
  final Told told;
  final Paper paper;
  final VoidCallback? onClose;

  @override
  State<Tip> createState() => _TipState();
}

class _TipState extends State<Tip> {
  FocusNode? _focus;

  static const _least = 130.0, _most = 270.0, _mark = 9.0;

  @override
  void dispose() {
    _focus?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final Tip(:told, :paper, :onClose) = widget;
    final look = Look.of(context), colours = look.colours;
    const digits = [FontFeature.tabularFigures()];
    final name = look.words(colour: colours.soft).copyWith(fontFeatures: digits), value = look.words().copyWith(fontFeatures: digits);
    final head = look.words(weight: Fonts.strong).copyWith(fontFeatures: digits), cross = onClose == null ? 0.0 : Gaps.l;
    /// On one line, or with `isLeast` only the longest word of it.
    double wideOf(String words, TextStyle style, {bool isLeast = false}) {
      final painter = TextPainter(text: TextSpan(text: words, style: style), textDirection: TextDirection.ltr)..layout();
      final wide = (isLeast ? painter.minIntrinsicWidth : painter.width).ceilToDouble();
      painter.dispose();
      return wide;
    }

    const edge = 2 * (Gaps.m + Shapes.line), room = _most - edge;
    final rows = [
      for (final row in told.rows)
        (row: row, name: wideOf(row.name, name) + (row.colour == null ? 0 : _mark + Gaps.s), value: wideOf(row.words, value)),
    ];
    final wide = [_least - edge, wideOf(told.head, head) + cross, for (final (row: _, :name, :value) in rows) name + Gaps.l + value].reduce(max).clamp(0, room).toDouble();

    /// Both get smaller as they are, if there is not enough room. No word of the name breaks for that.
    Widget line(Fact row, double nameWide, double valueWide) {
      final free = wide - Gaps.l, mark = row.colour == null ? 0 : _mark + Gaps.s;
      final fair = nameWide + valueWide <= free ? nameWide : max(free * nameWide / (nameWide + valueWide), mark + wideOf(row.name, name, isLeast: true));
      final own = min(fair, 0.7 * wide);
      return Row(
        crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.l,
        children: [
          SizedBox(
            width: own,
            child: Text.rich(TextSpan(children: [
              if (row.colour case final colour?)
                WidgetSpan(
                  alignment: PlaceholderAlignment.baseline, baseline: TextBaseline.alphabetic,
                  child: Padding(padding: const EdgeInsets.only(right: Gaps.s), child: Swatch(paper.show(colour))),
                ),
              TextSpan(text: row.name),
            ]), style: name),
          ),
          Expanded(child: Text(row.words, style: value, textAlign: TextAlign.right)),
        ],
      );
    }

    final box = Container(
      width: wide + edge, padding: const EdgeInsets.symmetric(vertical: Gaps.s - Shapes.lineChosen, horizontal: Gaps.m),
      decoration: BoxDecoration(
        color: colours.tip, border: Border.all(color: onClose == null ? colours.tagEdge : colours.main, width: Shapes.line),
        borderRadius: BorderRadius.circular(Shapes.round), boxShadow: [shadowOf(colours)],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min,
        children: [
          Padding(padding: EdgeInsets.only(right: cross), child: Text(told.head, style: head)),
          for (final (:row, name: nameWide, value: valueWide) in rows) line(row, nameWide, valueWide),
        ],
      ),
    );
    if (onClose == null) return box;
    // One that stays can be read slowly, and its words can be taken along.
    return Stack(children: [
      SelectableRegion(focusNode: _focus ??= FocusNode(skipTraversal: true), selectionControls: emptyTextSelectionControls, child: box),
      Positioned(top: Gaps.xs, right: Gaps.xs, child: SignButton(words: 'Close', sign: Signs.close, isLow: true, onPress: onClose)),
    ]);
  }
}

/// The colour of a series, beside its name.
class Swatch extends StatelessWidget {
  const Swatch(this.colour, {super.key, this.wide = 9, this.high = 9, this.round = Shapes.lineChosen});
  final Color colour;
  final double wide, high, round;

  @override
  Widget build(BuildContext context) =>
      SizedBox(width: wide, height: high, child: DecoratedBox(decoration: BoxDecoration(color: colour, borderRadius: BorderRadius.circular(round))));
}

/// Puts its child beside a place, on the left if there is no room on the right.
class _Beside extends SingleChildRenderObjectWidget {
  const _Beside({required this.at, required this.isBelow, required this.wide, required super.child});
  final Spot at;
  final bool isBelow;
  final double wide;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderBeside(at, isBelow, wide);

  @override
  void updateRenderObject(BuildContext context, _RenderBeside object) => object
    ..at = at
    ..isBelow = isBelow
    ..wide = wide
    ..markNeedsLayout();
}

class _RenderBeside extends RenderShiftedBox {
  _RenderBeside(this.at, this.isBelow, this.wide) : super(null);
  Spot at;
  bool isBelow;
  double wide;

  /// Between the place and the box.
  static const _away = 14.0;

  @override
  void performLayout() {
    size = constraints.smallest;
    final box = child!..layout(const BoxConstraints(), parentUsesSize: true), own = box.size;
    final x = at.x + _away + own.width <= wide ? at.x + _away : max(0.0, at.x - _away - own.width);
    final y = isBelow ? at.y + _away : max(-30.0, at.y - own.height - 8);
    (box.parentData! as BoxParentData).offset = Offset((x + 0.5).floorToDouble(), (y + 0.5).floorToDouble());
  }

  /// It has no size of its own, and what it shows is outside of it.
  @override
  bool hitTest(BoxHitTestResult result, {required Offset position}) => hitTestChildren(result, position: position);
}
