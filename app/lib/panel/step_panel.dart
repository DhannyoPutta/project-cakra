// One area next to the cards: its tabs, and what the open one says about the chosen card, such as
// its result, its code or why it would run. Everything from the project is shown as plain text.

import 'package:flutter/widgets.dart';

import '../change.dart';
import '../code/edits.dart';
import '../core/here.dart';
import '../history/history.dart';
import '../knobs/knobs.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../names.dart';
import '../parts/finding.dart';
import '../parts/panel.dart';
import '../parts/scrolled.dart';
import '../parts/tabs.dart';
import '../parts/tag.dart';
import '../state.dart';
import 'areas.dart' show isOfProject, ofLooking;
import 'rail.dart';
import 'results.dart';
import 'room.dart';
import 'said.dart';
import 'seen.dart';
import 'setup_tab.dart';
import 'setup_then.dart';

/// What other parts of the app show in an area. Each fills all of it below the tabs, and scrolls by
/// itself, mostly with a `Scrolled`. Within an earlier run, `Here` is that run for those of a step.
class Others {
  const Others({
    required this.code, required this.story, required this.scratchpad, required this.views, required this.history, required this.proposals,
    required this.terminal,
    required this.page, this.onCloser, this.closer,
  });

  final Widget Function(Seen step) code, story;
  final WidgetBuilder scratchpad, views, history, proposals;

  /// `onLeave` brings the keyboard back to its tab.
  final Widget Function(VoidCallback onLeave) terminal;

  /// A result that is a page or a drawing.
  final PageOf page;

  /// Lets somebody look closer at a result, and what the tabs around it show then.
  final void Function(String step, String result)? onCloser;
  final Widget Function(String tab)? closer;
}

class StepPanel extends StatefulWidget {
  const StepPanel({
    super.key, required this.step, required this.state, required this.runThis, required this.bar, required this.order, required this.pick,
    required this.changes,
    required this.turn, required this.open, required this.edits, required this.telling, required this.others,
  });

  /// Nothing while nobody knows the steps. Then only the tabs of the project are there.
  final Seen? step;

  /// The project as it is, or as it was in an earlier run.
  final Project state;
  final RunThis runThis;
  final BarOf bar;

  /// What was open last comes first.
  final List<String> order;

  /// Opens a tab in the area with these.
  final void Function(String tab, List<String> tabs) pick;
  final Changes changes;
  final Turn turn;
  final OpenStep open;

  /// What is typed as code and as stories. Here, only whether it is saved.
  final Edits edits, telling;
  final Others others;

  @override
  State<StepPanel> createState() => _StepPanelState();
}

class _StepPanelState extends State<StepPanel> {
  final _tabs = GlobalKey<TabsState>();

  /// So wide the row is at least to say more than the tabs. The card says it too.
  static const _roomy = 620.0, _tight = 340.0;

  /// About what a tab needs, and all that is not one. Without the name of a step, that is only the buttons.
  static const _perTab = 64.0, _besides = 340.0, _buttons = 120.0;

