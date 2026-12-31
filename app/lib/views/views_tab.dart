// The tab with the views: pages of cards that explain the results of the project. Everything on
// them comes from the files in `views/`, and what somebody does here is written there.

import 'dart:convert';

import 'package:flutter/widgets.dart' hide Column, View;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/field.dart';
import '../parts/flow.dart';
import '../parts/list.dart';
import '../parts/sends.dart';
import '../state.dart';
import 'acts.dart';
import 'card_form.dart';
import 'card_parts.dart';
import 'view_card.dart';
import 'viewing.dart';
import 'views.dart';

String _titleOf(View view) => view.title ?? view.name;

/// Is as high as what is on it. Whoever shows it scrolls it.
class Views extends StatefulWidget {
  const Views({super.key, required this.viewing, required this.state, required this.chosen, required this.parts});
  final Viewing viewing;
  final Project state;

  /// The step that is chosen on the board. A new chart begins with it.
  final String? chosen;
  final CardParts parts;

  @override
  State<Views> createState() => _ViewsState();
}

class _ViewsState extends State<Views> {
  bool _isNew = false;

  void _setNew(bool isNew) => mounted ? setState(() => _isNew = isNew) : null;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: widget.viewing, builder: (context, _) {
    final look = Look.of(context), words = look.words(size: Fonts.calm, line: Fonts.line);
    return DefaultTextStyle(style: words, child: _page(words.copyWith(color: look.colours.soft)));
  });

  Widget _page(TextStyle soft) {
    final Views(:viewing, :state, :chosen, :parts) = widget;
    final shown = viewing.shown, draft = viewing.draft;
    Widget below(List<Widget> children) =>
        widgets.Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: children);
    final newView = _NewView(viewing: viewing, onDone: () => _setNew(false));
    if (shown == null) {
      return below([
        Text('A view is a page that explains your results, with charts, large values and a few words.', style: soft),
        _isNew ? newView : Button('+ New view', kind: 'text', onPress: () => _setNew(true)),
      ]);
    }
    if (draft != null) {
      final form = (
        shows: draft.shows, isNew: draft.at == null, isSending: viewing.isSending, write: viewing.write, save: () => viewing.save(shown), drop: viewing.drop,
      );
      return CardForm(form: form, state: state, chosen: chosen, parts: parts);
    }
    final mistake = shown.mistake, cards = shown.cards, look = Look.of(context);
    return below([
      Wrap(spacing: Gaps.l, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
        if (viewing.views.length > 1)
          PickList(
            words: 'View', value: shown.name, all: [for (final view in viewing.views) Choice(view.name, words: _titleOf(view))], onPick: viewing.pick,
          )
        else
          Semantics(header: true, child: Text(_titleOf(shown), style: look.words(line: Fonts.line, weight: FontWeight.w700))),
        if (_isNew) newView
        else ...[
          if (mistake == null) Button('+ Card', kind: 'text', onPress: () => viewing.begin(shown, null)),
          Button('+ View', kind: 'text', onPress: () => _setNew(true)),
          if (mistake == null && cards.isEmpty)
            Button('Delete this view', kind: 'text', isOff: viewing.isSending, onPress: () => viewing.deleteView(shown)),
        ],
      ]),
      if (mistake != null) CardGround(isWrong: true, child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
        WrongWords.of(mistake), SoftWords('Correct it in `views/${shown.name}.toml`. It shows here as soon as the file is saved.'),
      ]))
      else if (cards.isEmpty) Text('This view is empty. Press + Card to put something on it.', style: soft),
      if (cards.isNotEmpty) InColumns(least: 280, most: CardGround.widest, gap: Gaps.m, children: [
        for (final (at, card) in cards.indexed)
          _One(key: ValueKey('${shown.name} $at'), card: card, at: at, view: shown, viewing: viewing, state: state, parts: parts),
      ]),
    ]);
  }
}

class _One extends StatelessWidget {
  const _One({super.key, required this.card, required this.at, required this.view, required this.viewing, required this.state, required this.parts});
  final Shown card;
  final int at;
  final View view;
  final Viewing viewing;
  final Project state;
  final CardParts parts;

  @override
  Widget build(BuildContext context) {
    final mistake = card.mistake, title = card.title, saves = mistake == null ? savesAs(card) : null;
    return Acts(
      name: title != null && title.isNotEmpty ? 'the card $title' : 'card ${at + 1}',
      // If somebody else changes the file, another card can stand here.
      about: jsonEncode(showsOf(card)),
      onChange: mistake == null ? () => viewing.begin(view, at) : null, onDelete: () => viewing.deleteCard(view, at), isSending: viewing.isSending,
      saves: saves, onSave: (card, way) => parts.give(card, title: saves!, way: way), what: ('view', view.name, at),
      builder: (context, now, more, below) => RepaintBoundary(key: now.around, child: CardGround(
        isWrong: mistake != null, label: title ?? 'Card ${at + 1}',
        child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
          if (mistake != null) ...[TitleLine(title, more: more), WrongWords.of(mistake), const SoftWords('Nothing else is affected. The other cards stay.')]
          else ViewCard(shows: card, state: state, parts: parts, card: now, more: more),
          ?below,
        ]),
      )),
    );
  }
}

class _NewView extends StatefulWidget {
  const _NewView({required this.viewing, required this.onDone});
  final Viewing viewing;
  final VoidCallback onDone;

  @override
  State<_NewView> createState() => _NewViewState();
}

class _NewViewState extends State<_NewView> {
  String _title = '';
  String? _why;

  Future<void> _send() async {
    if (_title.trim().isEmpty || widget.viewing.isSending) return;
    final why = await widget.viewing.addView(_title);
    why == null ? widget.onDone() : mounted ? setState(() => _why = why) : null;
  }

  @override
  Widget build(BuildContext context) => Sends(
    onSend: _send, onEscape: widget.onDone,
    child: Wrap(spacing: Gaps.m, runSpacing: Gaps.s, children: [
      TextField(
        words: 'Title of the view', hint: 'Title of the view', value: _title, isFirst: true, wrong: _why == null ? null : sentence(_why!),
        onType: (title) => setState(() => _title = title),
      ),
      Button('Add view', kind: 'main', isOff: _title.trim().isEmpty || widget.viewing.isSending, onPress: _send),
      Button('Cancel', kind: 'text', onPress: widget.onDone),
    ]),
  );
}
