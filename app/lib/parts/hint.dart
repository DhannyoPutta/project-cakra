// A few words that show under the pointer after a moment.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';

class Hint extends StatelessWidget {
  const Hint({super.key, required this.words, required this.child, this.tip});
  final String words;
  final Widget child;

  /// Shows it (`ensureTooltipVisible`) for something that is no widget, such as a word of a text.
  final GlobalKey<RawTooltipState>? tip;

  /// So much of the window always stays free around it, and so far below the pointer it is.
  static const _free = 4.0, _below = 20.0;

  Offset _place(TooltipPositionContext at) {
    final below = at.target.dy + _below;
    final isAbove = below + at.tooltipSize.height > at.overlaySize.height - _free;
    double within(double value, double size, double all) => value.clamp(_free, (all - size - _free).clamp(_free, double.infinity)).toDouble();
    return Offset(
      within(at.target.dx, at.tooltipSize.width, at.overlaySize.width),
      within(isAbove ? at.target.dy - at.tooltipSize.height - _free : below, at.tooltipSize.height, at.overlaySize.height),
    );
  }

  @override
  Widget build(BuildContext context) => RawTooltip(
    key: tip,
    semanticsTooltip: null, hoverDelay: const Duration(milliseconds: 500), dismissDelay: Duration.zero, ignorePointer: true, positionDelegate: _place,
    tooltipBuilder: (context, animation) {
      final look = Look.of(context), colours = look.colours;
      return FadeTransition(
        opacity: animation,
        child: Container(
          constraints: const BoxConstraints(maxWidth: 360), padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
          decoration: BoxDecoration(color: colours.tip, border: Border.all(color: colours.edge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundItem)),
          // It can be about words that are marked, and is none of them.
          child: SelectionContainer.disabled(child: Text(words, style: look.words(size: Fonts.small, line: Fonts.lineSmall))),
        ),
      );
    },
    child: child,
  );
}
