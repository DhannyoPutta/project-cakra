// At the top right: runs everything that is out of date, and stops it.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'parts/button.dart';
import 'parts/choice.dart';
import 'parts/hint.dart';
import 'runs.dart';
import 'state.dart';

class RunButton extends StatefulWidget {
  const RunButton({super.key, required this.state, required this.runs});
  final Project state;
  final Runs runs;

  @override
  State<RunButton> createState() => _RunButtonState();
}

class _RunButtonState extends State<RunButton> {
  final _main = FocusNode();

  @override
  void dispose() {
    _main.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: widget.runs, builder: (context, _) {
    final RunButton(:state, :runs) = widget;
    final seen = runs.seen, run = state.run, light = state.light, last = state.lastRun;
    final (:words, :isOff) = runAllWords(state);
    final look = Look.of(context), small = look.words(size: Fonts.point), note = small.copyWith(color: look.colours.note);
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 420),
      child: Column(crossAxisAlignment: CrossAxisAlignment.end, spacing: Gaps.s, children: [
        Buttons(children: [
          // Not where the other one is, or a second click would stop what the first began.
          if (seen != null)
            Button(seen.isStopping ? 'Stopping' : 'Stop', isOff: seen.isStopping, onPress: () {
              // This button goes away, and whoever uses the keyboard should not get lost.
              _main.requestFocus();
              runs.stop();
            }),
          Button(
            words, focus: _main, kind: 'main', isOff: isOff || runs.isSending, isWorking: state.isRunningElsewhere || (run != null && !run.isLight),
            onPress: runs.start,
          ),
        ]),
        Switch('Run light SQL automatically', isOn: light.isOn, onTurn: runs.turnLight),
        if (light.trouble case final trouble?)
          light.hint == null ? Text(trouble, style: note) : Hint(words: light.hint!, child: Text(trouble, style: note))
        else if (needsYes(state))
          Text('Paused: allow this project first.', style: note),
        Semantics(
          liveRegion: true,
          child: runs.words.isEmpty ? const SizedBox() : Text(runs.words, textAlign: TextAlign.right, style: small.copyWith(color: look.colours.soft)),
        ),
        if (run == null && last?.notice != null) Text(last!.notice!, textAlign: TextAlign.right, style: note),
      ]),
    );
  });
}
