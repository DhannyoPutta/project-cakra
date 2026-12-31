// The signs that nobody would see in a code, and their names under the pointer.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../parts/hint.dart';

/// What the engine does not take, because nobody would see that it is there, and what moves the cursor of a terminal.
final unseen = RegExp('[\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u00a0\\u00ad\\u061c\\u115f\\u1160\\u1680\\u180b-\\u180e\\u2000-\\u200f\\u2028-\\u202f\\u205f-\\u206f\\u2800\\u3000\\u3164\\ufe00-\\ufe0f\\ufeff\\ufff9-\\ufffc]');

/// As Unicode calls them. Of the others the number is told.
const _names = {
  0x00: 'null', 0x07: 'bell', 0x08: 'backspace', 0x0b: 'vertical tab', 0x0c: 'form feed', 0x0d: 'carriage return', 0x1b: 'escape', 0x7f: 'delete',
  0xa0: 'no-break space', 0xad: 'soft hyphen', 0x61c: 'arabic letter mark', 0x2002: 'en space', 0x2003: 'em space', 0x2007: 'figure space', 0x2009: 'thin space', 0x200a: 'hair space',
  0x200b: 'zero width space', 0x200c: 'zero width non-joiner', 0x200d: 'zero width joiner', 0x200e: 'left-to-right mark', 0x200f: 'right-to-left mark',
  0x2028: 'line separator', 0x2029: 'paragraph separator', 0x202a: 'left-to-right embedding', 0x202b: 'right-to-left embedding', 0x202c: 'pop directional formatting',
  0x202d: 'left-to-right override', 0x202e: 'right-to-left override', 0x202f: 'narrow no-break space', 0x2060: 'word joiner', 0x2066: 'left-to-right isolate',
  0x2067: 'right-to-left isolate', 0x2068: 'first strong isolate', 0x2069: 'pop directional isolate', 0x3000: 'ideographic space', 0xfe0e: 'variation selector', 0xfe0f: 'variation selector',
  0xfeff: 'zero width no-break space', 0xfffc: 'object replacement character',
};

String nameOf(int code) {
  final number = 'U+${code.toRadixString(16).toUpperCase().padLeft(4, '0')}', name = _names[code];
  return name == null ? 'Hidden character: $number' : 'Hidden character: $name ($number)';
}

/// The words for a sign, and where it is.
typedef Unseen = ({String words, Rect at});

/// Tells the name of the sign under the pointer after a moment.
class UnseenHint extends StatefulWidget {
  const UnseenHint({super.key, required this.find, required this.moves, required this.child});
  final Unseen? Function(Offset point) find;

  /// Tells when the text is no longer where it was.
  final Listenable moves;
  final Widget child;

  @override
  State<UnseenHint> createState() => _UnseenHintState();
}

class _UnseenHintState extends State<UnseenHint> {
  final _tip = GlobalKey<RawTooltipState>();
  Unseen? _over;
  bool _isTold = false;
  Timer? _waiting;

  @override
  void initState() {
    super.initState();
    widget.moves.addListener(_forget);
  }

  @override
  void didUpdateWidget(UnseenHint old) {
    super.didUpdateWidget(old);
    if (old.moves == widget.moves) return;
    old.moves.removeListener(_forget);
    widget.moves.addListener(_forget);
  }

  @override
  void dispose() {
    widget.moves.removeListener(_forget);
    _waiting?.cancel();
    super.dispose();
  }

  void _onHover(PointerEvent event) {
    final now = widget.find(event.localPosition);
    if (now == _over) return;
    _forget();
    _over = now;
    if (now == null) return;
    _waiting = Timer(const Duration(milliseconds: 500), () {
      setState(() => _isTold = true);
      WidgetsBinding.instance.addPostFrameCallback((_) => _tip.currentState?.ensureTooltipVisible());
    });
  }

  void _forget() {
    _waiting?.cancel();
    _over = null;
    if (!_isTold) return;
    RawTooltip.dismissAllToolTips();
    setState(() => _isTold = false);
  }

  @override
  Widget build(BuildContext context) => MouseRegion(
    onHover: _onHover, onExit: (_) => _forget(), opaque: false,
    child: Listener(
      onPointerDown: (_) => _forget(),
      child: Stack(fit: StackFit.passthrough, children: [
        widget.child,
        if (_over case (:final words, :final at) when _isTold) Positioned.fromRect(rect: at, child: IgnorePointer(child: Hint(tip: _tip, words: words, child: const SizedBox.expand()))),
      ]),
    ),
  );
}
