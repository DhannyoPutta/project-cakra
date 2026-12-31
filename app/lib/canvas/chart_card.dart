// The card of a chart: its frame, its connection point and its place. What is on it comes from
// whoever uses the canvas.

import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart' hide Canvas;

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/far.dart';
import 'cards.dart';
import 'face.dart';
import 'world.dart' show paintRing;

class ChartCard extends StatelessWidget {
  const ChartCard({
    super.key, required this.card, required this.shape, required this.isChosen, required this.hasRing, required this.focus,
    required this.onPress, required this.onTake, required this.onMove, required this.onDrop, required this.onLose, required this.child,
  });

  final Card card;

  /// What the wire to it carries.
  final String? shape;
  final bool isChosen;

  /// Somebody uses the keyboard, and it is here.
  final bool hasRing;
  final FocusNode focus;
  final VoidCallback onPress;

  /// Somebody drags the card. The places are in the window of the app.
  final ValueChanged<Offset> onTake, onMove;
  final VoidCallback onDrop, onLose;
  final Widget child;

  /// What somebody does with it means the same as long as it is the same card.
  bool isLike(ChartCard other) =>
      card == other.card && shape == other.shape && isChosen == other.isChosen && hasRing == other.hasRing && focus == other.focus && child == other.child;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    final (:name, :word, isLong: _) = simpleOf(card, simple);
    const beside = 10.0;
    final title = Positioned(
      top: 6, left: beside, right: beside,
      child: Text(card.kind, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(size: name, weight: Fonts.strong, line: 1.2 * name)),
    );
    final wrong = Positioned(top: 46, left: beside, child: Text(hasMistake, style: look.words(size: word, line: 1.2 * word, colour: look.colours.wrong)));
    return Semantics(
      container: true, explicitChildNodes: true, label: 'Chart ${card.kind}${isChosen ? ', chosen' : ''}', onTap: onPress,
      child: Focus(
        focusNode: focus,
        child: RawGestureDetector(
          behavior: HitTestBehavior.opaque, excludeFromSemantics: true,
          // What is on it hears a press first. A drag always takes the card.
          gestures: {
            TapGestureRecognizer: GestureRecognizerFactoryWithHandlers<TapGestureRecognizer>(TapGestureRecognizer.new, (tap) => tap.onTap = onPress),
            PanGestureRecognizer: GestureRecognizerFactoryWithHandlers<PanGestureRecognizer>(() => PanGestureRecognizer(allowedButtonsFilter: (buttons) => buttons == kPrimaryButton), (pan) => pan
              ..dragStartBehavior = DragStartBehavior.down
              ..onStart = ((start) => onTake(start.globalPosition))
              ..onUpdate = ((move) => onMove(move.globalPosition))
              ..onEnd = ((_) => onDrop())
              ..onCancel = onLose),
          },
          child: MouseRegion(
            cursor: SystemMouseCursors.click,
            child: Builder(builder: (context) {
              final isFar = Far.of(context);
              return CustomPaint(
                painter: _FramePainter(look, isChosen: isChosen), foregroundPainter: _PointPainter(look, shape: isFar ? null : shape, hasRing: hasRing),
                child: DefaultTextStyle(
                  style: look.words(size: Fonts.point),
                  child: Stack(fit: StackFit.expand, children: [
                    // What is on it can be pressed or has the keyboard only while one sees it.
                    ExcludeFocus(excluding: isFar, child: IgnorePointer(ignoring: isFar, child: child)),
                    if (isFar) title,
                    if (isFar && card.isWrong) wrong,
                  ]),
                ),
              );
            }),
          ),
        ),
      ),
    );
  }
}

class _FramePainter extends CustomPainter {
  const _FramePainter(this.look, {required this.isChosen});
  final Look look;
  final bool isChosen;

  @override
  void paint(canvas, size) {
    final box = Offset.zero & size;
    canvas.drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(Shapes.round)), Paint()..color = look.colours.card);
    frame(canvas, box, isChosen ? Shapes.lineChosen : Shapes.line, isChosen ? look.colours.main : look.canvas.edge);
  }

  @override
  bool shouldRepaint(_FramePainter old) => old.look != look || old.isChosen != isChosen;
}

class _PointPainter extends CustomPainter {
  const _PointPainter(this.look, {required this.shape, required this.hasRing});
  final Look look;
  final String? shape;
  final bool hasRing;

  @override
  void paint(canvas, size) {
    if (shape case final shape?) drawPoint(canvas, shape, const Offset(0, chartPoint), look);
    if (hasRing) paintRing(canvas, Offset.zero & size, look.canvas.text);
  }

  @override
  bool shouldRepaint(_PointPainter old) => old.look != look || old.shape != shape || old.hasRing != hasRing;
}
