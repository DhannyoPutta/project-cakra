// The question before a tab closes: a file that somebody typed in was also changed outside of the
// app, so only one of the two versions can stay.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../code/edits.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../names.dart';
import '../parts/button.dart';
import '../parts/message.dart';
import '../parts/question.dart';
import '../state.dart';

/// What waits for an answer. `tab` is `Code` or `Story`.
typedef Undecided = ({String step, String tab, Edit edit});

class Closing extends StatefulWidget {
  const Closing({super.key, required this.open, required this.onKept, required this.onCompare, required this.onStay});
  final Undecided open;

  /// After one of the versions was kept.
  final VoidCallback onKept;
  final VoidCallback onCompare, onStay;

  @override
  State<Closing> createState() => _ClosingState();
}

class _ClosingState extends State<Closing> {
  bool _isSending = false;
  Edit get _edit => widget.open.edit;

  @override
  void initState() {
    super.initState();
    _edit.addListener(_hear);
  }

  @override
  void dispose() {
    _edit.removeListener(_hear);
    super.dispose();
  }

  void _hear() {
    // Whoever answers below, where both versions are, does not mean that the tab should close.
    if (!_isSending && _edit.standing.is_ != 'changed') return widget.onStay();
    setState(() {});
  }

  Future<void> _keep(String which) async {
    setState(() => _isSending = true);
    await _edit.keep(which);
    if (!mounted) return;
    setState(() => _isSending = false);
    if (_edit.standing.is_ != 'changed') widget.onKept();
  }

  @override
  Widget build(BuildContext context) {
    final why = _edit.standing.why;
    return Question(
      about: 'A question before this tab closes', onLeave: widget.onStay,
      titled: Named('Before this tab closes: which version of ${coded(_edit.last?.file ?? widget.open.step)} should stay?'),
      acts: [
        Button('Keep mine and close', kind: 'main', isOff: _isSending, onPress: () => unawaited(_keep('mine'))),
        Button('Keep the one in the file and close', isOff: _isSending, onPress: () => unawaited(_keep('theirs'))),
        Button('Compare them', onPress: widget.onCompare),
        Button('Do not close', onPress: widget.onStay),
      ],
      children: [
        Text(
          'You typed in it here, and it was also changed outside of the board. The other version goes into the history.',
          style: TextStyle(color: Look.of(context).colours.soft),
        ),
        if (why != null) Padding(padding: const EdgeInsets.only(top: Gaps.s), child: Message(kind: 'note', isSaid: true, child: Named('Not saved. ${sentence(why)}'))),
      ],
    );
  }
}
