// What stands inside of a story and is no text: values, equations, charts and pictures.

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../core/here.dart';
import '../equations/equation.dart';
import '../giving/give_menu.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/hint.dart';
import '../state.dart';
import '../views/acts.dart';
import '../views/card_parts.dart';
import '../views/view_card.dart';
import '../views/views.dart';
import 'read.dart';

/// What one can do with a chart in the text.
typedef CardActs = ({void Function(CardInset inset, Shown card) onChange, ValueChanged<CardInset> onDelete});

/// An equation between words. Nothing if it cannot be drawn.
List<InlineSpan>? spansOfEquation(BuildContext context, EquationInset inset) =>
    wrongWith(inset.text, isBlock: false) == null ? equationSpans(inset.text, Look.of(context)) : null;

class InsetView extends StatelessWidget {
  const InsetView({super.key, required this.inset, required this.isBlock, required this.card, required this.state, required this.parts, required this.acts, required this.onText});
  final Inset inset;
  final bool isBlock;

  /// What the core says about the text of a card. Nothing until it did.
  final Shown? card;
  final Project state;
  final CardParts parts;

  /// Without these, the story can only be read.
  final CardActs? acts;

  /// A press on it is one on its text.
  final VoidCallback onText;

  @override
  Widget build(BuildContext context) => switch (inset) {
    ValueInset(:final name) => _Value(name: name, steps: state.steps ?? const []),
    EquationInset(:final text) => _Equation(text: text, isBlock: isBlock, onText: onText),
    PictureInset(:final words, :final address) => _Picture(words: words, address: address),
    final CardInset inset => Padding(
      padding: const EdgeInsets.symmetric(vertical: Gaps.xs), child: _OneCard(inset: inset, card: card, state: state, parts: parts, acts: acts, onText: onText),
    ),
  };
}

/// While somebody writes, the last card that could be read stays.
class _OneCard extends StatefulWidget {
  const _OneCard({required this.inset, required this.card, required this.state, required this.parts, required this.acts, required this.onText});
  final CardInset inset;
  final Shown? card;
  final Project state;
  final CardParts parts;
  final CardActs? acts;
  final VoidCallback onText;

  @override
  State<_OneCard> createState() => _OneCardState();
}

class _OneCardState extends State<_OneCard> {
  late Shown? _last = widget.card;

  @override
  void didUpdateWidget(_OneCard old) {
    super.didUpdateWidget(old);
    _last = widget.card ?? _last;
  }

  @override
  Widget build(BuildContext context) {
    final _OneCard(:inset, :state, :parts, :acts, :onText) = widget;
    final card = _last;
    if (card == null) return const CardGround(most: double.infinity, child: SizedBox(height: Fonts.line));
    final mistake = card.mistake, title = card.title, saves = mistake == null ? savesAs(card) : null;
    return Acts(
      name: title != null && title.isNotEmpty ? 'the card $title' : 'this card', about: inset.text,
      onChange: mistake == null ? () => acts?.onChange(inset, card) : null, onDelete: acts == null ? null : () => acts.onDelete(inset),
      saves: saves, onSave: (now, way) => parts.give(now, title: saves!, way: way), what: ('story', inset.text, Here.of(context).past),
      builder: (context, now, more, below) {
        final ground = CardGround(
          isWrong: mistake != null, label: title ?? 'Card', most: double.infinity,
          child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
            if (mistake != null) ...[
              TitleLine(title, more: more), WrongWords.of(mistake),
              if (acts != null) const SoftWords('Click here to see its text, and correct it there.'),
            ]
            else ViewCard(shows: showsOf(card), state: state, parts: parts, card: now, more: more),
            ?below,
          ]),
        );
        return RepaintBoundary(key: now.around, child: mistake == null || acts == null ? ground : GestureDetector(behavior: HitTestBehavior.opaque, onTap: onText, child: ground));
      },
    );
  }
}

/// A few words on the ground of a value.
class _Chip extends StatelessWidget {
  const _Chip(this.words, {this.colour});
  final List<InlineSpan> words;
  final Color? colour;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.xs),
      decoration: BoxDecoration(color: look.colours.tag, borderRadius: BorderRadius.circular(Shapes.roundWell)),
      child: Text.rich(TextSpan(children: words), style: look.words(colour: colour).copyWith(height: 1.33)),
    );
  }
}

/// The newest value of a result, or why there is none.
class _Value extends StatelessWidget {
  const _Value({required this.name, required this.steps});
  final String name;
  final List<Step> steps;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    Widget none(String words, {bool isWrong = false}) {
      final colour = isWrong ? colours.extreme : colours.soft;
      return _Chip([TextSpan(text: name, style: look.words(size: Fonts.point, isCode: true, colour: colour)), TextSpan(text: ' $words')], colour: colour);
    }

    final source = sourceOf(name, steps);
    if (source == null) return none('has no step', isWrong: true);
    final (:step, :result) = source;
    if (step.kind != 'data' && result != null && !step.results.any((own) => own.name == result)) return none('is no result', isWrong: true);
    if (!isThere(source)) return none('has no result yet');
    final found = valueOf(source);
    if (found.is_ == 'soon') return none('…');
    if (found.is_ == 'wrong') return none(found.words!, isWrong: true);
    return Hint(words: 'From $name', child: _Chip([
      TextSpan(text: found.words ?? 'empty', style: const TextStyle(fontWeight: Fonts.strong)),
      if (step.old case final old?) TextSpan(
        text: old == 'maybe' ? ' may be out of date' : ' out of date', style: TextStyle(fontSize: Fonts.small, color: colours.note),
      ),
    ]));
  }
}

/// If it cannot be drawn, its text and why. One between words comes here only then.
class _Equation extends StatelessWidget {
  const _Equation({required this.text, required this.isBlock, required this.onText});
  final String text;
  final bool isBlock;
  final VoidCallback onText;

  @override
  Widget build(BuildContext context) {
    if (!isBlock) return Text.rich(TextSpan(children: equationSpans(text, Look.of(context))));
    return MouseRegion(cursor: SystemMouseCursors.text, child: GestureDetector(
      behavior: HitTestBehavior.opaque, onTap: onText,
      child: Padding(padding: const EdgeInsets.symmetric(vertical: Gaps.s + Gaps.xs), child: Equation(text)),
    ));
  }
}

const _folder = 'pictures/';

/// Only those of the project. One from the internet would tell a stranger who opened it.
class _Picture extends StatelessWidget {
  const _Picture({required this.words, required this.address});
  final String words, address;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    if (!address.startsWith(_folder)) {
      return _Chip([
        TextSpan(text: '${words.isEmpty ? 'A picture' : words} is not shown, because it is not in '),
        TextSpan(text: 'stories/pictures', style: look.words(size: Fonts.point, isCode: true, colour: look.colours.soft)), const TextSpan(text: '. Paste it here instead.'),
      ], colour: look.colours.soft);
    }
    final name = address.substring(_folder.length);
    return Load(
      what: 'picture $name', load: (server, signal) => server.fetchPicture(name, signal: signal),
      builder: (context, bytes, problem) {
        if (problem != null) return _Chip([namedSpan(sentence(problem))], colour: look.colours.extreme);
        if (bytes == null) return const SizedBox.shrink();
        final title = name.replaceFirst(RegExp(r'\.[^.]*$'), '');
        return OwnPicture(bytes, words: words, give: givePicture(bytes, what: ('picture', name), name: title, about: words.isEmpty ? title : words));
      },
    );
  }
}
