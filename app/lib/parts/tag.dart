// Short words with an edge around them.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'button.dart';
import 'hint.dart';

/// What something is, such as O(n).
class Tag extends StatelessWidget {
  const Tag(this.words, {super.key});
  final String words;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Container(
      margin: const EdgeInsets.symmetric(horizontal: Gaps.xs), padding: const EdgeInsets.symmetric(horizontal: 6),
      decoration: BoxDecoration(color: colours.tag, border: Border.all(color: colours.tagEdge, width: Shapes.line),
        borderRadius: BorderRadius.circular(Shapes.roundTag)),
      child: Text(words, maxLines: 1, softWrap: false, style: look.words(size: Fonts.tag, line: 18, isCode: true)),
    );
  }
}

/// Something that somebody chose, and can take away again.
class Chip extends StatelessWidget {
  const Chip(this.words, {super.key, required this.remove, required this.onRemove});
  final String words;

  /// What the sign on it does, for screen readers and under the pointer.
  final String remove;
  final VoidCallback onRemove;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 340),
      child: Container(
        height: Heights.item, padding: const EdgeInsets.only(left: Gaps.s, right: 1),
        decoration: BoxDecoration(color: colours.target, border: Border.all(color: colours.main, width: Shapes.line),
          borderRadius: BorderRadius.circular(Shapes.roundButton)),
        child: Row(mainAxisSize: MainAxisSize.min, spacing: 2, children: [
          Flexible(child: Hint(words: words, child: Text(
            words, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.calm, line: Fonts.line),
          ))),
          SignButton(isLow: true, words: remove, sign: Signs.close, onPress: onRemove),
        ]),
      ),
    );
  }
}
