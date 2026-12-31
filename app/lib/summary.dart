// The top of a project in one row: how heavy it is and why (D14), and what runs it (D65). What
// went wrong has lines of its own below, only while there is something.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'named.dart';
import 'parts/button.dart';
import 'parts/hint.dart';
import 'parts/marking.dart';
import 'parts/panel.dart';
import 'parts/popup.dart';
import 'parts/press.dart';
import 'run_button.dart';
import 'runs.dart';
import 'state.dart';
import 'weights.dart';

class Summary extends StatelessWidget {
  const Summary({super.key, required this.state, required this.runs, this.isUnderTab = false});
  final Project state;
  final Runs runs;
  final bool isUnderTab;

  /// Below this width, the words about the last run make room for how heavy it is.
  static const _wide = 1000.0;

  /// And below this one, not even its number would be whole.
  static const _least = 120.0;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: runs, builder: (context, _) => LayoutBuilder(builder: (context, room) {
    final isShort = room.maxWidth < _wide, lines = _lines(context, isShort: isShort);
    final overall = state.steps == null ? null : state.overall, hasRow = overall != null || state.steps != null || state.run != null;
    return Semantics(
      container: true, explicitChildNodes: true, label: 'The whole project',
      child: Panel(
        isUnderTab: isUnderTab, padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: 6),
        child: Marking(child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          if (hasRow) Row(children: [
            if (overall != null) _Grade(state: state),
            const SizedBox(width: Gaps.m),
            // The tab shows its name.
            Expanded(child: Semantics(header: true, label: titleOf(state), child: LayoutBuilder(builder: (context, room) => overall == null || room.maxWidth < _least
              ? const SizedBox() : _Why(overall, notesOnTop(state))))),
            const SizedBox(width: Gaps.l),
            RunButton(state: state, runs: runs, isShort: isShort),
          ]),
          for (final line in lines) Padding(padding: const EdgeInsets.fromLTRB(Gaps.s, Gaps.xs, Gaps.s, Gaps.xs), child: line),
        ])),
      ),
    );
  }));

  List<Widget> _lines(BuildContext context, {required bool isShort}) {
    final look = Look.of(context), colours = look.colours, small = look.words(size: Fonts.point), note = small.copyWith(color: colours.note);
    final Project(:light, :lastRun, :run) = state;
    return [
      if (state.trouble case final trouble?) Text(trouble, style: look.words(colour: colours.extreme)),
      for (final said in notesOnTop(state)) if (said.kind == 'wrong') Text.rich(namedSpan(said.text), style: small.copyWith(color: colours.extreme)),
      for (final warning in state.warnings)
        Text.rich(TextSpan(style: small, children: [
          TextSpan(text: '! ', style: TextStyle(color: colours.note)),
          if (placeOf(warning) case final place?) TextSpan(text: '$place ', style: look.words(size: Fonts.point, isCode: true)),
          namedSpan(warning.message.replaceFirst('warning: ', '')),
        ])),
      if (light.trouble case final trouble?)
        light.hint == null ? Text(trouble, style: note) : Hint(words: light.hint!, child: Text(trouble, style: note))
      else if (needsYes(state))
        Text('Auto-run is paused: allow this project first.', style: note),
      if (runs.isLongAbout(state, isShort: isShort)) Semantics(liveRegion: true, child: Text(runs.words, style: small)),
      if (run == null && lastRun?.notice != null) Text(lastRun!.notice!, style: note),
    ];
  }
}

/// The grade in its colour. A click shows the weights of all steps.
class _Grade extends StatefulWidget {
  const _Grade({required this.state});
  final Project state;

  @override
  State<_Grade> createState() => _GradeState();
}

class _GradeState extends State<_Grade> {
  static const _least = 'At least ', _wide = 416.0;
  final _own = FocusNode();
  bool _isOpen = false;

  @override
  void dispose() {
    _own.dispose();
    super.dispose();
  }

