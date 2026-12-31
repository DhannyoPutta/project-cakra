// What everything has in common that is pressed: the pointer, the keyboard, what a screen reader
// says, the words under the pointer and the ring around it. It has no look of its own.

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'hint.dart';
import 'marking.dart';

/// `isFocused` is whether the keyboard came to it, `hasFocus` also if a click brought it there, and
/// `isHeld` only while the pointer is down on it.
typedef Pressed = ({bool isOver, bool isFocused, bool hasFocus, bool isHeld});

/// Flutter tells Windows less than other systems: not whether a button is on, not that something is a
/// tab, and no hint.
bool get isToldLess => defaultTargetPlatform == TargetPlatform.windows;

class Press extends StatefulWidget {
  const Press({
    super.key, required this.builder, required this.onPress, this.about, this.hint, this.isOff = false, this.isOpen, this.isOn, this.isFirst = false,
    this.focus, this.round = Shapes.roundButton, this.ring = Shapes.focus, this.aside = 0, this.isLink = false, this.onOver, this.onKey, this.kind = 'button',
    this.isSome = false,
    this.value, this.takesKeys = true,
  });

  final Widget Function(BuildContext context, Pressed now) builder;
  final VoidCallback? onPress;

  /// For screen readers, if what is on it does not say it.
  final String? about;

  /// Shows under the pointer, and says more than the words.
  final String? hint;

  /// It stays in reach of the keyboard and does nothing, so that nobody loses their place. A click does not
  /// bring the keyboard to it.
  final bool isOff;

  /// For one that opens something: whether that is open.
  final bool? isOpen;

  /// For one that stays pressed.
  final bool? isOn;

  /// It gets the keyboard as soon as it is there.
  final bool isFirst;
  final FocusNode? focus;

  /// The corners of the ring that shows where the keyboard is, and how far it is from the edge.
  /// Below 0 it is inside, for what is cut at its edge. Without `ring`, whoever builds it shows it.
  final double round;
  final double? ring;

  /// How much further that ring is away on the left and on the right.
  final double aside;
  final bool isLink;

  /// What a screen reader calls it: `button`, `tick`, `switch`, `one` of several, or `tab`.
  final String kind;

  /// For a tick: some of what it stands for is on, and some is not.
  final bool isSome;

  /// What stands there now, if it is more than on or off.
  final String? value;

  /// Whether a click brings the keyboard to it. Not for what is about the window, so that somebody can go on typing.
  final bool takesKeys;
  final ValueChanged<bool>? onOver;
  final FocusOnKeyEventCallback? onKey;

  @override
  State<Press> createState() => _PressState();
}

