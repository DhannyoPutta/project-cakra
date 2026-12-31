// The tab with what agents propose: what it would do, which steps of it somebody wants, and the
// answer. Only one sentence in it is from the agent, and it is marked as that.

import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../asking.dart' show WantRows;
import '../compare/two_versions.dart';
import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/field.dart';
import '../parts/fit_grid.dart';
import '../parts/list.dart' show PickList;
import '../parts/list.dart' as list show Choice;
import '../parts/marking.dart';
import '../parts/message.dart';
import '../parts/press.dart';
import '../parts/question.dart';
import '../parts/section.dart';
import '../parts/tag.dart';
import '../pieces.dart';
import '../state.dart';
import '../views/view_panel.dart';
import '../views/views.dart' show Shown;
import 'proposals.dart';
import 'proposing.dart';

/// At the top of the project, so that nobody misses it.
class ProposalsLine extends StatelessWidget {
  const ProposalsLine(this.all, {super.key, required this.onLook});
  final List<Waiting> all;

  /// Shows the tab.
  final VoidCallback onLook;

  @override
  Widget build(BuildContext context) => switch (topWords(all)) {
    null => const SizedBox(),
    (:final words, :final button) => Message(
      kind: 'note', isSaid: true, about: 'Proposals of your agent', acts: [Button(button, isLow: true, onPress: onLook)], child: Text(apart(words)),
    ),
  };
}

/// What did not get to its end. Also while the project has mistakes, because it can have them
/// because of this. They stand below each other.
class Halves extends StatelessWidget {
  const Halves(this.halves, {super.key});
  final List<Half> halves;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
    for (final half in halves)
      Message(kind: 'note', isSaid: true, child: Text.rich(TextSpan(children: [
        namedSpan(halfWords(half)), const TextSpan(text: ' '), apartSpan(half.before, _code),
      ]))),
  ]);
}

/// The letters of code, as large as the words around them.
const _code = TextStyle(fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode);

/// The same for names in this tab, which are a bit smaller.
const _name = TextStyle(fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode, fontSize: Fonts.point);

class ProposalsTab extends StatefulWidget {
  const ProposalsTab({super.key, required this.proposing, required this.state, required this.cardOf, this.body, this.now = DateTime.now});
  final Proposing proposing;

  /// The project as it is now.
  final Project state;

  /// Draws what is on a card of a view.
  final CardOf cardOf;

  /// What the tab stands in. It gets the keyboard when the button goes away that had it.
  final FocusNode? body;

  /// The clock.
  final DateTime Function() now;

  @override
  State<ProposalsTab> createState() => _ProposalsTabState();
}

class _ProposalsTabState extends State<ProposalsTab> {
  @override
  void initState() {
    super.initState();
    widget.proposing.addListener(_look);
    // It must not tell others while they are built.
    scheduleMicrotask(_look);
  }

  @override
  void didUpdateWidget(ProposalsTab old) {
    super.didUpdateWidget(old);
    if (old.proposing == widget.proposing) return;
    old.proposing.removeListener(_look);
    widget.proposing.addListener(_look);
    scheduleMicrotask(_look);
  }

  @override
  void dispose() {
    widget.proposing.removeListener(_look);
    super.dispose();
  }

  /// What shows first is what somebody reads from now on.
  void _look() {
    if (!mounted) return;
    final Proposing(:shown, :isOther, :look) = widget.proposing;
    if (shown != null && !isOther) look(shown);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: widget.proposing, builder: (context, _) {
    final ProposalsTab(:proposing, :state, :cardOf, :body) = widget;
    final Proposing(:all, :shown, :done) = proposing;
    final look = Look.of(context), trouble = proposing.proposals.trouble, soft = TextStyle(color: look.colours.soft);
    return DefaultTextStyle(style: look.words(size: Fonts.calm), child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m,
      children: [
        if (done != null) _Answered(done, onClose: proposing.forget),
        if (trouble != null) Message(kind: 'note', child: Text(sentence(trouble))),
        if (shown != null)
          Wrap(spacing: Gaps.m, runSpacing: Gaps.xs, crossAxisAlignment: WrapCrossAlignment.center, children: [
            if (all.length > 1)
              PickList(words: 'Proposal', isCode: true, value: shown.name, all: [for (final one in all) list.Choice(one.name)], onPick: proposing.pick)
            else
              Semantics(header: true, child: Text.rich(apartSpan(shown.name), style: look.words(weight: Fonts.strong, isCode: true))),
            if (shown.at case final at?) _Ago(at, now: widget.now, style: soft),
          ]),
        if (shown != null && shown.isDamaged)
          const Text('This proposal is damaged, so nobody can see what it would change. Ask your agent to propose it again.')
        else if (shown != null)
          _One(key: ValueKey(shown.name), proposing: proposing, waiting: shown, state: state, cardOf: cardOf, body: body)
        else if (done == null && trouble == null)
          Text(
            'No proposal is waiting. An agent works on a copy of your project, and what it wants to change stands here until you take or refuse it.',
            style: soft,
          ),
      ],
    ));
  });
}

