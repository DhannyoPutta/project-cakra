// What one can do with something, behind the button that was pressed: a line for each. The
// button has `isOpen`, and a click on it while the menu is there closes it.

import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'above.dart';
import 'button.dart' show Shape;
import 'pick.dart';
import 'press.dart';

class Act {
  const Act(this.words, {required this.onPick, this.sign, this.isOff = false, this.isApart = false});
  final String words;

  /// One of `Signs`, where a button beside has the same.
  final String? sign;
  final VoidCallback onPick;

  /// It stays in reach of the keyboard and does nothing.
  final bool isOff;

  /// With a line between it and those above.
  final bool isApart;
}

/// Stands anywhere near its button, and has no size. With a `child` and `isOpen`, it can also
/// stand around it.
class Menu extends StatelessWidget {
  const Menu({super.key, required this.words, required this.opener, required this.items, required this.onClose, this.isOpen = true,
    this.child = const SizedBox.shrink()});

  /// For screen readers, such as "More about the card Next week".
  final String words;

  /// The node of the button. It gets the keyboard back.
  final FocusNode opener;
  final List<Act> items;
  final VoidCallback onClose;
  final bool isOpen;
  final Widget child;

  @override
  Widget build(BuildContext context) => Above(
    isOpen: isOpen, opener: opener, onAway: onClose, follows: true, place: (around) => _InArea(around, areaOf(opener, MediaQuery.sizeOf(context))),
    above: (_) => _MenuLines(words: words, opener: opener, items: items, onClose: onClose), child: child,
  );
}

const _least = 190.0, _most = 420.0;

class _InArea extends SingleChildLayoutDelegate {
  _InArea(Rect opener, this.area) : _around = opener.shift(-area.topLeft);
  final Rect area, _around;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) {
    final most = max(0.0, min(_most, room.maxWidth - Gaps.l));
    return BoxConstraints(minWidth: min(_least, most), maxWidth: most, maxHeight: roomBeside(_around, area.size));
  }

  @override
  Offset getPositionForChild(Size room, Size own) {
    // At the right side, its right edge is that of the button.
    final start = _around.center.dx > area.width / 2 ? _around.right - own.width : _around.left;
    final (:left, :top, most: _) = putBeside(Rect.fromLTWH(start, _around.top, _around.width, _around.height), own, area.size);
    return area.topLeft + Offset(left, top);
  }

  @override
  bool shouldRelayout(_InArea old) => true;
}

class _MenuLines extends StatefulWidget {
  const _MenuLines({required this.words, required this.opener, required this.items, required this.onClose});
  final String words;
  final FocusNode opener;
  final List<Act> items;
  final VoidCallback onClose;

  @override
  State<_MenuLines> createState() => _MenuLinesState();
}

class _MenuLinesState extends State<_MenuLines> {
  final _nodes = <FocusNode>[];

  void _fit() {
    while (_nodes.length < widget.items.length) {
      _nodes.add(FocusNode(skipTraversal: true));
    }
  }

  @override
  void initState() {
    super.initState();
    _fit();
    _nodes.firstOrNull?.requestFocus();
  }

  @override
  void didUpdateWidget(_MenuLines old) {
    super.didUpdateWidget(old);
    _fit();
  }

  @override
  void dispose() {
    for (final node in _nodes) {
      node.dispose();
    }
    super.dispose();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final keys = HardwareKeyboard.instance, key = event.logicalKey, letter = event.character;
    if (event is KeyUpEvent || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    if (key == LogicalKeyboardKey.tab || key == LogicalKeyboardKey.escape) {
      // It closes only this, and Tab goes on from the button.
      widget.opener.requestFocus();
      widget.onClose();
      if (key == LogicalKeyboardKey.tab) keys.isShiftPressed ? widget.opener.previousFocus() : widget.opener.nextFocus();
      return KeyEventResult.handled;
    }
    final at = _nodes.indexWhere((node) => node.hasPrimaryFocus), isLetter = letter != null && letter.trim().isNotEmpty && letter.runes.first > 32;
    final next = nextLine(key, at, widget.items.length) ?? (isLetter ? lineWith(letter, [for (final act in widget.items) act.words], at) : null);
    if (next == null || next < 0) return KeyEventResult.ignored;
    _nodes[next].requestFocus();
    Scrollable.ensureVisible(_nodes[next].context!, alignmentPolicy: key == LogicalKeyboardKey.arrowUp || key == LogicalKeyboardKey.home
        ? ScrollPositionAlignmentPolicy.keepVisibleAtStart : ScrollPositionAlignmentPolicy.keepVisibleAtEnd);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) => Semantics(
    container: true, explicitChildNodes: true, label: widget.words,
    child: Focus(
      canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey,
      onFocusChange: (hasFocus) {
        if (!hasFocus) closeElsewhere(this, widget.opener, () => widget.onClose());
      },
      child: Raised(child: OwnScroll(padding: const EdgeInsets.all(Gaps.xs), child: IntrinsicWidth(child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min,
        children: [
          for (final (i, act) in widget.items.indexed)
            Item(act.words, isOff: act.isOff, isApart: act.isApart, isInMenu: true, focus: _nodes[i], onPress: () {
              // First, because what is picked can bring the keyboard somewhere else.
              widget.opener.requestFocus();
              widget.onClose();
              act.onPick();
            }),
        ],
      )))),
    ),
  );
}

