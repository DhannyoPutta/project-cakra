// The row on top of an area: what it is about, its tabs, and at the end what one can do with it.
// The middle of all letters in it is on one line.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'line.dart';
import 'press.dart';

class Bar extends StatelessWidget {
  const Bar({super.key, required this.children, this.end = const [], this.onPointerDown, this.isClosed = false, this.onPress, this.isSignFirst = false});

  /// From the left on. What has no room goes into a second line.
  final List<Widget> children;

  /// The same from the right edge on.
  final List<Widget> end;

  /// For a row that is taken to move all of its tabs.
  final PointerDownEventListener? onPointerDown;

  /// Only the row is left, and a click on it opens what belongs to it.
  final bool isClosed;
  final VoidCallback? onPress;

  /// It begins with a small button, which has room around its sign already.
  final bool isSignFirst;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    Widget bar = DecoratedBox(
      decoration: BoxDecoration(border: isClosed ? null : Border(bottom: BorderSide(color: look.colours.edge, width: Shapes.line))),
      child: Container(
        constraints: const BoxConstraints(minHeight: Heights.bar), width: double.infinity,
        padding: EdgeInsets.fromLTRB(isSignFirst ? Gaps.s : Gaps.l, 0, Gaps.s, isClosed ? 0 : Shapes.line),
        child: DefaultTextStyle(style: look.words(size: Fonts.calm), child: _Flow(hasEnd: end.isNotEmpty, children: [
          ...children,
          if (end.isNotEmpty) Wrap(spacing: Gaps.l, crossAxisAlignment: WrapCrossAlignment.center, children: end),
        ])),
      ),
    );
    if (onPress != null) bar = GestureDetector(behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onTap: onPress, child: bar);
    if (onPointerDown != null) bar = Listener(behavior: HitTestBehavior.opaque, onPointerDown: onPointerDown, child: bar);
    if (isClosed || onPointerDown != null) bar = MouseRegion(cursor: isClosed ? SystemMouseCursors.click : SystemMouseCursors.grab, child: bar);
    return bar;
  }
}

/// Parts next to each other, the last one at the right if `hasEnd`. What has no room begins the next
/// line. A part that has to wrap by itself, such as many tabs, has whole lines alone.
class _Flow extends MultiChildRenderObjectWidget {
  const _Flow({required this.hasEnd, required super.children});
  final bool hasEnd;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderFlow(hasEnd);

  @override
  void updateRenderObject(BuildContext context, _RenderFlow renderObject) => renderObject.hasEnd = hasEnd;
}

class _Part extends ContainerBoxParentData<RenderBox> {}

class _RenderFlow extends RenderBox with ContainerRenderObjectMixin<RenderBox, _Part>, RenderBoxContainerDefaultsMixin<RenderBox, _Part> {
  _RenderFlow(this._hasEnd);

  bool _hasEnd;
  set hasEnd(bool now) {
    if (now == _hasEnd) return;
    _hasEnd = now;
    markNeedsLayout();
  }

  @override
  void setupParentData(RenderBox child) {
    if (child.parentData is! _Part) child.parentData = _Part();
  }

  /// In one line, without any end to the room.
  static double _natural(RenderBox child) => child.getDryLayout(const BoxConstraints()).width;

  @override
  double computeMinIntrinsicWidth(double height) => getChildrenAsList().fold(0, (most, child) => max(most, child.getMinIntrinsicWidth(height)));

  @override
  double computeMaxIntrinsicWidth(double height) => getChildrenAsList().fold(0.0, (all, child) => all + _natural(child)) + Gaps.l * max(0, childCount - 1);

  @override
  double computeMinIntrinsicHeight(double width) => getDryLayout(BoxConstraints(maxWidth: width)).height;

  @override
  double computeMaxIntrinsicHeight(double width) => computeMinIntrinsicHeight(width);

  @override
  Size computeDryLayout(covariant BoxConstraints constraints) => _layout(constraints, ChildLayoutHelper.dryLayoutChild, null);

  @override
  void performLayout() => size = _layout(constraints, ChildLayoutHelper.layoutChild, (child, at) => (child.parentData! as _Part).offset = at);