/// How long ago it came. It says so again every minute.
class _Ago extends StatefulWidget {
  const _Ago(this.at, {required this.now, required this.style});
  final num at;
  final DateTime Function() now;
  final TextStyle style;

  @override
  State<_Ago> createState() => _AgoState();
}

class _AgoState extends State<_Ago> {
  late final Timer _again;

  @override
  void initState() {
    super.initState();
    _again = Timer.periodic(const Duration(minutes: 1), (_) => setState(() {}));
  }

  @override
  void dispose() {
    _again.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Text('from your agent, ${agoOf(widget.at, widget.now())}', style: widget.style);
}

class _One extends StatelessWidget {
  const _One({super.key, required this.proposing, required this.waiting, required this.state, required this.cardOf, required this.body});
  final Proposing proposing;
  final Waiting waiting;
  final Project state;
  final CardOf cardOf;
  final FocusNode? body;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, what = proposing.what, id = waiting.id;
    // The old one stays until the new one is there, and must not be answered in that time.
    return Load<({String what, Proposed shown})>(
      what: (what, state.looks), load: (_, signal) async => (what: what, shown: await proposing.fetch(signal)),
      builder: (context, value, problem) {
        if (value == null) return problem == null ? const SizedBox() : Text(sentence(problem), style: TextStyle(color: colours.soft));
        final shown = value.shown;
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
          if (shown.why.isNotEmpty) Container(
            // The words of somebody else, apart from ours.
            decoration: BoxDecoration(border: Border(left: BorderSide(color: colours.tagEdge, width: Shapes.lineChosen))),
            padding: const EdgeInsets.only(left: Gaps.m),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text.rich(TextSpan(children: [const TextSpan(text: '“'), apartSpan(shown.why), const TextSpan(text: '”')])),
              Text('Only this sentence is from the agent. Cakrawala found out the rest.', style: TextStyle(color: colours.soft, fontSize: Fonts.point)),
            ]),
          ),
          if (shown.trouble case final trouble?) Message(kind: 'note', child: Text(trouble)),
          if (shown.whole case final about?) _Whole(about, proposing: proposing, state: state, cardOf: cardOf),
          if (proposing.isOther)
            _Again(body: body, onLook: () => proposing.look(waiting))
          else
            _Answer(key: ValueKey(id), shown: shown, proposing: proposing, what: value.what, isFresh: value.what == what, body: body),
        ]);
      },
    );
  }
}

/// In the place of the answer, because whoever read the old one has not seen the new one.
class _Again extends StatefulWidget {
  const _Again({required this.onLook, required this.body});
  final VoidCallback onLook;
  final FocusNode? body;

  @override
  State<_Again> createState() => _AgainState();
}

class _AgainState extends State<_Again> {
  @override
  void initState() {
    super.initState();
    // The answer went away, perhaps with the keyboard.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final now = FocusManager.instance.primaryFocus;
      if (mounted && (now == null || now is FocusScopeNode)) widget.body?.requestFocus();
    });
  }

  @override
  Widget build(BuildContext context) => Message(
    kind: 'note', isSaid: true, acts: [Button('Look at it again', isLow: true, onPress: () {
      widget.body?.requestFocus();
      Scrollable.maybeOf(context)?.position.jumpTo(0);
      widget.onLook();
    })],
    child: const Text('Your agent changed this proposal since you looked at it.'),
  );
}

const _names = (before: 'Before', now: 'With this');

