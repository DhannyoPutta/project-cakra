// How the code or the story of a step stands with its file: that it could not be saved, that the
// file has something else now, and which version was kept.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/flow.dart';
import '../parts/marking.dart';
import '../parts/menu.dart';
import '../parts/message.dart';
import '../state.dart' show sentence;
import 'edits.dart';

/// Why it is not saved. Nothing if there is no trouble.
class NotSaved extends StatelessWidget {
  const NotSaved(this.standing, {super.key});
  final Standing standing;

  @override
  Widget build(BuildContext context) =>
      standing.why?.isNotEmpty ?? false ? Message(kind: 'note', isSaid: true, child: Named('Not saved. ${sentence(standing.why!)}')) : const SizedBox.shrink();
}

/// After the user chose a version, until somebody types again.
class KeptWords extends StatelessWidget {
  const KeptWords(this.edit, {super.key});
  final Edit edit;

  @override
  Widget build(BuildContext context) => switch (edit.kept) {
    null => const SizedBox.shrink(),
    (:final which, other: _) => Message(
      kind: 'news', acts: [Button('Take the other one instead', isLow: true, onPress: edit.takeOther)],
      child: Text('Kept the version from the ${which == 'mine' ? 'board' : 'file'}.'),
    ),
  };
}

/// Gives a text with these lines marked, counted from 0.
typedef ShowVersion = Widget Function(BuildContext context, String text, Set<int> marked);

/// The file was changed in two places. `show` can give the colours of its language.
class WhichVersion extends StatefulWidget {
  const WhichVersion({super.key, required this.edit, required this.file, required this.theirs, this.show});
  final Edit edit;
  final String file, theirs;
  final ShowVersion? show;

  @override
  State<WhichVersion> createState() => _WhichVersionState();
}

class _WhichVersionState extends State<WhichVersion> {
  late var _differing = differingLines(widget.edit.text, widget.theirs);
  late var _mine = widget.edit.text;

  @override
  void didUpdateWidget(WhichVersion old) {
    super.didUpdateWidget(old);
    if (old.theirs == widget.theirs && widget.edit.text == _mine) return;
    _mine = widget.edit.text;
    _differing = differingLines(_mine, widget.theirs);
  }

  @override
  Widget build(BuildContext context) {
    final WhichVersion(:edit, :file, :theirs) = widget;
    final look = Look.of(context), soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft), show = widget.show ?? _lines;
    Widget version(String title, String text, Set<int> marked, String which) => Semantics(
      container: true, explicitChildNodes: true, label: title,
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        ExcludeSemantics(child: Text(title, style: soft)),
        const SizedBox(height: Gaps.xs),
        Container(
          width: double.infinity, constraints: const BoxConstraints(maxHeight: 240),
          foregroundDecoration: BoxDecoration(border: Border.all(color: look.colours.edge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundWell)),
          child: OwnScroll(child: show(context, text, marked)),
        ),
        const SizedBox(height: Gaps.m),
        Button('Keep this one', kind: which == 'mine' ? 'main' : 'plain', onPress: () => edit.keep(which)),
      ]),
    );
    return Padding(
      padding: const EdgeInsets.only(bottom: Gaps.m),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
        Message(kind: 'note', isSaid: true, child: Text.rich(TextSpan(children: [
          TextSpan(text: file, style: look.words(size: Fonts.calm, isCode: true)),
          const TextSpan(text: ' was also changed outside of the board. Which one should stay?'),
        ]))),
        InColumns(least: 280, gap: Gaps.l, children: [
          version('Here on the board', _mine, _differing.one, 'mine'), version('In the file', theirs, _differing.two, 'theirs'),
        ]),
        Text('You can still take the other one afterwards.', style: soft),
      ]),
    );
  }

  static Widget _lines(BuildContext context, String text, Set<int> marked) {
    final look = Look.of(context), style = look.words(size: Fonts.point, line: Fonts.line, isCode: true);
    // Whoever copies a part of one version wants nothing of the other.
    return OwnHands(child: Marking(child: Padding(
      padding: const EdgeInsets.symmetric(vertical: Gaps.xs),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        for (final (i, line) in text.split('\n').indexed)
          Container(
            color: marked.contains(i) ? look.colours.differs : null, padding: const EdgeInsets.symmetric(horizontal: Gaps.s),
            child: Text(line, style: style),
          ),
      ]),
    )));
  }
}
