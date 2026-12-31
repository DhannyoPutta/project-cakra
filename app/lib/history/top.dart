// While the board shows an earlier run: the line at the top that says so, and the question before
// the project becomes like that again.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/marking.dart';
import '../parts/panel.dart';
import '../parts/question.dart';
import 'history.dart';
import 'looking.dart';

/// Only while `history.then` is something.
class PastLine extends StatelessWidget {
  const PastLine({super.key, required this.history, required this.onCompare, this.onLeave});
  final History history;

  /// Shows the tab with the history. The two that are compared are chosen already.
  final VoidCallback onCompare;

  /// Gives the keyboard to the canvas, because the button that leaves the run goes away.
  final VoidCallback? onLeave;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: history, builder: (context, _) {
    final then = history.then, look = Look.of(context);
    if (then == null) return const SizedBox();
    final past = then.past, calm = look.words(size: Fonts.calm);
    return Semantics(
      container: true, explicitChildNodes: true, label: 'An earlier run',
      child: Panel(child: Marking(child: SizedBox(width: double.infinity, child: Wrap(
        spacing: Gaps.l, runSpacing: Gaps.s, alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Semantics(liveRegion: true, child: Text.rich(TextSpan(style: calm, children: [
            TextSpan(text: 'You are looking at ${whenOf(past.at).whole}.', style: TextStyle(color: look.colours.note)),
            TextSpan(text: ' Nothing here can change.', style: TextStyle(color: look.colours.soft)),
          ]))),
          DefaultTextStyle(style: calm, child: Buttons(children: [
            Button('Compare with now', onPress: () {
              history.compare((one: past.id, other: null));
              onCompare();
            }),
            Button('Bring it back', isOff: history.isSending, onPress: history.ask),
            Button('Back to now', kind: 'main', onPress: () {
              onLeave?.call();
              history.leave();
            }),
          ])),
        ],
      )))),
    );
  });
}

/// In place of the largest area, as the question before a run. Only while `history.asked` is
/// something.
class AskBack extends StatelessWidget {
  const AskBack({super.key, required this.history, this.onNowhere});
  final History history;

  /// As in `Question`.
  final VoidCallback? onNowhere;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: history, builder: (context, _) {
    final back = history.asked;
    if (back == null) return const SizedBox();
    final isEmpty = back.isEmpty, words = backWords(back), look = Look.of(context);
    return Question(
      about: 'Bring back an earlier run', title: 'Bring back the project of ${whenOf(back.run.at).whole}?', isLong: true, what: back.id,
      onLeave: history.close, onNowhere: onNowhere,
      acts: [
        Ready(key: ValueKey(back.id), what: back.id, builder: (context, isReady) => Buttons(children: [
          if (!isEmpty) Button('Bring it back', kind: 'main', isOff: history.isSending || !isReady, onPress: () => history.bringBack(back.id)),
          Button(isEmpty ? 'Close' : 'Cancel', onPress: history.close),
        ])),
      ],
      children: [Padding(padding: const EdgeInsets.only(right: Gaps.m), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.m,
        children: [
        for (final line in words) Text.rich(namedSpan(line, size: Fonts.point)),
        if (!isEmpty) Text('Your version of now is kept in the history.', style: TextStyle(color: look.colours.soft)),
      ]))],
    );
  });
}