/// All that taking it would do.
class _Whole extends StatelessWidget {
  const _Whole(this.about, {required this.proposing, required this.state, required this.cardOf});
  final About about;
  final Proposing proposing;
  final Project state;
  final CardOf cardOf;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), steps = about.steps, results = about.results, rights = about.rights, between = betweenWords(about.between);
    final (:of, :rest) = filesOf(steps, about.files);
    final quiet = quietWords([for (final step in steps) step.name]), stays = stayWords(about.stay), coming = comingOf(steps), more = results.where(hasMore);
    final soft = TextStyle(color: look.colours.soft), note = TextStyle(color: look.colours.note), small = soft.copyWith(fontSize: Fonts.point);
    TextStyle? tone(String? tone) => switch (tone) { 'note' => note, 'soft' => soft, _ => null };
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      for (final (:text, :isNotice) in about.since) Text(text, style: isNotice ? note : soft),
      FitGrid(least: 230, gap: Gaps.m, children: [
        Box(title: 'Weight', children: _weights(about.before, about.now, look)),
        Box(title: 'Results', children: [
          for (final one in results) Text.rich(_result(one), style: tone(one.tone)),
          if (between != null) Named(between, style: note),
          if (results.isEmpty && between == null) Text('None changes.', style: soft),
          if (!about.isAll && results.isNotEmpty) Text('This is with all steps. With fewer, it can be different.', style: small),
        ]),
        Box(title: 'New rights', children: [
          for (final line in rightsWords(about)) line.isNamed ? Named(line.text, style: tone(line.tone)) : Text(line.text, style: tone(line.tone)),
        ]),
      ]),
      if (rights != null)
        Box(title: 'What it would do newly', children: [Padding(padding: const EdgeInsets.only(right: Gaps.m), child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m,
          children: [WantRows(rights.rows), for (final line in rights.rest) Pieces(line)],
        ))]),
      for (final step in steps)
        _Step(
          key: ValueKey(step.name), step: step, files: of[step.name] ?? const [], onTick: () => proposing.tick(about.name, step.name),
          sides: step.view == null ? null : _Sides(step.view!, state: state, coming: coming, cardOf: cardOf),
        ),
      if (quiet != null) Text(quiet, style: soft),
      for (final file in rest) Box(titled: Text.rich(_fileName(file, look)), children: _changed(file, note)),
      if (more.isNotEmpty)
        FitGrid(least: 230, gap: Gaps.m, children: [
          for (final one in more)
            Box(
              titled: Text.rich(TextSpan(children: [const TextSpan(text: 'How '), apartSpan(one.name, _name), const TextSpan(text: ' differs')])),
              children: differentOf(context, one, _names),
            ),
        ]),
      for (final other in about.others) Named(otherWords(other), style: note),
      if (stays != null) Named(stays, style: note),
      for (final reason in about.reasons) Text(reason, style: note),
      for (final (:step, :why) in about.mistakes)
        Text.rich(TextSpan(style: note, children: [
          TextSpan(text: '${about.isAll ? 'With your own changes' : 'With only these steps'}, '), apartSpan(step, _name),
          TextSpan(text: ' would not work: $why'),
        ])),
    ]);
  }

  static TextSpan _result(ProposedResult one) {
    final words = resultWords(one);
    return TextSpan(children: [apartSpan(one.name, _name), TextSpan(text: words.startsWith(':') ? words : ' $words')]);
  }

  static List<Widget> _weights(ProposedWeight before, ProposedWeight now, Look look) {
    final growth = growthWords(before, now), work = workWords(before, now), mostly = now.mostly;
    List<InlineSpan> grade(ProposedWeight weight, String? growth, {bool isFirst = false}) {
      final (:words, :tone) = gradeWords(weight);
      return [
        TextSpan(text: isFirst ? large(words) : words, style: TextStyle(color: look.tone(tone))),
        if (growth != null) ...[const TextSpan(text: ' '), WidgetSpan(alignment: PlaceholderAlignment.middle, child: Tag(growth))],
      ];
    }

    return [
      Text.rich(TextSpan(children: [
        ...grade(before, growth?.before, isFirst: true), const TextSpan(text: ' before, '), ...grade(now, growth?.now), const TextSpan(text: ' after'),
      ])),
      if (work != null)
        Text.rich(TextSpan(style: TextStyle(color: look.colours.soft), children: [
          TextSpan(text: work), if (mostly != null) ...[const TextSpan(text: ', mostly '), apartSpan(mostly, _name)],
        ])),
    ];
  }
}

TextSpan _fileName(ProposedFile file, Look look) =>
    TextSpan(children: [apartSpan(file.file, _name), if (file.isNew) TextSpan(text: ' is new', style: TextStyle(color: look.colours.soft))]);

List<Widget> _changed(ProposedFile file, TextStyle note) => [
  for (final words in file.notes) Text(words, style: note),
  if (file.lines case final lines? when lines.isNotEmpty) FileLines(lines),
];

/// One step with its tick. A view shows its cards, and its lines only if somebody wants to see them.
class _Step extends StatelessWidget {
  const _Step({super.key, required this.step, required this.files, required this.onTick, required this.sides});
  final ProposedStep step;
  final List<ProposedFile> files;
  final VoidCallback onTick;
  final Widget? sides;

