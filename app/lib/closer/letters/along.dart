// The stage of all lenses with letters: it goes along one line, closer and further away, and up and
// down through the rows below it. What it shows is painted by the lens.

import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../hold.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/press.dart' show RingPainter;
import '../span.dart';

/// How far down somebody went, in logical pixels.
class Down extends ValueNotifier<double> {
  Down() : super(0);

  /// How much there is below, which the painter knows.
  double most = 0;
  void move(double by) => value = (value + by).clamp(0, max(0, most));
}

class Along extends StatefulWidget {
  const Along({
    super.key, required this.span, required this.down, required this.painter, required this.about, required this.said, required this.onRoom,
    required this.onPick,
    this.left = 0, this.isScrolled = false,
  });

  final Span span;
  final Down down;
  final CustomPainter painter;
  final String about, said;

  /// How large the stage is, once that is known and when it changes.
  final ValueChanged<Size> onRoom;
  final ValueChanged<Offset> onPick;

  /// Beside the letters, for the names of the rows.
  final double left;

  /// The wheel goes down instead of closer.
  final bool isScrolled;

  @override
  State<Along> createState() => _AlongState();
}

class _AlongState extends State<Along> {
  final _hold = Hold(), _focus = FocusNode();
  Size _room = Size.zero;
  bool _isRinged = false;
  double _scale = 1;

  double get _wide => max(1, _room.width - widget.left);

  @override
  void dispose() {
    _hold.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _zoom(double by, double x) => widget.span.zoom(by, ((x - widget.left) / _wide).clamp(0, 1));

  void _move(Offset by) {
    widget.span.move(-by.dx / _wide * widget.span.long);
    widget.down.move(-by.dy);
  }

  void _onDown(PointerDownEvent event) {
    _focus.requestFocus();
    var last = event.position, isMoved = false;
    _hold.begin(event, move: (move) {
      if (!isMoved && (move.position - event.position).distance < unsteady) return;
      isMoved = true;
      _move(move.position - last);
      last = move.position;
    }, drop: () => isMoved ? null : widget.onPick(event.localPosition));
  }

  void _onSignal(PointerSignalEvent event) {
    if (event is PointerScaleEvent) return _zoom(event.scale, event.localPosition.dx);
    if (event is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(event, (_) {
      final keys = HardwareKeyboard.instance, far = event.scrollDelta;
      if (far.dx.abs() > far.dy.abs()) return _move(Offset(-far.dx, 0));
      if (keys.isShiftPressed) return widget.isScrolled ? _move(Offset(-far.dy, 0)) : widget.down.move(far.dy);
      if (widget.isScrolled && !keys.isControlPressed && !keys.isMetaPressed) return widget.down.move(far.dy);
      _zoom(exp(-far.dy / 400), event.localPosition.dx);
    });
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    if (event is KeyUpEvent || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final span = widget.span, step = span.long * (keys.isShiftPressed ? 1 : 0.2), page = _room.height * 0.8;
    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowLeft: span.move(-step);
      case LogicalKeyboardKey.arrowRight: span.move(step);
      case LogicalKeyboardKey.arrowUp: widget.down.move(-3 * rowStep);
      case LogicalKeyboardKey.arrowDown: widget.down.move(3 * rowStep);
      case LogicalKeyboardKey.pageUp: widget.down.move(-page);
      case LogicalKeyboardKey.pageDown: widget.down.move(page);
      // To the start of what somebody mostly goes through.
      case LogicalKeyboardKey.home: widget.isScrolled ? widget.down.value = 0 : span.move(-span.all);
      case LogicalKeyboardKey.end: widget.isScrolled ? widget.down.value = widget.down.most : span.move(span.all);
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  static const rowStep = Heights.row / 2;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, box) {
    if (box.biggest != _room) {
      _room = box.biggest;
      WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? widget.onRoom(_room) : null);
    }
    return Semantics(
      container: true, label: widget.about, value: widget.said, hint: 'Left and right go along it, plus and minus go closer and further away',
      child: Focus(
        focusNode: _focus, autofocus: true, onKeyEvent: _onKey,
        onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
        child: Listener(
          behavior: HitTestBehavior.opaque, onPointerDown: _onDown, onPointerSignal: _onSignal, onPointerPanZoomStart: (_) => _scale = 1,
          onPointerPanZoomUpdate: (event) {
            _move(event.localPanDelta);
            if (event.scale != _scale) _zoom(event.scale / _scale, event.localPosition.dx);
            _scale = event.scale;
          },
          child: CustomPaint(
            foregroundPainter: _isRinged ? RingPainter(Look.of(context).colours.main, round: Shapes.roundPanel, away: -Shapes.focus) : null,
            child: RepaintBoundary(child: CustomPaint(size: Size.infinite, painter: widget.painter)),
          ),
        ),
      ),
    );
  });
}
