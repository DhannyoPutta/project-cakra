// Something that follows the pointer until it is let go. Escape takes it back. After that it was
// no click, wherever it was let go.

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'look/path.dart';
import 'look/theme.dart';
import 'look/wear.dart';
import 'parts/above.dart';

/// How far the pointer moves before a click becomes a drag.
const unsteady = 8.0;

/// Belongs to a state, which begins it in the `onPointerDown` of a `Listener` and ends it in
/// `dispose`.
class Hold {
  _Held? _now;

  bool get isHeld => _now != null;

  /// `move` hears every move, `drop` where it was let go, but not if it was taken back, and `end`
  /// always comes last. Only after `dispose` nothing is called any more, not even `end`.
  void begin(PointerDownEvent event, {required void Function(PointerMoveEvent event) move, VoidCallback? drop, VoidCallback? end}) {
    if (_now != null || event.buttons != kPrimaryButton) return;
    _now = _Held(event, move, drop, () {
      _now = null;
      end?.call();
    });
  }

  void dispose() {
    final now = _now;
    _now = null;
    now?.over(isLeft: true);
  }
}

class _Held extends GestureArenaMember {
  _Held(this.start, this.move, this.drop, this.end) {
    GestureBinding.instance.pointerRouter.addRoute(start.pointer, _hear);
    FocusManager.instance.addEarlyKeyEventHandler(_onKey);
    _entry = GestureBinding.instance.gestureArena.add(start.pointer, this);
  }

  final PointerDownEvent start;
  final void Function(PointerMoveEvent event) move;
  final VoidCallback? drop;
  final VoidCallback end;
  late final GestureArenaEntry _entry;
  bool _isFar = false, _isOver = false;

  void _hear(PointerEvent event) {
    if (event is PointerMoveEvent) {
      if (!_isFar && (event.position - start.position).distance >= unsteady) {
        _isFar = true;
        // Whatever is under the pointer hears that this is no click.
        _entry.resolve(GestureDisposition.accepted);
      }
      move(event);
    } else if (event is PointerUpEvent) {
      drop?.call();
      over();
    } else if (event is PointerCancelEvent) {
      over();
    }
  }

  KeyEventResult _onKey(KeyEvent event) {
    if (event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
    over();
    return KeyEventResult.handled;
  }

  void over({bool isLeft = false}) {
    if (_isOver) return;
    _isOver = true;
    GestureBinding.instance.pointerRouter.removeRoute(start.pointer, _hear);
    FocusManager.instance.removeEarlyKeyEventHandler(_onKey);
    if (!_isFar) _entry.resolve(GestureDisposition.rejected);
    if (!isLeft) end();
  }

  @override
  void acceptGesture(int pointer) {}

  @override
  void rejectGesture(int pointer) {}
}

/// Where something goes when it is let go. It fills its place and takes no clicks.
class Target extends StatelessWidget {
  const Target(this.words, {super.key});
  final String words;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Over(child: IgnorePointer(child: CustomPaint(
      painter: _TargetPainter(look.colours.target, look.colours.main), child: Center(child: Text(words, style: look.words(), textAlign: TextAlign.center)),
    )));
  }
}

class _TargetPainter extends CustomPainter {
  const _TargetPainter(this.back, this.edge);
  final Color back, edge;

  @override
  void paint(Canvas canvas, Size size) {
    final box = RRect.fromRectAndRadius((Offset.zero & size).deflate(Shapes.lineChosen / 2), const Radius.circular(Shapes.roundPanel - Shapes.lineChosen / 2));
    canvas
      ..drawRRect(box, Paint()..color = back)
      ..drawPath(dashed(Path()..addRRect(box), Shapes.dash), Paint()
        ..color = edge
        ..style = PaintingStyle.stroke
        ..strokeWidth = Shapes.lineChosen);
  }

  @override
  bool shouldRepaint(_TargetPainter old) => old.back != back || old.edge != edge;
}

/// What is being moved. Whoever shows it puts it at the pointer, 12 to the right and 10 below.
class InHand extends StatelessWidget {
  const InHand(this.words, {super.key});
  final String words;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Over(child: IgnorePointer(child: Container(
      constraints: const BoxConstraints(maxWidth: 260), padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
      decoration: BoxDecoration(color: colours.edge, borderRadius: BorderRadius.circular(Shapes.round), boxShadow: [shadowOf(colours, down: 4, blur: 14)]),
      child: Text(words, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.calm)),
    )));
  }
}