  @override
  Widget build(BuildContext context) {
    final (:kind, :title) = pieceOf(step.name);
    final look = Look.of(context), soft = TextStyle(color: look.colours.soft),
          note = TextStyle(color: look.colours.note), small = soft.copyWith(fontSize: Fonts.point);
    const room = WidgetSpan(child: SizedBox(width: Gaps.s));
    final words = stepWords(step), along = alongWords(step), sides = this.sides;
    final changed = [
      for (final file in files)
        Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
          if (files.length > 1) Text.rich(_fileName(file, look), style: small),
          ..._changed(file, note),
        ]),
    ];
    return Box(about: kind == 'step' ? step.name : 'The $kind $title', isOff: !step.isPicked, children: [
      Tick(
        '$title, ${words.replaceAll('`', '')}${step.isFree ? '' : ', cannot be taken'}', isOn: step.isPicked, isOff: !step.canTurn, onTurn: (_) => onTick(),
        child: Text.rich(TextSpan(children: [
          apartSpan(title, _name.copyWith(fontWeight: FontWeight.w700)), room, TextSpan(style: soft, children: [namedSpan(words)]),
          if (!step.isFree) ...[room, TextSpan(text: 'cannot be taken', style: note)],
        ])),
      ),
      if (along != null) Named(along, style: soft),
      for (final words in changesOf(step)) Named(words, style: soft),
      ?sides,
      if (step.view != null && changed.isNotEmpty)
        _Fold(name: step.name, children: changed)
      else
        ...changed,
    ]);
  }
}

/// The lines of a file, which show after a click.
class _Fold extends StatefulWidget {
  const _Fold({required this.name, required this.children});
  final String name;
  final List<Widget> children;

  @override
  State<_Fold> createState() => _FoldState();
}

class _FoldState extends State<_Fold> {
  bool _isOpen = false;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
    Align(alignment: Alignment.centerLeft, child: Press(
      about: 'Lines of ${widget.name}', isOpen: _isOpen, round: 0, onPress: () => setState(() => _isOpen = !_isOpen),
      builder: (context, now) {
        final colours = Look.of(context).colours, colour = now.isOver ? colours.text : colours.soft;
        return Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
          RotatedBox(quarterTurns: _isOpen ? 1 : 0, child: Shape(Signs.greater, size: 14, isSolid: true, colour: colour)),
          Flexible(child: Text.rich(TextSpan(style: TextStyle(color: colour), children: [const TextSpan(text: 'Lines of '), apartSpan(widget.name, _name)]))),
        ]);
      },
    )),
    if (_isOpen) ...widget.children,
  ]);
}

/// The cards of a view that differ, as they are and as they would be.
class _Sides extends StatelessWidget {
  const _Sides(this.view, {required this.state, required this.coming, required this.cardOf});
  final TwoViews view;
  final Project state;
  final Set<String> coming;
  final CardOf cardOf;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = TextStyle(color: look.colours.soft), small = soft.copyWith(fontSize: Fonts.point), before = view.before;
    final (:pairs, :words, :showsOld) = cardsOf(view, coming);
    Widget side(String name, Shown? card) => ViewPanel(about: name, isWell: true, children: [
      Semantics(header: true, child: Text(name, style: small)),
      if (card == null)
        Text('No such card.', style: soft)
      else if (card.mistake case final mistake?)
        WrongInView(mistake)
      else
        Builder(builder: (context) => cardOf(context, card, state: state, coming: coming)),
    ]);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
      if (words != null) Text(words, style: soft),
      if (before?.mistake case final mistake?) WrongInView(mistake),
      for (final pair in pairs) FitGrid(least: 280, gap: Gaps.s, children: [if (before != null) side('Before', pair.before), side('With this', pair.now)]),
      if (showsOld) Text('The cards show the results that you have now. They change with the next run.', style: small),
    ]);
  }
}

class _Answer extends StatelessWidget {
  const _Answer({super.key, required this.shown, required this.proposing, required this.what, required this.isFresh, required this.body});
  final Proposed shown;
  final Proposing proposing;

  /// As in `proposing.what`, for what shows.
  final String what;

  /// What shows is what somebody asked for last.
  final bool isFresh;
  final FocusNode? body;

  /// Before a button with the keyboard goes away.
  void _toBody() => body?.requestFocus();

  void _reason(String? why) => proposing.setWhy(shown.name, why);

  void _cancel() {
    _toBody();
    _reason(null);
  }

  void _refuse(String why) {
    _toBody();
    proposing.refuse(shown, what, why);
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
    _cancel();
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = TextStyle(color: look.colours.soft), why = proposing.why, about = shown.whole;
    // Neither the first click nor a second one answers what nobody has read.
    return Ready(what: jsonEncode([shown.proposal, shown.id, why == null]), builder: (context, isReady) {
      final isOff = proposing.isSending || !isReady || !isFresh;
      if (why == null) {
        return Buttons(children: [
          if (about != null)
            Button(takeWords(about), kind: 'main', isOff: isOff || shown.id == null, onPress: () {
              _toBody();
              proposing.take(about, what);
            }),
          Button('Refuse…', isOff: isOff, onPress: () => _reason('')),
          if (about != null) Text('Your versions from before are kept.', style: soft),
        ]);
      }
      const words = 'Why? You can leave this empty.';
      return Align(alignment: Alignment.centerLeft, heightFactor: 1, child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: Semantics(container: true, explicitChildNodes: true, label: 'Refuse ${shown.name}', child: Focus(
          canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey,
          child: Box(titled: Text.rich(TextSpan(children: [const TextSpan(text: 'Refuse '), apartSpan(shown.name, _name), const TextSpan(text: ' for good?')])),
            children: [
            TextField(
              words: words, hint: words, value: why, most: longestReason, width: double.infinity, isFirst: true, onType: _reason,
              onEnter: isOff ? null : () => _refuse(proposing.why ?? ''),
            ),
            Text('Your agent reads the reason, and cannot propose the same again.', style: soft.copyWith(fontSize: Fonts.point)),
            Buttons(children: [Button('Refuse it', kind: 'main', isOff: isOff, onPress: () => _refuse(why)), Button('Cancel', onPress: _cancel)]),
          ]),
        )),
      ));
    });
  }
}

/// What was answered last, and the way back.
class _Answered extends StatefulWidget {
  const _Answered(this.done, {required this.onClose});
  final Done done;
  final VoidCallback onClose;

  @override
  State<_Answered> createState() => _AnsweredState();
}

class _AnsweredState extends State<_Answered> {
  void _show() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (!mounted || Scrollable.maybeOf(context) == null) return;
    for (final policy in const [ScrollPositionAlignmentPolicy.keepVisibleAtEnd, ScrollPositionAlignmentPolicy.keepVisibleAtStart]) {
      Scrollable.ensureVisible(context, alignmentPolicy: policy);
    }
  });

  @override
  void initState() {
    super.initState();
    _show();
  }

  @override
  void didUpdateWidget(_Answered old) {
    super.didUpdateWidget(old);
    if (old.done != widget.done) _show();
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), done = widget.done, taken = done is TakenDone ? done.taken : null;
    List<Widget> wayBack(List<String> words, String? command) => [for (final line in words) Named(line), if (command != null) _Command(command)];
    return Box(
      isStatus: true,
      titled: Text.rich(TextSpan(children: taken != null
          ? [TextSpan(text: '✓', style: TextStyle(color: look.colours.light)), const TextSpan(text: ' Taken from '), apartSpan(done.name, _name)]
          : [apartSpan(done.name, _name), const TextSpan(text: ' is refused')])),
      children: [
        if (taken != null) ...wayBack(takenWords(taken), taken.before?.command),
        for (final one in done.earlier) ...wayBack(earlierWords(one, isRefused: taken == null), one.command),
        if (taken != null && taken.isOther)
          Text('Your agent has proposed something else under this name in the meantime.', style: TextStyle(color: look.colours.note)),
        Buttons(children: [Button('Close', onPress: widget.onClose)]),
      ],
    );
  }
}

/// For a terminal. A click picks all of it, so that nobody copies only a part.
class _Command extends StatefulWidget {
  const _Command(this.words);
  final String words;

  @override
  State<_Command> createState() => _CommandState();
}

class _CommandState extends State<_Command> {
  final _focus = FocusNode(), _region = GlobalKey<SelectableRegionState>();

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: Gaps.s),
      decoration: BoxDecoration(color: colours.well, borderRadius: BorderRadius.circular(Shapes.roundWell)),
      child: OwnHands(child: DefaultSelectionStyle(
        selectionColor: colours.target, mouseCursor: SystemMouseCursors.text,
        child: SelectableRegion(
          key: _region, focusNode: _focus, selectionControls: emptyTextSelectionControls,
          child: Listener(
            onPointerUp: (_) => WidgetsBinding.instance.addPostFrameCallback((_) => _region.currentState?.selectAll()),
            child: Text(widget.words, style: look.words(size: Fonts.point, line: 1.55 * Fonts.point, isCode: true)),
          ),
        ),
      )),
    );
  }
}