  Size _layout(BoxConstraints constraints, Size Function(RenderBox child, BoxConstraints limits) lay, void Function(RenderBox child, Offset at)? put) {
    final room = constraints.maxWidth, lines = <List<(RenderBox, Size)>>[];
    var used = 0.0, most = 0.0;
    for (final child in getChildrenAsList()) {
      final natural = _natural(child), own = lay(child, BoxConstraints(maxWidth: room));
      final isNext = lines.isEmpty || used + Gaps.l + natural > room;
      isNext ? lines.add([(child, own)]) : lines.last.add((child, own));
      used = isNext ? natural : used + Gaps.l + natural;
      most = max(most, min(used, room));
    }
    double high(List<(RenderBox, Size)> line) => line.fold(0, (most, part) => max(most, part.$2.height));
    final all = lines.fold(0.0, (all, line) => all + high(line)), size = constraints.constrain(Size(room.isFinite ? room : most, all));
    if (put == null) return size;
    // What is free in height goes to all lines.
    final more = lines.isEmpty ? 0.0 : max(0.0, size.height - all) / lines.length;
    var top = 0.0;
    for (final line in lines) {
      final own = high(line) + more;
      var left = 0.0;
      for (final (child, box) in line) {
        put(child, Offset(_hasEnd && child == lastChild ? size.width - box.width : left, top + (own - box.height) / 2));
        left += box.width + Gaps.l;
      }
      top += own;
    }
    return size;
  }

  @override
  void paint(PaintingContext context, Offset offset) => defaultPaint(context, offset);

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) => defaultHitTestChildren(result, position: position);
}

/// Takes one less in height than it is, so that the line of the open tab lies on the edge of the row.
class _OnEdge extends SingleChildRenderObjectWidget {
  const _OnEdge({required super.child});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderOnEdge();
}

class _RenderOnEdge extends RenderProxyBox {
  static Size _less(Size own) => Size(own.width, max(0, own.height - Shapes.line));

  @override
  double computeMinIntrinsicHeight(double width) => max(0, super.computeMinIntrinsicHeight(width) - Shapes.line);

  @override
  double computeMaxIntrinsicHeight(double width) => max(0, super.computeMaxIntrinsicHeight(width) - Shapes.line);

  @override
  Size computeDryLayout(covariant BoxConstraints constraints) => constraints.constrain(_less(child!.getDryLayout(constraints)));

  @override
  void performLayout() {
    child!.layout(constraints, parentUsesSize: true);
    size = constraints.constrain(_less(child!.size));
  }
}

/// What the area is about. It has an edge of its own, or it would look like a tab. A quiet one is
/// for where another place says it already.
class Name extends StatelessWidget {
  const Name(this.words, {super.key, this.isQuiet = false});
  final String words;
  final bool isQuiet;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Semantics(header: true, child: Container(
      // As high as the tabs. In a narrow area it stands above them.
      margin: const EdgeInsets.symmetric(vertical: 7),
      // Half a pixel up, so that these letters stand on one line with the smaller ones.
      padding: isQuiet ? null : const EdgeInsets.fromLTRB(6, 0.5, 6, 1.5),
      decoration: isQuiet ? null : BoxDecoration(
        color: colours.title, border: Border.all(color: colours.titleEdge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundTag),
      ),
      child: Text(words, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: isQuiet
          ? look.words(size: Fonts.small, line: 19, colour: colours.soft) : look.words(size: Fonts.calm, line: 19, weight: Fonts.strong)),
    ));
  }
}

class Tabs extends StatefulWidget {
  const Tabs({super.key, required this.at, required this.count, required this.onGo, required this.children, this.isTop = false});

  /// Which one is open, counted from 0.
  final int at;
  final int count;

  /// Somebody goes to this one with the arrow keys.
  final ValueChanged<int> onGo;

  /// On the top edge of the window, in front of what they belong to. They stay in one line and get
  /// narrower. Whoever puts them there draws what is around each.
  final bool isTop;

  /// Each has a `Tab`, alone or with something beside it.
  final List<Widget> children;

  @override
  State<Tabs> createState() => TabsState();
}

/// With a `GlobalKey<TabsState>`, others can bring the keyboard to a tab.
class TabsState extends State<Tabs> {
  final _tabs = <_TabState>{};

  /// From left to right, line by line.
  List<_TabState> get _inOrder => _tabs.toList()..sort((a, b) {
    final (one, other) = (a._focus.rect, b._focus.rect);
    return one.top != other.top ? one.top.compareTo(other.top) : one.left.compareTo(other.left);
  });

  /// Brings the keyboard to one of the tabs, counted from 0.
  void focusTab(int at) {
    final all = _inOrder;
    if (at >= 0 && at < all.length) all[at]._focus.requestFocus();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final by = event.logicalKey == LogicalKeyboardKey.arrowRight ? 1 : event.logicalKey == LogicalKeyboardKey.arrowLeft ? -1 : 0;
    // Something else can stand between them, such as what closes one.
    if (by == 0 || event is KeyUpEvent || !_tabs.any((tab) => tab._focus.hasPrimaryFocus)) return KeyEventResult.ignored;
    final next = (widget.at + by) % widget.count;
    widget.onGo(next);
    focusTab(next);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final all = [for (final (i, child) in widget.children.indexed) _InTabs(isFirst: i == 0, isTop: widget.isTop, child: child)];
    return Semantics(container: true, explicitChildNodes: true, child: Focus(
      canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey,
      child: widget.isTop
          ? ShrinkingLine(gap: 2, children: all)
          : _OnEdge(child: Wrap(spacing: Gaps.l, runSpacing: -Shapes.line, children: all)),
    ));
  }
}