class _PressState extends State<Press> {
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());
  bool _isOver = false, _isHeld = false, _isByKey = false;

  /// Whether it was off when the pointer went down on it.
  bool _wasOff = false;

  @override
  void initState() {
    super.initState();
    watchKeys();
    // `autofocus` does nothing while something else has the keyboard.
    if (widget.isFirst) _focus.requestFocus();
  }

  void _press() {
    if (!widget.isOff) widget.onPress?.call();
  }

  /// Enter and Space press it at once, and only once while they are held.
  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    final said = widget.onKey?.call(node, event);
    if (said == KeyEventResult.handled) return said!;
    final isPress = event.logicalKey == LogicalKeyboardKey.enter || event.logicalKey == LogicalKeyboardKey.numpadEnter
      || event.logicalKey == LogicalKeyboardKey.space;
    if (!isPress || HardwareKeyboard.instance.isControlPressed || HardwareKeyboard.instance.isAltPressed || HardwareKeyboard.instance.isMetaPressed) {
      return KeyEventResult.ignored;
    }
    if (event is KeyDownEvent) _press();
    return KeyEventResult.handled;
  }

  void _hold(bool isHeld) {
    if (mounted && _isHeld != isHeld) setState(() => _isHeld = isHeld);
  }

  @override
  void dispose() {
    _own?.dispose();
    super.dispose();
  }

  /// Its words can be marked too, from beside it. The pointer still says that one can press.
  Widget _inWords(BuildContext context, Widget child) => !isAmongWords(context) ? child
      : DefaultSelectionStyle.merge(mouseCursor: widget.isOff ? SystemMouseCursors.basic : SystemMouseCursors.click, child: child);

  @override
  Widget build(BuildContext context) {
    final Press(:about, :isOff, :hint, :ring, :kind, :isOn) = widget;
    final isFocused = _focus.hasPrimaryFocus && _isByKey;
    final main = Look.of(context).colours.main;
    final isButton = kind == 'button' ? !widget.isLink && !(isToldLess && isOn != null) : kind == 'tab' && isToldLess;
    final pressed = Semantics(
      container: true, button: isButton ? true : null, link: widget.isLink ? true : null, enabled: !isOff, expanded: widget.isOpen,
      toggled: kind == 'button' || kind == 'switch' ? isOn : null, checked: kind == 'tick' || kind == 'one' ? isOn ?? false : null,
      mixed: widget.isSome ? true : null,
      selected: kind == 'tab' ? isOn : null, inMutuallyExclusiveGroup: kind == 'one' || kind == 'tab' ? true : null,
      label: kind == 'tab' && isToldLess && about != null ? '$about, tab' : about, value: widget.value,
      tooltip: hint == about ? null : hint, onTap: isOff ? null : _press,
      child: Focus(
        canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey,
        child: FocusableActionDetector(
          focusNode: _focus, mouseCursor: isOff ? SystemMouseCursors.basic : SystemMouseCursors.click,
          onShowHoverHighlight: (isOver) {
            setState(() => _isOver = isOver);
            widget.onOver?.call(isOver);
          },
          onFocusChange: (_) => setState(() => _isByKey = isByKey),
          child: Listener(onPointerDown: (_) => _wasOff = widget.isOff, child: Tapped(
            onTapDown: (_) {
              // Once it is on, Enter would do what nobody pressed. The same goes for a press that began before.
              if (_wasOff) return;
              if (widget.takesKeys) _focus.requestFocus();
              _hold(true);
            },
            onTapUp: (_) => _hold(false), onTapCancel: () => _hold(false), onTap: () => _wasOff ? null : _press(),
            child: CustomPaint(
              foregroundPainter: isFocused && ring != null ? RingPainter(main, round: widget.round, away: ring, aside: widget.aside) : null,
              child: ExcludeSemantics(excluding: about != null, child: _inWords(context, widget.builder(context,
                (isOver: _isOver && !isOff, isFocused: isFocused, hasFocus: _focus.hasPrimaryFocus, isHeld: _isHeld && !isOff)))),
            ),
          )),
        ),
      ),
    );
    return hint == null || hint.isEmpty ? pressed : Hint(words: hint, child: pressed);
  }
}

FocusManager? _watched;
bool _wasKey = false;

/// Whether the last thing that somebody did was with a key and not with the pointer. Only then what
/// gets the keyboard shows a ring: somebody who clicks knows where they are.
bool get isByKey => _wasKey;

/// Whoever asks `isByKey` calls this first, in `initState`.
void watchKeys() {
  final now = FocusManager.instance;
  if (_watched == now) return;
  // Each widget test has a new one, but the pointer stays the same.
  if (_watched == null) {
    GestureBinding.instance.pointerRouter.addGlobalRoute((event) {
      if (event is PointerDownEvent) _wasKey = false;
    });
  }
  _watched = now;
  _wasKey = false;
  now.addEarlyKeyEventHandler((event) {
    if (event is KeyDownEvent && !_beside.contains(event.logicalKey)) _wasKey = true;
    return KeyEventResult.ignored;
  });
}

/// They are held while one clicks.
final _beside = {
  LogicalKeyboardKey.shiftLeft, LogicalKeyboardKey.shiftRight, LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.controlRight,
  LogicalKeyboardKey.altLeft, LogicalKeyboardKey.altRight, LogicalKeyboardKey.metaLeft, LogicalKeyboardKey.metaRight,
};

/// The ring around what the keyboard is on, `away` from its edge.
class RingPainter extends CustomPainter {
  const RingPainter(this.colour, {required this.round, this.away = Shapes.focus, this.aside = 0});
  final Color colour;
  final double round, away;

  /// So much further away on the left and on the right.
  final double aside;

  /// The middle of its line, around something.
  Rect around(Rect what) => what.inflate(_far)._wider(aside);
  double get _far => away + Shapes.focus / 2;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRRect(
      RRect.fromRectAndRadius(around(Offset.zero & size), Radius.circular((round + _far).clamp(0, double.infinity))),
      Paint()
        ..color = colour
        ..style = PaintingStyle.stroke
        ..strokeWidth = Shapes.focus,
    );
  }

  @override
  bool shouldRepaint(RingPainter old) => old.colour != colour || old.round != round || old.away != away || old.aside != aside;
}

extension on Rect {
  Rect _wider(double by) => Rect.fromLTRB(left - by, top, right + by, bottom);
}
