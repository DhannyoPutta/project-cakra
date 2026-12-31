// The question before the window closes while something still runs, because the core ends with it.

import 'package:flutter/widgets.dart';

import '../look/wear.dart';
import '../named.dart';
import '../names.dart';
import '../parts/button.dart';
import '../parts/question.dart';

class LeavingRun extends StatelessWidget {
  const LeavingRun({super.key, required this.running, required this.onClose, required this.onStay});

  /// What runs, by its project.
  final List<String> running;
  final VoidCallback onClose, onStay;

  @override
  Widget build(BuildContext context) {
    final isOne = running.length == 1;
    return Question(
      about: 'A question before Cakrawala closes', onLeave: onStay, titled: Named('${listed(running)} ${isOne ? 'is' : 'are'} still running'),
      acts: [
        Button('Keep it open', kind: 'main', onPress: onStay),
        Button(isOne ? 'Stop the run and close' : 'Stop the runs and close', onPress: onClose),
      ],
      children: [
        Text(
          '${isOne ? 'The run stops' : 'The runs stop'} if Cakrawala closes now. Steps that are done stay done, and the rest runs when you start it again.',
          style: TextStyle(color: Look.of(context).colours.soft),
        ),
      ],
    );
  }
}