/// Whether the keyboard went to something else than the opener. Not if it is on nothing, as when
/// the whole window lost it.
bool isElsewhere(FocusNode opener, {bool isOpenerPart = true}) {
  final now = FocusManager.instance.primaryFocus;
  return now != null && now is! FocusScopeNode && !(isOpenerPart && now == opener);
}

/// Closes what belongs to `state` if the keyboard went to something else. A click closes it as well,
/// and brings the keyboard there. So this looks once that is drawn, and `close` is only called once.
void closeElsewhere(State state, FocusNode opener, VoidCallback close, {bool isOpenerPart = true}) {
  WidgetsBinding.instance
    ..addPostFrameCallback((_) {
      if (!state.mounted || !isElsewhere(opener, isOpenerPart: isOpenerPart)) return;
      var isBack = false;
      FocusManager.instance.primaryFocus?.context?.visitAncestorElements((one) => !(isBack = one == state.context));
      if (!isBack) close();
    })
    ..ensureVisualUpdate();
}

/// Scrolls only itself. What is around it in the tree, such as the page, is not above it on the
/// screen and must not move.
class OwnScroll extends StatelessWidget {
  const OwnScroll({super.key, required this.child, this.padding = EdgeInsets.zero});
  final Widget child;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) => SingleChildScrollView(primary: false, padding: padding, child: child);
}

/// One line of a menu, also in a small window with others.
class Item extends StatelessWidget {
  const Item(this.words, {super.key, required this.onPress, this.isOff = false, this.isApart = false, this.isCode = false, this.more, this.below, this.focus,
    this.isInMenu = false});
  final String words;
  final VoidCallback onPress;
  final bool isOff, isApart, isCode;

  /// At the right, such as the value that one would get.
  final String? more;

  /// In a second line, for something long, such as a folder.
  final String? below;
  final FocusNode? focus;

  /// The keys of the menu go through its lines, and the one that has the keyboard is only tinted.
  final bool isInMenu;

  @override
  Widget build(BuildContext context) {
    final line = Press(
      about: [words, ?more, ?below].join(' '), onPress: onPress, isOff: isOff, focus: focus, round: Shapes.roundItem, ring: isInMenu ? null : -Shapes.focus,
      builder: (context, now) => ItemFace(words, isOff: isOff, isAt: now.isOver || now.hasFocus, isCode: isCode, more: more, below: below),
    );
    return isApart ? Apart(child: line) : line;
  }
}

/// With a line above it.
class Apart extends StatelessWidget {
  const Apart({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) =>
      Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [const PopupRule(), child]);
}

/// Between the lines of a menu or a small window.
class PopupRule extends StatelessWidget {
  const PopupRule({super.key});

  @override
  Widget build(BuildContext context) =>
      Container(height: Shapes.line, margin: const EdgeInsets.symmetric(vertical: Gaps.xs), color: Look.of(context).colours.edge);
}

/// How a line looks. `Item` can be pressed.
class ItemFace extends StatelessWidget {
  const ItemFace(this.words, {super.key, this.sign, this.isOff = false, this.isAt = false, this.isCode = false, this.more, this.below});
  final String words;
  final bool isOff, isAt, isCode;
  final String? sign, more, below;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, soft = isOff ? colours.onOff : colours.soft;
    return Container(
      constraints: const BoxConstraints(minHeight: Heights.item), padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
      decoration: BoxDecoration(color: isAt && !isOff ? colours.picked : null, borderRadius: BorderRadius.circular(Shapes.roundItem)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        Row(children: [
          if (sign case final sign?) Padding(padding: const EdgeInsets.only(right: Gaps.s), child: Shape(sign, colour: soft)),
          Expanded(child: Text(words, style: look.words(size: Fonts.calm, line: Fonts.line, colour: isOff ? colours.onOff : null, isCode: isCode))),
          if (more case final more?) Padding(padding: const EdgeInsets.only(left: Gaps.l), child: Text(more, style: look.words(size: Fonts.small, line: Fonts.line, colour: soft))),
        ]),
        if (below case final below?) Text(below, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: soft, isCode: true)),
      ]),
    );
  }
}