  void _open(bool isOpen) => setState(() => _isOpen = isOpen);

  @override
  Widget build(BuildContext context) {
    final Overall(:grade, :words) = widget.state.overall!;
    final look = Look.of(context), colours = look.colours;
    final tone = look.tone(grade ?? 'note'), isLeast = words.startsWith(_least);
    // Something is unknown that no run would tell.
    final isOdd = notesOnTop(widget.state).any((one) => one.kind == 'unknown' || one.kind == 'open');
    return Popup(
      title: 'How heavy this project is', opener: _own, isOpen: _isOpen, onClose: () => _open(false), wide: _wide, children: [Marking(child: Weights(state: widget.state))],
      child: Press(
        focus: _own, isOpen: _isOpen, onPress: () => _open(!_isOpen), about: '$words. How heavy this project is',
        builder: (context, now) => Container(
          height: Heights.row, padding: const EdgeInsets.only(left: 10, right: Gaps.s),
          decoration: BoxDecoration(
            color: Color.alphaBlend(tone.withValues(alpha: now.isOver || _isOpen ? 0.2 : 0.12), colours.panel), borderRadius: BorderRadius.circular(Shapes.roundButton),
          ),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Meter(grade), const SizedBox(width: Gaps.s),
            Text.rich(softWrap: false, style: look.words(size: Fonts.calm, line: Fonts.line, colour: tone, weight: Fonts.strong), TextSpan(children: [
              if (isLeast) TextSpan(text: _least, style: TextStyle(color: isOdd ? colours.note : colours.soft, fontWeight: Fonts.medium)),
              TextSpan(text: isLeast ? words.substring(_least.length) : words),
            ])),
            const SizedBox(width: Gaps.xs), Shape(Signs.hide, colour: tone),
          ]),
        ),
      ),
    );
  }
}

/// Four bars that rise. As many are filled as the grade is high, so that it can be told without its
/// colour too.
class Meter extends StatelessWidget {
  const Meter(this.grade, {super.key});
  final String? grade;

  static const _grades = ['light', 'medium', 'heavy', 'extreme'];

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), last = _grades.indexOf(grade ?? '');
    return Row(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.end, spacing: 2, children: [
      for (var i = 0; i < _grades.length; i++)
        Container(width: 3, height: 5.0 + 3 * i, decoration: BoxDecoration(
          color: i <= last ? look.tone(grade) : look.colours.soft.withValues(alpha: 0.3), borderRadius: BorderRadius.circular(1),
        )),
    ]);
  }
}

/// What makes it so heavy, in one line. What does not fit is in the window below the grade too.
class _Why extends StatelessWidget {
  const _Why(this.overall, this.said);
  final Overall overall;
  final List<Said> said;

  @override
  Widget build(BuildContext context) {
    final Overall(:heaviest, :fastest, :growth) = overall;
    final look = Look.of(context), colours = look.colours;
    final code = look.words(size: Fonts.calm, isCode: true);
    TextSpan text(String text, [TextStyle? style]) => TextSpan(text: text, style: style);
    return Text.rich(maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, TextSpan(style: look.words(size: Fonts.calm, line: Fonts.line, colour: colours.soft), children: [
      if (heaviest != null) ...[text(heaviest.work, TextStyle(color: colours.text, fontWeight: Fonts.medium)), text(' in '), text(heaviest.step, code)],
      if (heaviest != null && growth != null) ...[
        if (fastest == null || fastest.step == heaviest.step) text(', grows as ') else ...[text('. '), text(fastest.step, code), text(' grows fastest, as ')],
        text(growth, code),
      ],
      if (heaviest != null) text('. '),
      for (final (:kind, text: words) in said) if (kind != 'wrong') ...[
        if (kind == 'unknown') text('Unknown: ', TextStyle(color: colours.note)),
        namedSpan('$words ', colour: colours.text),
      ],
    ]));
  }
}
