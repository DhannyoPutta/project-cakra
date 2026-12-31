// What a step gave: tables, texts, pictures and pages.

import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/here.dart';
import '../giving/give_buttons.dart';
import '../giving/give_menu.dart';
import '../giving/giving.dart';
import '../giving/of_step.dart';
import '../history/history.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/message.dart';
import '../parts/on_line.dart';
import '../parts/photo.dart';
import '../parts/scrolled.dart';
import '../state.dart';
import 'seen.dart';
import 'table.dart';

/// Runs the step that is open. Nothing if there is nothing to run.
typedef RunThis = ({String words, bool isOff, VoidCallback start})?;

/// Shows a result that is a page or a drawing. It can come from a stranger, so whoever shows it
/// gives it no scripts and no rights. It fills its place, and reads the file by itself.
typedef PageOf = Widget Function(Seen step, Result result);

class Results extends StatelessWidget {
  const Results({super.key, required this.step, required this.state, required this.runThis, required this.page, this.onCloser});
  final Seen step;
  final Project state;
  final RunThis runThis;
  final PageOf page;

  /// Lets a result fill the middle of the board.
  final void Function(String step, String result)? onCloser;

  static Widget _box(Widget child, {double above = 0}) =>
      SliverToBoxAdapter(child: Padding(padding: EdgeInsets.fromLTRB(Gaps.l, above, Gaps.l, 0), child: child));

  @override
  Widget build(BuildContext context) {
    final (:shown, :areOld, :why, :age) = resultsNow(state, step);
    final colours = Look.of(context).colours, is_ = step.standing.is_;
    final mistake = step.mistake?.message, runThis = this.runThis, isThen = thenOf(state) != null;
    final slivers = [if (mistake != null) _box(Printed(mistake, colour: colours.extreme))];
    if (areOld) {
      final said = [
        if (why != null) isThen ? Note(why) : Text(why),
        if (age != null) Text.rich(TextSpan(children: [TextSpan(text: age.word, style: TextStyle(color: colours.note)), TextSpan(text: ' ${age.why}')])),
      ];
      // The button goes away when it runs, and whoever uses the keyboard should not get lost.
      final act = runThis == null || mistake != null || isThen ? null : Builder(builder: (context) => Button(
        runThis.words, kind: shown.isEmpty ? 'main' : 'plain', isLow: shown.isNotEmpty, isOff: runThis.isOff, onPress: () {
          Scrolled.maybeOf(context)?.focus();
          runThis.start();
        },
      ));
      if (isThen) {
        slivers.addAll([for (final one in said) _box(one)]);
      } else if (said.isNotEmpty || act != null) {
        slivers.add(_box(shown.isEmpty
            ? Align(alignment: Alignment.centerLeft,
                child: Empty(part: is_ == 'running' ? step.standing.progress?.part : null, isFailed: is_ == 'failed', act: act, children: [
                  // As each sentence in a panel, it keeps some room below it.
                  for (final one in said) Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: one),
                ]))
            : Message(kind: is_ == 'failed' ? 'wrong' : 'note', acts: [?act], child: Column(
                crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: said,
              ))));
      }
    }
    final all = _All(step: step, results: shown, page: page, onCloser: onCloser), hasAbove = slivers.isNotEmpty, isTable = shown.firstOrNull?.shows == 'rows';
    if (shown.isNotEmpty) {
      slivers.add(!areOld ? all : SliverPadding(padding: const EdgeInsets.only(top: Gaps.l), sliver: SliverOpacity(opacity: 0.6, sliver: all)));
    }
    return Scrolled(
      isText: true, about: 'Result of ${step.name}', slivers: slivers,
      // A table begins at the edge.
      padding: EdgeInsets.only(top: !hasAbove && !areOld && isTable ? 0 : Gaps.m, bottom: Gaps.m),
    );
  }
}

class _All extends StatelessWidget {
  const _All({required this.step, required this.results, required this.page, required this.onCloser});
  final Seen step;
  final List<Result> results;
  final PageOf page;
  final void Function(String step, String result)? onCloser;

  @override
  Widget build(BuildContext context) => SliverMainAxisGroup(slivers: [
    for (final (i, result) in results.indexed) ...[
      if (i > 0) SliverToBoxAdapter(child: SizedBox(height: result.shows == 'rows' ? Gaps.xs : Gaps.l)),
      KeyedSubtree(key: ValueKey(result.name), child: _Shown(step: step, result: result, page: page, onCloser: onCloser == null ? null : () => onCloser!(step.name, result.name))),
    ],
  ]);
}

/// A line with what one can do with a result at its end.
class _Head extends StatelessWidget {
  const _Head({required this.words, required this.give, this.onCloser});
  final Widget words;
  final Give? give;
  final VoidCallback? onCloser;

