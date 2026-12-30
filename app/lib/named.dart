// A sentence of the program. What it has in `these` is a name, and looks like one.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'names.dart';

class Named extends StatelessWidget {
  const Named(this.text, {super.key, this.style, this.maxLines, this.align});
  final String text;
  final TextStyle? style;
  final int? maxLines;
  final TextAlign? align;

  @override
  Widget build(BuildContext context) => Text.rich(
    namedSpan(text), style: style, maxLines: maxLines, overflow: maxLines == null ? null : TextOverflow.ellipsis, textAlign: align,
  );
}

/// The same as a part of a longer text. `colour` and `size` are for the names.
TextSpan namedSpan(String text, {Color? colour, double? size}) {
  final parts = text.split('`');
  return TextSpan(children: [
    for (final (i, part) in parts.indexed)
      // Without a second one, it is no name.
      i.isOdd && i < parts.length - 1
          ? TextSpan(text: uncoded(part), style: TextStyle(fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode, color: colour, fontSize: size))
          : TextSpan(text: i.isOdd ? '`$part' : part),
  ]);
}
