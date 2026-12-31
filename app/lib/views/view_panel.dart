// The cards of a view that nobody can change here: those of an earlier run, and those before and
// after a proposal. What is on a card comes from outside.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../state.dart';
import 'card_parts.dart' show CardNow;
import 'views.dart' show Shown, WrongLine;

/// What is on a card, without the ground that it stands on. `coming` are the steps that a proposal
/// changes: what is not there or wrong now can be there after it. The results come from
/// `Here.of(context)`. With `signs`, one can copy and save its chart.
typedef CardOf = Widget Function(BuildContext context, Shown card, {required Project state, required Set<String> coming, ({CardNow card, Widget? more})? signs});

/// What is wrong in a view, and where in its file.
class WrongInView extends StatelessWidget {
  const WrongInView(this.wrong, {super.key});
  final WrongLine wrong;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), line = wrong.line, message = sentence(wrong.message);
    return Named(line == null || line == 0 ? large(message) : 'Line $line: $message',
        style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.extreme));
  }
}

/// The ground under a card, or under one side of two.
class ViewPanel extends StatelessWidget {
  const ViewPanel({super.key, required this.about, required this.children, this.isWell = false});

  /// For screen readers.
  final String about;

  /// It stands in a box already.
  final bool isWell;
  final List<Widget> children;

  /// A wider chart says no more.
  static const _most = 620.0;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    // As high as the one next to it, if somebody wants that.
    return LayoutBuilder(builder: (context, room) => Align(alignment: Alignment.topLeft, heightFactor: 1, child: ConstrainedBox(
      constraints: BoxConstraints(maxWidth: _most, minHeight: room.minHeight),
      child: Semantics(container: true, explicitChildNodes: true, label: about, child: Container(
        width: double.infinity, padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m),
        decoration: BoxDecoration(color: isWell ? colours.well : colours.card,
          borderRadius: BorderRadius.circular(isWell ? Shapes.roundWell : Shapes.roundPanel)),
        child: DefaultTextStyle(
          style: look.words(size: Fonts.calm, line: Fonts.line),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: children),
        ),
      )),
    )));
  }
}
