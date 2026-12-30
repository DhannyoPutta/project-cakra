// Words from a project that have a meaning each, such as the parts of a command. All of them are
// plain text.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'state.dart';

/// Letters that go from right to left. Signs that nobody can see are none of them: the core writes
/// those out (`visible` in `crates/engine/src/approval.rs`).
final _toLeft = RegExp('[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff\u{10800}-\u{10fff}\u{1e800}-\u{1efff}]', unicode: true);

/// The same text, so that letters from right to left stay within it, and change no word beside it.
String apart(String text) => _toLeft.hasMatch(text) ? '\u2066$text\u2069' : text;

/// As a part of a longer text. A screen reader gets it without the signs around it.
TextSpan apartSpan(String text, [TextStyle? style]) {
  final shown = apart(text);
  return TextSpan(text: shown, style: style, semanticsLabel: shown == text ? null : text);
}

/// The look of a piece. Names are code only where `hasNames`.
TextStyle? _styleOf(String kind, Look look, {required bool hasNames}) => switch (kind) {
  'command' => TextStyle(color: look.colours.command, fontWeight: Fonts.strong),
  'option' => TextStyle(color: look.colours.option),
  'notice' => TextStyle(color: look.colours.note),
  'soft' => TextStyle(color: look.colours.soft),
  'name' when hasNames => look.words(size: Fonts.point, isCode: true),
  _ => null,
};

List<InlineSpan> pieceSpans(List<Piece> pieces, Look look, {String between = '', bool hasNames = false}) => [
  for (final (i, piece) in pieces.indexed) ...[
    if (i > 0 && between.isNotEmpty) TextSpan(text: between),
    apartSpan(piece.text, _styleOf(piece.is_, look, hasNames: hasNames)),
  ],
];

/// A line of them. `style` is that of the pieces without a meaning.
class Pieces extends StatelessWidget {
  const Pieces(this.pieces, {super.key, this.between = '', this.style});
  final List<Piece> pieces;
  final String between;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) => Text.rich(TextSpan(style: style, children: pieceSpans(pieces, Look.of(context), between: between)));
}
