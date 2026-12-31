// The question before the window closes while something still runs, because the core ends with it.

import 'package:flutter/widgets.dart';

import '../look/wear.dart';
import '../named.dart';
import '../names.dart';
import '../parts/button.dart';
import '../parts/question.dart';

class LeavingRun extends StatelessWidget {
  const LeavingRun({super.key, required this.running, required this.busy, required this.onClose, required this.onStay});

  /// What runs, by its project, and the projects in whose terminal a program does.
  final List<String> running, busy;
  final VoidCallback onClose, onStay;

  Set<String> get _all => {...running, ...busy};

  ({String title, String more, String close}) get _words => switch ((running.length, busy.length)) {
    (1, 0) => (
      title: '${listed(running)} is still running', close: 'Stop the run and close',
      more: 'The run stops if Cakrawala closes now. Steps that are done stay done, and the rest runs when you start it again.',
    ),
    (_, 0) => (
      title: '${listed(running)} are still running', close: 'Stop the runs and close',
      more: 'The runs stop if Cakrawala closes now. Steps that are done stay done, and the rest runs when you start it again.',
    ),
    (0, 1) => (
      title: 'A program still runs in the terminal of ${listed(busy)}', close: 'Stop it and close',
      more: 'It stops if Cakrawala closes now, and what it has not saved is lost.',
    ),
    (0, _) => (
      title: 'Programs still run in the terminals of ${listed(busy)}', close: 'Stop them and close',
      more: 'They stop if Cakrawala closes now, and what they have not saved is lost.',
    ),
    _ => (
      title: '${listed(_all)} ${_all.length == 1 ? 'is' : 'are'} still running', close: 'Stop all and close',
      more: 'What runs there stops if Cakrawala closes now, also in the terminal. Steps that are done stay done, but what a program has not saved is lost.',
    ),
  };

  @override
  Widget build(BuildContext context) {
    final (:title, :more, :close) = _words;
    return Question(
      about: 'A question before Cakrawala closes', onLeave: onStay, titled: Named(title),
      acts: [Button('Keep it open', kind: 'main', onPress: onStay), Button(close, onPress: onClose)],
      children: [Named(more, style: TextStyle(color: Look.of(context).colours.soft))],
    );
  }
}
