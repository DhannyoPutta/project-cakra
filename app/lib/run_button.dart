// At the right of the top row: what the last run came to, whether light SQL runs by itself, and the
// button that runs everything that is out of date and stops it.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'parts/button.dart';
import 'parts/choice.dart';
import 'runs.dart';
import 'state.dart';

class RunButton extends StatefulWidget {
  const RunButton({super.key, required this.state, required this.runs, this.isShort = false});
  final Project state;
  final Runs runs;

  /// There is no room for words about the last run.
  final bool isShort;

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
    final RunButton(:state, :runs, :isShort) = widget;
    final (:words, :isOff) = runAllWords(state);
    final seen = runs.seen, run = state.run;
    final isWorking = state.isRunningElsewhere || (run != null && !run.isLight);
    return Row(mainAxisSize: MainAxisSize.min, children: [
      if (runs.words.isNotEmpty && !runs.isLongAbout(state, isShort: isShort)) Semantics(
        liveRegion: true, label: runs.words, excludeSemantics: true, child: isShort ? const SizedBox() : _Came(state: state, runs: runs),
      ),
      Switch(
        'Auto-run', about: 'Auto-run: run light SQL by itself after each change', hint: 'Runs light SQL by itself after each change',
        isOn: state.light.isOn, onTurn: runs.turnLight,
      ),
      const SizedBox(width: Gaps.l),
      Buttons(children: [
        // Not where the other one is, or a second click would stop what the first began. The keys are for the
        // keyboard: without them, it would go from one to the other.
        if (seen != null)
          Button(seen.isStopping ? 'Stopping' : 'Stop', key: const ValueKey('stop'), isOff: seen.isStopping, onPress: () {
            // This button goes away, and whoever uses the keyboard should not get lost.
            _main.requestFocus();
            runs.stop();
          }),
        Button(
          words, key: const ValueKey('run'), focus: _main, kind: 'main', sign: isOff ? null : Signs.play, isSolid: true, isOff: isOff || runs.isSending, isWorking: isWorking,
          onPress: runs.start,
        ),
      ]),
    ]);
  });
}

/// What the last run came to, or what goes on now.
class _Came extends StatelessWidget {
  const _Came({required this.state, required this.runs});
  final Project state;
  final Runs runs;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), last = runs.seen == null && runs.said == null ? state.lastRun : null;
    return Padding(padding: const EdgeInsets.only(right: Gaps.l), child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
      if (last != null && !last.wasStopped) Shape(last.isGood ? Signs.tick : Signs.close, colour: last.isGood ? look.colours.light : look.colours.extreme),
      Text(runs.words, softWrap: false, style: look.words(size: Fonts.point, line: Fonts.line, colour: look.colours.soft)),
    ]));
  }
}
