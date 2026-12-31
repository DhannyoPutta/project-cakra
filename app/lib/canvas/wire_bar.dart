// The small bar at a wire that was clicked: which colour it has, and how it goes away.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/hint.dart';
import '../parts/press.dart' show RingPainter;

/// What a wire is called that has none.
const _usual = 'As usual';

String _nameOf(String colour) => '${colour[0].toUpperCase()}${colour.substring(1)}';

class WireBar extends StatelessWidget {
  const WireBar({super.key, required this.colour, required this.onPick, required this.onCut});

  /// One of `Colours.wires`, or nothing for a wire as usual.
  final String? colour;
  final ValueChanged<String?> onPick;

  /// Without it, the wire has to stay.
  final VoidCallback? onCut;

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours, all = [null, ...colours.wires.keys], names = [for (final one in all) one == null ? _usual : _nameOf(one)];
    final at = all.indexOf(colour);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
      decoration: BoxDecoration(
        color: colours.card, border: Border.all(color: colours.edge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundPanel),
        boxShadow: [BoxShadow(color: colours.shadow, offset: const Offset(0, 6), blurRadius: 18)],
      ),
      child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
        OneBy(
          words: 'Colour of the wire', at: at, names: names, onPick: (i) => onPick(all[i]),
          builder: (context, isFocused, one) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
            for (final (i, name) in names.indexed)
              Hint(words: name, child: one(i, (isOver) => _Dot(colour: colours.wires[all[i]], isOn: i == at, isOver: isOver, isFocused: isFocused && i == at))),
          ]),
        ),
        if (onCut case final onCut?) ...[
          SizedBox(width: Shapes.line, height: Fonts.lineSmall, child: ColoredBox(color: colours.edge)),
          Button('Remove wire', isLow: true, onPress: onCut),
        ],
      ]),
    );
  }
}

class _Dot extends StatelessWidget {
  const _Dot({required this.colour, required this.isOn, required this.isOver, required this.isFocused});

  /// Without one, it is only a ring.
  final Color? colour;
  final bool isOn, isOver, isFocused;

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours;
    return CustomPaint(
      foregroundPainter: isFocused ? RingPainter(colours.main, round: Shapes.roundButton) : null,
      child: Container(
        width: Heights.low, height: Heights.low, alignment: Alignment.center,
        decoration: BoxDecoration(
          color: isOver ? colours.hover : null, borderRadius: BorderRadius.circular(Shapes.roundButton),
          border: isOn ? Border.all(color: colours.text, width: Shapes.lineChosen) : null,
        ),
        child: SizedBox.square(dimension: 16, child: DecoratedBox(decoration: BoxDecoration(
          color: colour, shape: BoxShape.circle, border: colour == null ? Border.all(color: colours.wire, width: Shapes.lineChosen) : null,
        ))),
      ),
    );
  }
}
