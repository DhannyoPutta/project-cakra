// What is wrong in the project file, above the cards.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'named.dart';
import 'names.dart';
import 'parts/marking.dart';
import 'parts/panel.dart';
import 'state.dart';

class Mistakes extends StatelessWidget {
  const Mistakes({super.key, required this.mistakes, required this.hasCards, required this.hasTerminal, this.isUnderTab = false});
  final List<Mistake> mistakes;

  /// Whether the cards show the project as it was before.
  final bool hasCards;
  final bool hasTerminal, isUnderTab;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), isOne = {for (final one in mistakes) one.file}.length == 1;
    return Semantics(container: true, explicitChildNodes: true, child: Panel(isUnderTab: isUnderTab, child: Marking(child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        Semantics(header: true, child: Text(
          'The project has ${mistakes.length == 1 ? 'a mistake' : 'mistakes'}', style: look.words(size: Fonts.title, weight: FontWeight.w700, colour: look.colours.extreme),
        )),
        const SizedBox(height: Gaps.s),
        // Many of them must not push away what is below.
        Flexible(child: SingleChildScrollView(child: InLines(child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          for (final mistake in mistakes)
            Text.rich(TextSpan(children: [
              if (placeOf(mistake) case final place?) TextSpan(text: '$place ', style: look.words(isCode: true)),
              namedSpan(sentence(onBoard(mistake.message))),
            ])),
        ])))),
        const SizedBox(height: Gaps.s),
        Text(
          hasCards ? 'The cards show the project as it was before.'
              : 'Repair the ${isOne ? 'file' : 'files'} in your editor${hasTerminal ? ' or in the Terminal below' : ''}. '
                'The cards appear as soon as ${isOne ? 'it is' : 'they are'} right.',
          style: look.words(colour: look.colours.soft),
        ),
      ],
    ))));
  }
}