class _InTabs extends InheritedWidget {
  const _InTabs({required this.isFirst, required this.isTop, required super.child});
  final bool isFirst, isTop;

  @override
  bool updateShouldNotify(_InTabs old) => old.isFirst != isFirst || old.isTop != isTop;
}

class Tab extends StatefulWidget {
  const Tab(
    this.words, {super.key, required this.isOn, required this.onPress, this.onPointerDown, this.onMenu, this.isApart = false, this.child, this.focus, this.hint,
  });

  final String words;
  final bool isOn;
  final VoidCallback onPress;

  /// To move it.
  final PointerDownEventListener? onPointerDown;

  /// After the right button of the mouse, with where that was in the window, or after the key for a
  /// menu, without a place.
  final void Function(FocusNode opener, Offset? at)? onMenu;

  /// It is about something else than those before it.
  final bool isApart;

  /// Instead of the words, which only a screen reader says then.
  final Widget? child;
  final FocusNode? focus;
  final String? hint;

  @override
  State<Tab> createState() => _TabState();
}

class _TabState extends State<Tab> {
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());
  TabsState? _tabs;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _tabs?._tabs.remove(this);
    _tabs = context.findAncestorStateOfType<TabsState>()?.._tabs.add(this);
  }

  @override
  void dispose() {
    _tabs?._tabs.remove(this);
    _own?.dispose();
    super.dispose();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final isMenu = event.logicalKey == LogicalKeyboardKey.contextMenu || (event.logicalKey == LogicalKeyboardKey.f10
      && HardwareKeyboard.instance.isShiftPressed);
    if (!isMenu || event is! KeyDownEvent || widget.onMenu == null) return KeyEventResult.ignored;
    widget.onMenu!(_focus, null);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final Tab(:words, :isOn, :onPress, :onPointerDown, :onMenu, :child, :hint) = widget;
    final place = context.dependOnInheritedWidgetOfExactType<_InTabs>(), isTop = place?.isTop ?? false, isApart = widget.isApart && !(place?.isFirst ?? true);
    _focus.skipTraversal = !isOn;
    Widget tab = Press(
      about: words, kind: 'tab', isOn: isOn, onPress: onPress, onKey: _onKey, hint: hint, focus: _focus,
      // There is room beside the words, but none above or below them.
      round: isTop ? Shapes.roundItem + Gaps.xs + 1 : Shapes.roundButton, ring: isTop ? -Shapes.focus - Gaps.xs : -Shapes.focus - Shapes.line, aside: isTop ? Gaps.s + 1 : Gaps.s,
      builder: (context, now) {
        final look = Look.of(context), colours = look.colours;
        // At the top, the row says which colour they have.
        final colour = isTop ? DefaultTextStyle.of(context).style.color : isOn || now.isOver ? colours.text : colours.soft;
        final face = DefaultTextStyle(
          style: look.words(size: Fonts.calm, line: 19, colour: colour), maxLines: 1, softWrap: false,
          overflow: isTop ? TextOverflow.ellipsis : TextOverflow.visible,
          child: child ?? Text(words),
        );
        if (isTop) return Align(alignment: Alignment.centerLeft, widthFactor: 1, child: face);
        return DecoratedBox(
          decoration: BoxDecoration(border: isOn ? Border(bottom: BorderSide(color: colours.main, width: Shapes.lineChosen)) : null),
          child: Container(height: Heights.bar, padding: const EdgeInsets.only(top: Shapes.line, bottom: Shapes.lineChosen + Shapes.line),
            child: Center(widthFactor: 1, child: face)),
        );
      },
    );
    if (onMenu != null) {
      tab = GestureDetector(excludeFromSemantics: true, onSecondaryTapUp: (details) => onMenu(_focus, details.globalPosition), child: tab);
    }
    if (onPointerDown != null) tab = Listener(onPointerDown: onPointerDown, child: tab);
    if (!isApart || isTop) return tab;
    return Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.l, children: [
      Container(width: Shapes.line, height: Heights.bar - 22, color: Look.of(context).colours.edge), tab,
    ]);
  }
}