  @override
  Widget build(BuildContext context) {
    final StepPanel(:step, :state, :bar, :order, :pick) = widget;
    final (:there, :tabs, :tab) = shownIn(step, bar.tabs, order);
    final isApart = isOfProject(tab), then = thenOf(state);
    void open(String tab) {
      pick(tab, bar.tabs);
      bar.onOpen!(tab);
    }

    if (bar.fold == 'rail') return Rail(bar: bar, tabs: tabs, onOpen: open);
    // Where all is about it, its name stands before the tabs.
    final isFirst = bar.isOfStep, isFolded = bar.fold != null;
    Widget body() {
      if (step != null && there.isEmpty) return Scrolled.one(isText: true, _Nothing(step: step.name, why: notOfData[tab]!));
      if (isApart || step == null) return _ofProject(tab, tabs);
      if (then == null) return _ofStep(tab, step);
      return Here(server: Here.of(context).asOf(then.past.id), child: _ofThen(tab, step));
    }

    return Semantics(
      container: true, explicitChildNodes: true, label: step != null && isFirst ? step.name : step != null && !isApart ? '$tab of ${step.name}' : tab,
      child: Panel(padding: EdgeInsets.zero, child: ClipRRect(
        borderRadius: BorderRadius.circular(Shapes.roundPanel),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          LayoutBuilder(builder: (context, room) {
            final wide = room.maxWidth, row = _row(wide, there, tabs, tab, isFirst: isFirst, onPick: isFolded ? open : (tab) => pick(tab, bar.tabs));
            final more = wide >= _roomy || isFolded || isApart || ofLooking.contains(tab) || step == null || there.isEmpty || then != null ? null : _more(tab, step);
            return more == null ? row : Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [row, more]);
          }),
          if (!isFolded)
            Expanded(child: KeyedSubtree(key: ValueKey(isApart ? tab : '$tab of ${step?.name} ${then?.past.id}'), child: Finding(
              // Above the code there is room for it, and a terminal would get fewer lines.
              isOver: tab == 'Code' || tab == 'Terminal', child: Builder(builder: (_) => body()),
            ))),
        ]),
      )),
    );
  }

  /// Whether what somebody changes in this tab is kept.
  Widget? _kept(String tab, Seen step) => switch (tab) {
    'Code' => _Kept(edit: widget.edits.of(step.name)),
    'Story' => _Kept(edit: widget.telling.of(step.name)),
    'Setup' => ListenableBuilder(listenable: widget.changes, builder: (_, _) => _Standing(widget.changes.standing)),
    _ => null,
  };

  /// What has no room in the row, in a line of its own. It is the same in all tabs, so that nothing jumps.
  Widget? _more(String tab, Seen step) {
    final kept = _kept(tab, step);
    if (weightWords(step) == null && kept == null) return null;
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.m, Gaps.l, 0),
      child: Row(spacing: Gaps.m, children: [Expanded(child: _About(step, isTight: true)), ?kept]),
    );
  }

  Widget _row(double wide, List<String> there, List<String> tabs, String tab, {required bool isFirst, required ValueChanged<String> onPick}) {
    final StepPanel(:step, :state, :bar) = widget;
    final isThen = thenOf(state) != null, isRoomy = wide >= _roomy, isOpen = bar.fold == null, isRight = bar.side == 'right', firstApart = tabs.where(isOfProject).firstOrNull;
    final standing = [
      if (isRoomy && step != null && !isThen) ...[
        if (isFirst || bar.tabs.contains('Result')) _About(step),
        if (isOpen && there.isNotEmpty) ?_kept(tab, step),
      ],
      if (!isFirst && !isOfProject(tab) && step != null && wide >= _tight) Name(step.name, isQuiet: true),
    ];
    return Bar(
      isClosed: !isOpen, onPointerDown: bar.onPointerDown, onPress: isOpen || bar.onOpen == null ? null : () => bar.onOpen!(),
      isSignFirst: isRight,
      children: [
        if (isRight) bar.buttons(tab),
        if (isFirst && step != null) Name(step.name),
        // A row that is folded has only one line.
        if (isOpen || wide >= (standing.isEmpty && !isFirst ? _buttons : _besides) + _perTab * tabs.length)
          Tabs(key: _tabs, at: isOpen ? tabs.indexOf(tab) : -1, count: tabs.length, onGo: (at) => onPick(tabs[at]), children: [
            for (final one in tabs)
              Tab(
                one, key: ValueKey(one), isOn: isOpen && one == tab, isApart: one == firstApart, focus: bar.focusOf(one), onPress: () => onPick(one),
                onPointerDown: (event) => bar.onTakeTab(event, one), onMenu: bar.onMenu == null ? null : (opener, at) => bar.onMenu!(one, opener, at),
              ),
          ]),
      ],
      end: [
        if (standing.isNotEmpty || !isRight) Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [...standing, if (!isRight) bar.buttons(tab)]),
      ],
    );
  }

  Widget _ofProject(String tab, List<String> tabs) {
    final others = widget.others;
    return switch (tab) {
      'Terminal' => others.terminal(() => _tabs.currentState?.focusTab(tabs.indexOf(tab))),
      'Scratchpad' => Builder(builder: others.scratchpad),
      'Views' => Builder(builder: others.views),
      'History' => Builder(builder: others.history),
      'Proposals' => Builder(builder: others.proposals),
      _ => const SizedBox.shrink(),
    };
  }

  Widget _ofStep(String tab, Seen step) {
    final StepPanel(:state, :runThis, :changes, :turn, :open, :others) = widget;
    return switch (tab) {
      _ when ofLooking.contains(tab) => others.closer!(tab),
      'Result' => Results(step: step, state: state, runThis: runThis, page: others.page, onCloser: others.onCloser),
      'Code' => others.code(step),
      'Setup' => SetupTab(step: step, state: state, send: changes.send, turn: turn, open: open),
      'Output' => Output(step: step),
      'Why' => Why(step: step),
      _ => others.story(step),
    };
  }

  /// The same of an earlier run, where nothing can be changed.
  Widget _ofThen(String tab, Seen step) {
    final StepPanel(:state, :others) = widget;
    final message = step.standing.message;
    return switch (tab) {
      _ when ofLooking.contains(tab) => others.closer!(tab),
      'Result' => Results(step: step, state: state, runThis: null, page: others.page, onCloser: others.onCloser),
      'Code' => others.code(step),
      'Setup' => SetupThen(step: step, state: state),
      'Output' => Scrolled.one(
        isText: true, about: 'Output of ${step.name}',
        message == null ? const Note('The history keeps what a step gave, and not what it printed.')
            : Printed(message, colour: Look.of(context).colours.extreme),
      ),
      'Why' => Scrolled.one(isText: true, about: 'Why of ${step.name}', Text(howItWent(step.standing), style: Look.of(context).words())),
      _ => others.story(step),
    };
  }
}

