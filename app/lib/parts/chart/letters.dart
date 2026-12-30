// How wide words are in a chart. The layout asks only this one function, so that a test can give it
// a fixed answer, and the core one of its own.

import 'package:flutter/widgets.dart';

import '../../look/colours.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import 'paper.dart';

/// Numbers stand below each other, so each digit is as wide as the others.
const _digits = [FontFeature.tabularFigures()];

/// The letters of a chart. They have only one size.
TextStyle lettersIn(Color? colour, {bool isStrong = false}) => TextStyle(
  fontFamily: Fonts.text, fontFamilyFallback: Fonts.others, fontSize: Fonts.tag, fontWeight: isStrong ? Fonts.strong : Fonts.plain, color: colour, fontFeatures: _digits,
);

/// Words beside a chart. They are as large as those around the figure: calm on a card, also on the
/// canvas and in a story, and as large as the page without one. `line` counts only for them.
TextStyle wordsIn(BuildContext context, {double? size, FontWeight weight = Fonts.plain, Color? colour, double? line, TextDecoration? decoration, bool isNumber = false}) {
  final TextStyle(:fontSize, :height) = DefaultTextStyle.of(context).style;
  final around = fontSize ?? Fonts.size;
  // On a card, a line is as high for a larger word too.
  final own = line ?? (height == null || height == Fonts.height ? null : height * around);
  final style = Look.of(context).words(size: size ?? around, weight: weight, colour: colour, line: own, decoration: decoration);
  return isNumber ? style.copyWith(fontFeatures: _digits) : style;
}

final _known = <String, double>{};

double wideOf(String words) {
  if (_known[words] case final wide?) return wide;
  final painter = TextPainter(text: TextSpan(text: words, style: lettersIn(null)), textDirection: TextDirection.ltr, maxLines: 1)..layout();
  final wide = painter.width;
  painter.dispose();
  if (_known.length > 5000) _known.clear();
  return _known[words] = wide;
}

/// The same one for the same colours, because a chart is laid out again for another one.
Paper paperOf(Colours colours) => _papers[colours] ??= Paper(colours, wideOf: wideOf);
final _papers = Expando<Paper>();
