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
  const Bar({super.key, required this.children, this.end = const [], this.onPointerDown, this.isClosed = false, this.onPress});

  /// From the left on. What has no room goes into a second line.
  final List<Widget> children;

  /// The same from the right edge on.
  final List<Widget> end;

  /// For a row that is taken to move all of its tabs.
  final PointerDownEventListener? onPointerDown;

  /// Only the row is left, and a click on it opens what belongs to it.
  final bool isClosed;
  final VoidCallback? onPress;

  static Widget _line(List<Widget> all) => Wrap(spacing: Gaps.l, crossAxisAlignment: WrapCrossAlignment.center, children: all);

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    Widget bar = DecoratedBox(
      // The line of the open tab lies on it, so it takes no room.
      decoration: BoxDecoration(border: isClosed ? null : Border(bottom: BorderSide(color: look.colours.edge, width: Shapes.line))),
      child: Container(
        constraints: const BoxConstraints(minHeight: Heights.bar), width: double.infinity, padding: const EdgeInsets.only(left: Gaps.l, right: Gaps.s),
        child: Align(alignment: Alignment.centerLeft, heightFactor: 1, child: SizedBox(width: double.infinity, child: DefaultTextStyle(
          style: look.words(size: Fonts.calm),
          child: end.isEmpty ? _line(children) : _Ends(children: [_line(children), _line(end)]),
        ))),
      ),
    );
    if (onPress != null) bar = GestureDetector(behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onTap: onPress, child: bar);
    if (onPointerDown != null) bar = Listener(behavior: HitTestBehavior.opaque, onPointerDown: onPointerDown, child: bar);
    if (isClosed || onPointerDown != null) bar = MouseRegion(cursor: isClosed ? SystemMouseCursors.click : SystemMouseCursors.grab, child: bar);
    return bar;
  }
}

/// Two parts at both ends of a line. If there is no room for that, the second one stands below, at
/// the right too.
class _Ends extends MultiChildRenderObjectWidget {
  const _Ends({required super.children});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderEnds();
}

class _End extends ContainerBoxParentData<RenderBox> {}

class _RenderEnds extends RenderBox with ContainerRenderObjectMixin<RenderBox, _End>, RenderBoxContainerDefaultsMixin<RenderBox, _End> {
  @override
  void setupParentData(RenderBox child) {
    if (child.parentData is! _End) child.parentData = _End();
  }

  @override
  double computeMinIntrinsicWidth(double height) => max(firstChild!.getMinIntrinsicWidth(height), lastChild!.getMinIntrinsicWidth(height));

  @override
  double computeMaxIntrinsicWidth(double height) => firstChild!.getMaxIntrinsicWidth(height) + lastChild!.getMaxIntrinsicWidth(height);

  @override
  double computeMinIntrinsicHeight(double width) => computeDryLayout(BoxConstraints(maxWidth: width)).height;

  @override
  double computeMaxIntrinsicHeight(double width) => computeMinIntrinsicHeight(width);

  @override
  Size computeDryLayout(BoxConstraints constraints) => _layout(constraints, ChildLayoutHelper.dryLayoutChild, null);

  @override
  void performLayout() => size = _layout(constraints, ChildLayoutHelper.layoutChild, (child, at) => (child.parentData! as _End).offset = at);

  Size _layout(BoxConstraints constraints, Size Function(RenderBox child, BoxConstraints limits) lay, void Function(RenderBox child, Offset at)? put) {
    final each = BoxConstraints(maxWidth: constraints.maxWidth), first = lay(firstChild!, each), last = lay(lastChild!, each), both = first.width + last.width;
    final wide = constraints.maxWidth.isFinite ? constraints.maxWidth : both, isBeside = both <= wide;
    final high = isBeside ? max(first.height, last.height) : first.height + last.height;
    put?.call(firstChild!, Offset(0, isBeside ? (high - first.height) / 2 : 0));
    put?.call(lastChild!, Offset(wide - last.width, isBeside ? (high - last.height) / 2 : first.height));
    return constraints.constrain(Size(wide, high));
  }

  @override
  void paint(PaintingContext context, Offset offset) => defaultPaint(context, offset);

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) => defaultHitTestChildren(result, position: position);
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
      // One more below, because of the edge of the row.
      margin: isQuiet ? const EdgeInsets.fromLTRB(0, 9, 0, 10) : const EdgeInsets.fromLTRB(0, 7, 0, 8),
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
          : Wrap(spacing: Gaps.l, children: all),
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
      about: words, kind: 'tab', isOn: isOn, onPress: onPress, onKey: _onKey, hint: hint, focus: _focus, round: 0, ring: -Shapes.focus,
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
