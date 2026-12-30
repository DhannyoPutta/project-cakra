// The real fields for the settings of a card, exactly above the drawn ones. Only the card under
// the pointer has them, and the one in which somebody types, because hundreds of real fields
// would make the board slow.

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart' hide Canvas;

import '../knobs/knobs.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/press.dart';
import '../parts/value.dart';
import 'cards.dart';

/// How large they are together. They begin at the left edge of the card, `topOfKnobs` below its top.
Size sizeOnTop(Card card) => Size(card.size.width, heightOfLines(card.knobs));

class KnobsOnTop extends StatelessWidget {
  const KnobsOnTop({super.key, required this.card, required this.onTurn, required this.onMore, required this.onTyping});
  final Card card;
  final Turn onTurn;
  final ValueChanged<String> onMore;

  /// The keyboard came to one of them, or went away.
  final ValueChanged<bool> onTyping;

  @override
  Widget build(BuildContext context) {
    final (:shown, :more) = shownOf(card.knobs);
    return Semantics(
      container: true, explicitChildNodes: true, label: 'Settings of ${card.name}',
      child: Focus(
        canRequestFocus: false, skipTraversal: true, includeSemantics: false, onFocusChange: onTyping,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: besideKnobs),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            for (final (i, knob) in shown.indexed)
              Padding(
                padding: EdgeInsets.only(top: i == 0 ? 0 : betweenKnobs),
                child: _OnlyRight(
                  width: widthOfKnob(knob) + Shapes.line,
                  child: KnobLine(key: ValueKey(knob.name), knob: knob, width: widthOfKnob(knob), turn: (value) => onTurn(card.name, knob.name, value)),
                ),
              ),
            if (more > 0)
              Press(
                onPress: () => onMore(card.name),
                builder: (context, now) => Container(
                  height: moreHeight, padding: const EdgeInsets.only(left: besideKnobs, top: betweenKnobs - Shapes.line), alignment: Alignment.centerLeft,
                  child: Text('$more more', style: Look.of(context).words(size: Fonts.small, colour: now.isOver ? Look.of(context).colours.text : Look.of(context).colours.soft)),
                ),
              ),
          ]),
        ),
      ),
    );
  }
}

/// Only what is at the right hears the pointer. By the names at the left, the card can still be dragged.
class _OnlyRight extends SingleChildRenderObjectWidget {
  const _OnlyRight({required this.width, super.child});
  final double width;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderOnlyRight(width);
  @override
  void updateRenderObject(BuildContext context, _RenderOnlyRight renderObject) => renderObject.width = width;
}

class _RenderOnlyRight extends RenderProxyBox {
  _RenderOnlyRight(this.width);
  double width;

  @override
  bool hitTest(BoxHitTestResult result, {required Offset position}) => position.dx >= size.width - width && super.hitTest(result, position: position);
}