  /// With one line of words.
  static const high = Fonts.line + Gaps.s;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: Gaps.s),
    child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Expanded(child: words),
      if (onCloser case final onCloser?) OnLine(child: Padding(
        padding: const EdgeInsets.only(left: Gaps.s), child: SignButton(words: 'Look closer (L)', sign: Signs.closer, isLow: true, onPress: onCloser),
      )),
      if (give case final give?) OnLine(child: Padding(padding: const EdgeInsets.only(left: Gaps.s), child: GiveButtons(give))),
    ]),
  );
}

const _nothing = SliverToBoxAdapter();

class _Shown extends StatelessWidget {
  const _Shown({required this.step, required this.result, required this.page, required this.onCloser});
  final Seen step;
  final Result result;
  final PageOf page;
  final VoidCallback? onCloser;

  Object get _what => (result.name, step.version);

  /// The name of the result, if there are several. What has none only gets the signs, or no line at all.
  Widget _head(BuildContext context, {Widget? words, bool isBelow = false}) {
    final give = giveOf(Here.of(context), step, result), hasName = step.results.length > 1;
    if (!hasName && words == null && (give == null || Giving.of(context) == null)) return _nothing;
    // One word or number has nothing more to see.
    return Results._box(_Head(give: give, onCloser: isBelow || result.type == 'value' || result.type == 'choice' ? null : onCloser, words: words ?? (hasName
        ? Semantics(header: true, child: Text(result.name, style: Look.of(context).words(size: Fonts.point, line: Fonts.line, weight: Fonts.strong, isCode: true)))
        : const SizedBox())));
  }

  Widget _with(Widget head, Widget child) => SliverMainAxisGroup(slivers: [head, child]);

  /// For what has more in it than there is room for here. A large button below says so, instead of
  /// the small one in the head.
  Widget _inside(BuildContext context, String words) {
    final hasName = step.results.length > 1, button = onCloser == null ? null : Button('Look closer', kind: 'main', isLow: true, onPress: onCloser);
    return _with(_head(context, words: hasName ? null : Note(words, below: 0), isBelow: true), Results._box(Column(
      crossAxisAlignment: CrossAxisAlignment.start, children: [if (hasName) Note(words), ?button],
    )));
  }

  /// As high as the panel with its head, but not lower than one can see something.
  Widget _asHigh(Widget Function(double high) child) =>
      Results._box(Builder(builder: (context) => child(max(120, Scrolled.highOf(context) - _Head.high))));

  @override
  Widget build(BuildContext context) => switch (result.shows) {
    'rows' => SliverToBoxAdapter(child: ResultTable(step: step, result: result.name)),
    'text' => Load<Json>(
      what: _what, load: (server, signal) => server.read(step.name, 'text', about: {'result': result.name}, signal: signal),
      builder: (context, value, problem) => problem != null ? Results._box(Note(sentence(problem))) : value == null ? _nothing : _textOf(context, value),
    ),
    'picture' when result.type == 'svg' => _with(_head(context), _page(give: giveOf(Here.of(context), step, result))),
    'picture' => _with(_head(context), _picture(giveOf(Here.of(context), step, result))),
    'page' => _with(_head(context), _page()),
    'file' => _inside(context, 'A file (${result.type}).'),
    _ => _inside(context, 'A folder with files.'),
  };

  Widget _textOf(BuildContext context, Json value) {
    final String text = value['text'];
    if (result.type == 'value' || result.type == 'choice') {
      final look = Look.of(context);
      return _head(context, words: Text.rich(TextSpan(children: [
        TextSpan(text: '${result.name}: ', style: TextStyle(color: look.colours.soft)),
        TextSpan(text: text, style: look.words(isCode: true, weight: Fonts.strong)),
      ])));
    }
    return SliverMainAxisGroup(slivers: [
      _head(context),
      SliverPadding(padding: const EdgeInsets.symmetric(horizontal: Gaps.l), sliver: PrintedLong(text)),
      if (value['has_more'] == true) Results._box(const Note('Only the start of it.')),
    ]);
  }

  Widget _picture(Give? give) => Load<Uint8List>(
    what: _what, load: (server, signal) => server.fetchFile(step.name, result.name, signal: signal),
    builder: (context, bytes, problem) {
      if (problem != null) return Results._box(Note(sentence(problem)));
      if (bytes == null) return _nothing;
      return _asHigh((high) => Align(alignment: Alignment.centerLeft, child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: high),
        child: ClipRRect(borderRadius: BorderRadius.circular(Shapes.roundWell), child: GiveMenu(give: give, child: Photo(bytes, words: '${result.name} of ${step.name}'))),
      )));
    },
  );

  /// The viewer of a page has a menu of its own.
  Widget _page({Give? give}) => _asHigh((high) => ClipRRect(
    borderRadius: BorderRadius.circular(Shapes.roundWell),
    child: SizedBox(height: high, child: Semantics(container: true, label: '${result.name} of ${step.name}', child: give == null ? page(step, result) : GiveMenu(give: give, child: page(step, result)))),
  ));
}
