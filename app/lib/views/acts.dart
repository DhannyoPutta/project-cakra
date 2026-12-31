// What one can do with a card, behind three dots, so that it does not stand in the way of what is
// on it.

import 'package:flutter/widgets.dart';

import '../giving/give_buttons.dart';
import '../giving/give_menu.dart';
import '../giving/of_card.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/menu.dart';
import '../parts/saving/passing.dart';
import '../parts/saving/save.dart';
import 'card_parts.dart';

/// Gives the dots with their menu to `builder`, and what stands below the card after a choice. Around
/// what belongs into a picture of the card, `builder` puts a `RepaintBoundary` with `card.around`.
class Acts extends StatefulWidget {
  const Acts({
    super.key, required this.name, required this.about, required this.onDelete, required this.builder, this.onChange, this.saves, this.onSave, this.what,
    this.isSending = false,
  });

  /// Which card it is, as in "More about the card Next week".
  final String name;

  /// What is on the card. If that is something else, a question about it goes away.
  final String about;

  /// Without it, the card can only be deleted, and without the second, nobody can change anything here.
  final VoidCallback? onChange, onDelete;

  /// What a file with its chart is called. Without it, there is no chart to save.
  final String? saves;

  /// Saves the card in one of `saveWays`. Gives why that was not possible, or nothing.
  final Future<String?> Function(CardNow card, String way)? onSave;

  /// Tells the card from others, where it is large enough for signs that copy and save its chart. Those are
  /// always there, and the rest is in the menu.
  final Object? what;
  final bool isSending;
  final Widget Function(BuildContext context, CardNow card, Widget? more, Widget? below) builder;

  @override
  State<Acts> createState() => _ActsState();
}

/// `is_` is `menu`, `delete`, or `problem` with why.
typedef _Open = ({String is_, String about, String? why});

class _ActsState extends State<Acts> {
  final _dots = FocusNode(), _card = CardNow();
  _Open? _asked;

  void _ask(String? is_, [String? why]) {
    if (mounted) setState(() => _asked = is_ == null ? null : (is_: is_, about: widget.about, why: why));
  }

  Future<void> _save(String way) async {
    final about = widget.about, why = await widget.onSave!(_card, way);
    if (why != null && about == widget.about) _ask('problem', why);
  }

  @override
  void dispose() {
    _dots.dispose();
    _card.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final Acts(:name, :about, :onChange, :onDelete, :saves, :what, :isSending) = widget;
    final open = _asked?.about == about ? _asked : null, isMenu = open?.is_ == 'menu', look = Look.of(context);
    _card.paper = look.colours.card;
    final give = saves == null ? null : giveCard(_card, what: what ?? (name, about), title: saves, about: name), hasSigns = give != null && what != null;
    final dots = onDelete == null ? null : Menu(
      words: 'More about $name', opener: _dots, isOpen: isMenu, onClose: () => _ask(null),
      items: [
        if (onChange != null) Act('Change', onPick: onChange),
        if (saves != null && widget.onSave != null) for (final (:does, :words) in saveWays) Act(words, onPick: () => _save(does)),
        Act('Delete', onPick: () => _ask('delete')),
      ],
      child: SignButton(words: 'More about $name', sign: Signs.more, isLow: true, isOpen: isMenu, focus: _dots, onPress: () => _ask(isMenu ? null : 'menu')),
    );
    final more = !hasSigns && dots == null ? null : Passing(
      child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [if (hasSigns) GiveButtons(give), ?dots]),
    );
    final below = switch (open?.is_) {
      'problem' => Semantics(liveRegion: true, child: Text(open!.why!, style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.note))),
      'delete' => Buttons(children: [
        Text('Delete this card?', style: look.words(size: Fonts.calm, line: Fonts.line)),
        Button('Delete', kind: 'main', isLow: true, isFirst: true, isOff: isSending, onPress: () {
          _ask(null);
          onDelete!();
        }),
        Button('Keep it', isLow: true, onPress: () => _ask(null)),
      ]),
      _ => null,
    };
    return Taking(isTaken: _card.isTaken, child: GiveMenu(give: give, child: Builder(builder: (context) => widget.builder(context, _card, more, below))));
  }
}
