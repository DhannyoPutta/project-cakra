// How a page of settings or findings is divided: boxes with a title, and lines with a name on
// the left.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';

class Box extends StatelessWidget {
  const Box({super.key, required this.children, this.title, this.titled, this.about, this.isStatus = false, this.isOff = false});
  final String? title;

  /// Instead of `title`, if it is more than words.
  final Widget? titled;

  /// For screen readers, what it is about.
  final String? about;

  /// A screen reader says what changes in it.
  final bool isStatus;

  /// What it says does not count now. Its first line is what turns it on again.
  final bool isOff;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), title = titled ?? (this.title == null ? null : Text(this.title!));
    final all = [
      if (title != null) Semantics(header: true, child: DefaultTextStyle(style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong),
        child: title)),
      ...children,
    ];
    return Semantics(
      container: about != null || isStatus, explicitChildNodes: about != null, label: about, liveRegion: isStatus ? true : null,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m),
        decoration: BoxDecoration(color: look.colours.card, borderRadius: BorderRadius.circular(Shapes.roundPanel)),
        child: DefaultTextStyle(
          style: look.words(size: Fonts.calm, line: Fonts.line),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s,
            children: [for (final (i, one) in all.indexed) isOff && i > 0 ? Opacity(opacity: 0.55, child: one) : one],
          ),
        ),
      ),
    );
  }
}

/// The `Row` of the page: fields and words that belong to one name. All names have the same width,
/// so what belongs to them begins at one edge.
class NamedRow extends StatelessWidget {
  const NamedRow({super.key, required this.words, required this.children});
  final String words;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), style = look.words(size: Fonts.calm, line: Fonts.line);
    return Semantics(
      container: true, explicitChildNodes: true, label: words.isEmpty ? null : words,
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        ExcludeSemantics(child: SizedBox(width: 84, child: Text(words, style: look.words(size: Fonts.calm, line: Heights.row, colour: look.colours.soft)))),
        Expanded(child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: Heights.row),
          // One line of it is in the middle of that height.
          child: Align(alignment: Alignment.centerLeft, heightFactor: 1, child: DefaultTextStyle(
            style: style, child: Wrap(spacing: Gaps.l, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: children),
          )),
        )),
      ]),
    );
  }
}
