// Cut, Copy, Paste and the like at the pointer, for a field, the code editor and the terminal.
// What it belongs to keeps the keyboard and what is marked in it, and tells the menu of the keys.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import 'above.dart';
import 'menu.dart';
import 'pick.dart';

class EditMenu extends StatefulWidget {
  const EditMenu({super.key, required this.opener, required this.acts, required this.child});

  /// The node of what it belongs to. Without the keyboard there, the menu goes away.
  final FocusNode opener;

  /// Asked whenever it opens.
  final List<Act> Function() acts;
  final Widget child;

  @override
  State<EditMenu> createState() => EditMenuState();
}

class EditMenuState extends State<EditMenu> {
  Offset? _place;

  /// The line that the keys are on.
  int _at = -1;

  @override
  void initState() {
    super.initState();
    widget.opener.addListener(_onFocus);
  }

  @override
  void didUpdateWidget(EditMenu old) {
    super.didUpdateWidget(old);
    if (old.opener == widget.opener) return;
    old.opener.removeListener(_onFocus);
    widget.opener.addListener(_onFocus);
  }

  @override
  void dispose() {
    widget.opener.removeListener(_onFocus);
    super.dispose();
  }

  void _onFocus() {
    if (!widget.opener.hasFocus) close();
  }

  /// At a point of the window.
  void open(Offset at) => setState(() {
    _place = at;
    _at = -1;
  });

  void close() {
    if (mounted && _place != null) setState(() => _place = null);
  }

  void _pick(Act act) {
    if (act.isOff) return;
    close();
    act.onPick();
  }

  /// Whether the key was for the menu. Any other key closes it and goes where it belongs.
  bool onKey(KeyEvent event) {
    if (event is KeyUpEvent) return false;
    final key = event.logicalKey;
    if (_place != null) {
      final acts = widget.acts(), next = nextLine(key, _at, acts.length);
      if (next != null) {
        setState(() => _at = next);
        return true;
      }
      if (key == LogicalKeyboardKey.enter && _at >= 0) {
        _pick(acts[_at]);
        return true;
      }
      close();
      if (key == LogicalKeyboardKey.escape) return true;
    }
    return false;
  }

  @override
  Widget build(BuildContext context) => Above(
    isOpen: _place != null, opener: widget.opener, isOpenerPart: false, onAway: close, place: (_) => _AtPoint(_place ?? Offset.zero),
    above: (_) => TextFieldTapRegion(child: Raised(child: Padding(padding: const EdgeInsets.all(Gaps.xs), child: IntrinsicWidth(child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min,
      children: [
        for (final (i, act) in widget.acts().indexed)
          if (_line(act, i) case final line) act.isApart ? Apart(child: line) : line,
      ],
    ))))),
    child: widget.child,
  );

  Widget _line(Act act, int i) => Semantics(
    container: true, button: true, enabled: !act.isOff, label: act.words, onTap: () => _pick(act),
    child: MouseRegion(
      cursor: act.isOff ? SystemMouseCursors.basic : SystemMouseCursors.click, onHover: (_) => i == _at ? null : setState(() => _at = i),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onTap: () => _pick(act),
        child: ExcludeSemantics(child: ItemFace(act.words, sign: act.sign, isOff: act.isOff, isAt: i == _at)),
      ),
    ),
  );
}

class _AtPoint extends SingleChildLayoutDelegate {
  _AtPoint(this.at);
  final Offset at;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) => room.loosen();

  /// To the left or above, if there is no room for it on the other side.
  @override
  Offset getPositionForChild(Size room, Size own) {
    double put(double at, double size, double room) => at + size <= room ? at : (at - size).clamp(0, double.infinity);
    return Offset(put(at.dx, own.width, room.width), put(at.dy, own.height, room.height));
  }

  @override
  bool shouldRelayout(_AtPoint old) => true;
}
