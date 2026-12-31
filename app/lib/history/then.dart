// Parts of the app that show the project as it was in an earlier run. Only to look at.

import 'package:flutter/widgets.dart' hide View;

import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/fit_grid.dart';
import '../parts/list.dart';
import '../pieces.dart';
import '../views/acts.dart';
import '../views/view_panel.dart';
import '../views/views.dart' show Shown, View, savesAs;
import 'history.dart';

/// Its parts ask the core for what they were in that run.
class InThen extends StatelessWidget {
  const InThen({super.key, required this.state, required this.child});
  final Then state;
  final Widget child;

  @override
  Widget build(BuildContext context) => Here(server: Here.of(context).asOf(state.past.id), child: child);
}

/// The views as they were, with the results of that run.
class ViewsThen extends StatefulWidget {
  const ViewsThen({super.key, required this.state, required this.cardOf});
  final Then state;
  final CardOf cardOf;

  @override
  State<ViewsThen> createState() => _ViewsThenState();
}

class _ViewsThenState extends State<ViewsThen> {
  String? _picked;

  @override
  Widget build(BuildContext context) {
    final state = widget.state, look = Look.of(context), views = [for (final view in state.views) View(view)];
    final shown = views.where((view) => view.name == _picked).firstOrNull ?? views.firstOrNull;
    if (shown == null) return Text('There was no view in this run.', style: look.words(colour: look.colours.soft));
    final cards = shown.cards, name = shown.name;
    final title = look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong);
    return InThen(state: state, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      if (views.length > 1)
        Align(alignment: Alignment.centerLeft, child: PickList(
          words: 'View', value: name,
          all: [for (final view in views) Choice(view.name, words: view.title ?? view.name)], onPick: (name) => setState(() => _picked = name),
        ))
      else
        Semantics(header: true, child: Text.rich(apartSpan(shown.title ?? name), style: look.words(line: Fonts.line, weight: Fonts.strong))),
      if (shown.mistake case final mistake?) WrongInView(mistake),
      FitGrid(least: 280, gap: Gaps.m, children: [
        for (final (at, card) in cards.indexed) _card(card, key: ValueKey((name, at)), about: card.title ?? 'Card ${at + 1}', title: title),
      ]),
    ]));
  }

  Widget _card(Shown card, {required Key key, required String about, required TextStyle title}) {
    if (card.mistake case final mistake?) {
      return ViewPanel(key: key, about: about, children: [
        if (card.title case final words?) Text.rich(apartSpan(words), style: title),
        WrongInView(mistake),
      ]);
    }
    return Acts(
      key: key, name: about, about: '', onDelete: null, saves: savesAs(card), what: ('then', widget.state.past.id, key),
      builder: (context, now, more, _) => RepaintBoundary(key: now.around, child: ViewPanel(about: about, children: [
        widget.cardOf(context, card, state: widget.state, coming: const {}, signs: (card: now, more: more)),
      ])),
    );
  }
}
