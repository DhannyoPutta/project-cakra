// A small window at a point, with a line for each thing that one can do, or with a few fields. It
// never goes over the edge of the window, and goes away with Escape or when one does something
// else.

import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'above.dart';
import 'marking.dart';
import 'menu.dart';

/// Stands anywhere near what opens it, and has no size. With a `child` and `isOpen`, it can also
/// stand around it.
class Popup extends StatelessWidget {
  const Popup({
    super.key, required this.title, required this.opener, required this.onClose, required this.children, this.at, this.isOpen = true, this.wide,
    this.child = const SizedBox.shrink(),
  });

  final String title;

  /// The node of what opened it. It gets the keyboard back. Without `at`, a click on it is left to
  /// it, because it closes this by itself.
  final FocusNode opener;
  final VoidCallback onClose;
  final List<Widget> children;

  /// Where it opens, in the window, such as where the right button was pressed. Without it, below
  /// what opened it.
  final Offset? at;
  final bool isOpen;

  /// How wide what is in it is. Without it, as wide as its widest line.
  final double? wide;
  final Widget child;

  @override
  Widget build(BuildContext context) => Above(
    isOpen: isOpen, opener: opener, onAway: onClose, isFirm: true, isOpenerPart: at == null,
    place: (around) => _At(at ?? around.bottomLeft + const Offset(0, Gaps.xs)), child: child,
    above: (_) => _PopupBody(title: title, opener: opener, at: at, wide: wide, onClose: onClose, children: children),
  );
}

class _At extends SingleChildLayoutDelegate {
  _At(this.at);
  final Offset at;

  /// As far from the edge of the window as all that lies in it.
  static const _edge = Gaps.l;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) {
    final most = max(0.0, min(480.0, room.maxWidth - 2 * _edge));
    return BoxConstraints(minWidth: min(190, most), maxWidth: most, maxHeight: 0.7 * room.maxHeight);
  }

  @override
  Offset getPositionForChild(Size room, Size own) {
    double within(double at, double size, double room) => max(_edge, min(at, room - size - _edge));
    return Offset(within(at.dx, own.width, room.width), within(at.dy, own.height, room.height));
  }

  @override
  bool shouldRelayout(_At old) => true;
}

class _PopupBody extends StatefulWidget {
  const _PopupBody({required this.title, required this.opener, required this.at, required this.wide, required this.onClose, required this.children});
  final double? wide;
  final String title;
  final FocusNode opener;
  final Offset? at;
  final VoidCallback onClose;
  final List<Widget> children;

  @override
  State<_PopupBody> createState() => _PopupBodyState();
}

class _PopupBodyState extends State<_PopupBody> {
  final _focus = FocusNode();
  bool _hasFocus = false;

  @override
  void initState() {
    super.initState();
    // What is in it can still take it from there.
    _focus.requestFocus();
    FocusManager.instance.addEarlyKeyEventHandler(_onOpenerKey);
  }

  @override
  void didUpdateWidget(_PopupBody old) {
    super.didUpdateWidget(old);
    if (old.at != widget.at) _focus.requestFocus();
  }

  @override
  void dispose() {
    FocusManager.instance.removeEarlyKeyEventHandler(_onOpenerKey);
    _focus.dispose();
    super.dispose();
  }

  /// The keyboard can be on what opened it, which is not in here.
  KeyEventResult _onOpenerKey(KeyEvent event) => widget.opener.hasPrimaryFocus ? _onKey(widget.opener, event) : KeyEventResult.ignored;

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
    widget.onClose();
    widget.opener.requestFocus();
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) => Semantics(
    // The name is on what has the keyboard, so it is said when this opens.
    container: true, explicitChildNodes: true, label: widget.title, focusable: true, focused: _hasFocus,
    child: FocusTraversalGroup(child: Focus(
      focusNode: _focus, skipTraversal: true, onKeyEvent: _onKey, includeSemantics: false,
      onFocusChange: (hasFocus) {
        setState(() => _hasFocus = _focus.hasPrimaryFocus);
        if (!hasFocus) closeElsewhere(this, widget.opener, () => widget.onClose(), isOpenerPart: widget.at == null);
      },
      child: Raised(child: OwnScroll(padding: const EdgeInsets.all(Gaps.xs), child: switch (Column(
        crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [PopupTitle(widget.title), ...widget.children],
      )) {
        final all when widget.wide != null => SizedBox(width: widget.wide, child: all),
        final all => IntrinsicWidth(child: all),
      })),
    )),
  );
}

/// Above a group of lines.
class PopupTitle extends StatelessWidget {
  const PopupTitle(this.words, {super.key});
  final String words;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
    child: Semantics(header: true, child: Text(
      words, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis,
      style: Look.of(context).words(size: Fonts.small, line: Fonts.line, colour: Look.of(context).colours.soft),
    )),
  );
}

/// A few sentences in it. `child` is their text, mostly a `Text` or a `Named`.
class PopupWords extends StatelessWidget {
  const PopupWords({super.key, required this.child, this.isSoft = true});
  final Widget child;
  final bool isSoft;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Align(alignment: Alignment.centerLeft, child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 320),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
        child: DefaultTextStyle(style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: isSoft ? look.colours.soft : null), child: Marking(child: child)),
      ),
    ));
  }
}