/// Instead of a tab that a file with data has nothing for.
class _Nothing extends StatelessWidget {
  const _Nothing({required this.step, required this.why});
  final String step, why;

  @override
  Widget build(BuildContext context) => Named('${coded(step)} is $why.', style: Look.of(context).words(colour: Look.of(context).colours.soft));
}

/// How heavy the step is.
class _About extends StatelessWidget {
  const _About(this.step, {this.isTight = false});
  final Step step;

  /// The words end early where they have no room.
  final bool isTight;

  @override
  Widget build(BuildContext context) {
    final words = weightWords(step), growth = step.growth, look = Look.of(context), note = TextStyle(color: look.colours.note);
    if (words == null) return const SizedBox.shrink();
    final (:work, :by, :isGuess) = words;
    Widget cut(String words, [TextStyle? style]) {
      final text = Text(words, style: style, overflow: TextOverflow.ellipsis);
      return isTight ? Flexible(child: text) : text;
    }

    return DefaultTextStyle(
      style: look.words(size: Fonts.point, colour: look.colours.soft), maxLines: 1, softWrap: false,
      child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
        work == null ? cut('weight unknown', note) : cut(work), if (growth != null) Tag(growth), if (by != null) cut(by, isGuess ? note : null),
      ]),
    );
  }
}

/// Whether what somebody typed about the step is in its file.
class _Kept extends StatelessWidget {
  const _Kept({required this.edit});
  final Edit edit;

  @override
  Widget build(BuildContext context) =>
      ListenableBuilder(listenable: edit, builder: (_, _) => edit.last == null ? const SizedBox.shrink() : _Standing(edit.standing.is_));
}

class _Standing extends StatelessWidget {
  const _Standing(this.is_);

  /// `saved`, `saving`, or why it is not, which is said where it can be repaired.
  final String is_;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    final words = switch (is_) { 'saved' => 'Saved', 'saving' => 'Saving…', 'refused' => '', _ => 'Not saved' };
    return Semantics(liveRegion: true, child: Text(
      words, maxLines: 1, softWrap: false, style: look.words(size: Fonts.point, colour: words == 'Not saved' ? colours.note : colours.soft),
    ));
  }
}
