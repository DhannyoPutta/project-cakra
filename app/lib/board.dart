// The inside of one project: its grade, its cards, and what there is about the chosen card.

import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart' show precisionErrorTolerance;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;

import 'asking.dart';
import 'canvas/canvas.dart';
import 'canvas/cards.dart' show Card;
import 'canvas/new_card.dart';
import 'change.dart';
import 'charts/chart_face.dart';
import 'charts/charts.dart';
import 'charts/new_chart.dart';
import 'closer/stage.dart';
import 'closer/table_lens.dart' show TableHere;
import 'code/code.dart';
import 'core/here.dart';
import 'core/server.dart';
import 'desk.dart';
import 'drawn.dart';
import 'giving/giving.dart';
import 'history/history_tab.dart';
import 'history/then.dart';
import 'history/top.dart';
import 'look/theme.dart';
import 'look/wear.dart' show Look;
import 'mistakes.dart';
import 'panel/areas.dart' show leastOf, lowest;
import 'panel/arranging.dart';
import 'panel/room.dart';
import 'panel/seen.dart';
import 'panel/setup.dart' show codeFor, nameFor;
import 'panel/sifter.dart' show Sifter;
import 'panel/step_panel.dart';
import 'panel/table.dart' show ResultTable;
import 'parts/button.dart';
import 'parts/choice.dart';
import 'parts/message.dart';
import 'parts/panel.dart';
import 'parts/scrolled.dart';
import 'parts/tabs.dart';
import 'parts/toast.dart';
import 'projects.dart' show Leave;
import 'proposals/proposals.dart';
import 'proposals/proposals_tab.dart';
import 'same.dart';
import 'scratch/scratchpad.dart';
import 'state.dart' hide cardOf;
import 'story/on_board.dart' as told;
import 'story/story.dart';
import 'story/story_then.dart';
import 'summary.dart';
import 'tabs/closing.dart';
import 'terminal/terminal.dart';
import 'views/card_form.dart';
import 'views/views.dart' show saidFor;
import 'views/views_tab.dart';

class Board extends StatefulWidget {
  const Board({
    super.key, required this.at, required this.state, required this.server, required this.arranging, required this.hasTerminal, required this.isTelling, required this.leaving,
    required this.isUnderTab, this.onSettings, this.begin,
  });

  /// The number of its tab.
  final int at;
  final Project state;
  final Server server;

  /// The same in all projects, as whether the stories show.
  final Arranging arranging;
  final told.Telling isTelling;
  final bool hasTerminal;

  /// It puts in here what it does before its tab closes.
  final Map<int, Leave> leaving;
  final bool isUnderTab;

  /// Opens the settings at the page for the terminal.
  final VoidCallback? onSettings;

  /// The step that fills the middle at first: the data of a project that was made around it.
  final String? begin;

  @override
  State<Board> createState() => _BoardState();
}

class _BoardState extends State<Board> {
  late final desk = Desk(widget.server, widget.state, hasTerminal: widget.hasTerminal, arranging: widget.arranging, isTelling: widget.isTelling);

  /// Around the canvas, and around that and all tabs.
  final _cards = FocusNode(skipTraversal: true, canRequestFocus: false), _inside = FocusNode(skipTraversal: true, canRequestFocus: false);

  late final _giving = Giving(desk.toasts);

  late final _onlyProject = BarOf.ofProjectOnly();

  /// Of all of it, which has more than the window shows if that `_isLow`.
  final _way = ScrollController();
  var _isLow = false;

  @override
  void initState() {
    super.initState();
    FocusManager.instance.addLateKeyEventHandler(_onKey);
    widget.leaving[widget.at] = (show) async => await desk.leave(show) && await _giving.leave(show);
    _begin();
  }

  void _begin() {
    if (widget.begin case final step?) WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? desk.lookCloser(step) : null);
  }

  @override
  void didUpdateWidget(Board old) {
    super.didUpdateWidget(old);
    if (!identical(old.state, widget.state)) desk.state = widget.state;
    desk.hasTerminal = widget.hasTerminal;
    if (old.begin != widget.begin) _begin();
  }

  @override
  void dispose() {
    FocusManager.instance.removeLateKeyEventHandler(_onKey);
    widget.leaving.remove(widget.at);
    _giving.dispose();
    desk.dispose();
    _way.dispose();
    _cards.dispose();
    _inside.dispose();
    super.dispose();
  }

  /// After somebody left an earlier run, the keyboard goes to the canvas, and not to a card, which the arrow keys would
  /// move. Without cards, it goes to the open tab. What is around the others comes last in the list.
  void _toCards() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (!mounted) return;
    if (!desk.isBare) return _cards.traversalDescendants.lastOrNull?.requestFocus();
    final all = _inside.traversalDescendants;
    final tab = all.where((one) => one.context?.findAncestorWidgetOfExactType<Tab>() != null).firstOrNull;
    (tab ?? all.firstOrNull)?.requestFocus();
  });

  /// After a question whose button is gone, the keyboard goes to what the open tab shows. A hidden panel has only a row.
  void _toPanel() {
    final all = [for (final one in _inside.traversalDescendants) if (one.context?.findAncestorWidgetOfExactType<StepPanel>() != null) one];
    final body = all.map((one) => Scrolled.maybeOf(one.context!)).nonNulls.firstOrNull;
    body != null ? body.focus() : all.firstOrNull?.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    _isSeen = Visibility.of(context);
    return Here(server: widget.server, child: CanGive(giving: _giving, child: Stack(children: [
    Positioned.fill(child: ListenableBuilder(listenable: desk, builder: (context, _) => _whole())),
    Positioned.fill(child: Toast(desk.toasts, above: desk.around)),
    ])));
  }

  Widget _whole() {
    final top = _top(), hasCards = desk.good != null || desk.then != null || desk.state.mistakes != null;
    // In a low window, all of it scrolls, so that the cards and the panel always have the room that they need.
    return NotificationListener<ScrollMetricsNotification>(onNotification: _onRoom, child: Barred(_way, child: Padding(
      padding: EdgeInsets.only(right: _isLow ? Gaps.m : 0),
      child: CustomScrollView(controller: _way, primary: false, slivers: _slivers(top, hasCards: hasCards)),
    )));
  }

  /// The bar gets room beside all of it, because what is in the panel can have one too.
  bool _onRoom(ScrollMetricsNotification news) {
    final isLow = news.metrics.maxScrollExtent > precisionErrorTolerance;
    if (news.depth == 0 && isLow != _isLow) setState(() => _isLow = isLow);
    return false;
  }

  List<Widget> _slivers(List<Widget> top, {required bool hasCards}) => [
    SliverList.list(children: [for (final one in top) Padding(key: one.key, padding: const EdgeInsets.only(bottom: Gaps.m), child: one)]),
    if (hasCards)
      SliverLayoutBuilder(builder: (context, room) => ListenableBuilder(listenable: desk.room, builder: (context, _) {
        final least = desk.isBare ? lowest : max(lowest, leastOf(desk.room.shown).height);
        return SliverToBoxAdapter(child: SizedBox(height: max(least, room.viewportMainAxisExtent - room.precedingScrollExtent), child: _flow()));
      })),
  ];

  /// What stands above the cards.
  List<Widget> _top() {
    final state = desk.state, then = desk.then, undecided = desk.undecided, mistakes = state.mistakes, halves = Proposals(state.proposals).halves;
    // With a mistake there is no grade to show.
    final hasSummary = state.steps != null || state.run != null || state.trouble != null || mistakes == null;
    final named = state.name != null ? state : Project({...state.json, 'name': desk.good?.name});
    // Only what is highest stands under the tab.
    var isUnderTab = widget.isUnderTab && undecided == null;
    bool first() {
      final was = isUnderTab;
      isUnderTab = false;
      return was;
    }

    return [
      if (undecided != null)
        _underTab(ValueKey('${undecided.tab} ${undecided.step}'), widget.isUnderTab, Closing(
          open: undecided, onKept: () => desk.decide(isKept: true), onStay: () => desk.decide(isKept: false), onCompare: desk.compareUndecided,
        )),
      if (then != null)
        _underTab(const ValueKey('past'), first(), PastLine(history: desk.history, onCompare: () => desk.showOfProject('History'), onLeave: _toCards))
      else ...[
        if (hasSummary)
          Summary(key: const ValueKey('summary'), state: named, runs: desk.runs, isUnderTab: first()),
        if (mistakes != null) Mistakes(key: const ValueKey('mistakes'), mistakes: mistakes, hasCards: desk.good != null, hasTerminal: desk.hasTerminal, isUnderTab: first()),
        if (halves.isNotEmpty) Halves(key: const ValueKey('halves'), halves),
        if (topWords(desk.proposing.all) != null) ProposalsLine(key: const ValueKey('proposals'), desk.proposing.all, onLook: () => desk.showOfProject('Proposals')),
      ],
      if (desk.placing.trouble case final trouble? when !desk.isBare)
        Message(key: const ValueKey('places'), kind: 'note', isSaid: true, child: Text('The places of the cards could not be saved: $trouble')),
    ];
  }

  /// Fills the round corner on which the tab stands.
  Widget _underTab(Key key, bool isUnder, Widget child) => Stack(key: key, children: [
    if (isUnder) Positioned(left: 0, top: 0, width: Shapes.roundPanel, height: Shapes.roundPanel, child: ColoredBox(color: Look.of(context).colours.panel)),
    child,
  ]);

  Widget _flow() => Focus(focusNode: _inside, child: desk.isBare ? _question() ?? _panel(_onlyProject) : _areas());

  Widget _areas() => Areas(
    arranging: desk.room, question: _question(), onMoved: (tab) => desk.pick(tab, [tab]), openOf: (tabs) => shownIn(desk.step, tabs, desk.order).tab, area: _panel,
    cards: Stack(children: [
      // The cards stay where they are until somebody comes back to them.
      Positioned.fill(child: Visibility(visible: !desk.closer.isOpen, maintainState: true, child: Focus(focusNode: _cards, child: _canvas()))),
      if (desk.closer.isOpen) Positioned.fill(child: Here(server: desk.then == null ? widget.server : desk.history.server, child: TableHere(
        table: _table, child: Stage(closer: desk.closer, state: desk.then ?? desk.shown, onStep: desk.lookCloser),
      ))),
    ]),
  );

  Widget _table(String name, String result, ValueChanged<Sifter?> onSifter) {
    final step = desk.cards.byName[name];
    return step == null ? const SizedBox() : Scrolled(padding: EdgeInsets.zero, slivers: [SliverToBoxAdapter(child: ResultTable(step: _seenOf(step), result: result, onSifter: onSifter))]);
  }

  /// L looks closer at the step that is chosen.
  KeyEventResult _onKey(KeyEvent event) {
    final keys = HardwareKeyboard.instance, step = desk.chosen == null ? null : desk.step;
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.keyL || step == null || desk.closer.isOpen || !_isSeen || isTyping()) return KeyEventResult.ignored;
    if (keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    desk.lookCloser(step.name);
    return KeyEventResult.handled;
  }

  /// Several projects can be open, and only one of them hears the keyboard.
  bool _isSeen = true;

  /// What has to be answered first, in place of the largest area.
  Widget? _question() {
    final Desk(:history, :runs, :trying) = desk;
    if (history.asked != null) return AskBack(history: history, onNowhere: _toPanel);
    if (runs.open != null) return Asking.ofRun(runs, onNowhere: _toPanel);
    if (trying.open != null) return Asking.ofTry(trying, onNowhere: _toPanel);
    return desk.isDrafting ? _form() : null;
  }

  Widget _form() {
    final charting = desk.charting, draft = charting.draft!, isNew = draft.chart == null;
    return Semantics(container: true, explicitChildNodes: true, label: isNew ? 'New chart' : 'Change the chart', child: Panel(child: CardForm(
      form: (shows: draft.shows, isNew: isNew, isSending: charting.isSending, write: charting.write, save: desk.saveChart, drop: charting.drop),
      state: desk.shown, chosen: desk.step?.name, parts: cardParts,
    )));
  }

  Widget _canvas() {
    final Desk(:cards, :placing, :then, :turns) = desk;
    return Canvas(
      isOld: desk.isOld && then == null, cards: cards.cards, wires: cards.wires, colours: desk.colours,
      places: desk.places, pictures: desk.picturesNow, chosen: desk.chosen, onChoose: desk.choose, onUnchoose: desk.unchoose, onCloser: desk.lookCloser, onFold: desk.opened.turn,
      onPlace: then == null ? placing.put : null, isSnapping: placing.isSnapping, onSnap: placing.snap, tidyWords: placing.isTidied ? 'Put back' : 'Tidy up', onTidy: placing.tidy,
      telling: (stories: desk.stories, isOn: desk.isTelling.value, onTurn: (isOn) => desk.isTelling.value = isOn, onOpen: (name) => desk.showTab(name, 'Story')),
      editing: then == null ? _editing() : null, turning: then == null ? (onTurn: turns.turn, onMore: (name) => desk.showTab(name, 'Setup')) : null, face: _face,
    );
  }

  /// What is on each chart, and all that it was made of. While that is the same, it is not built again.
  /// `seen` is who said it: from the same ones, nobody has to read all of it again.
  final _faces = <String, ({Record seen, List<Object?> madeOf, Widget face})>{};

  Widget _face(BuildContext context, Card card) {
    final Desk(:charting, :then) = desk;
    final chart = desk.chartNamed(card.name);
    if (chart == null) return const SizedBox();
    final state = then ?? desk.shown, seen = (chart, state, charting.parts, then?.past.id, charting.isSending), old = _faces[card.name];
    if (old != null && old.seen == seen) return old.face;
    final title = titleOfChart(chart, charting.parts), shows = chart.cards.firstOrNull;
    // The core says all of the project again after each change, and most of it is not about this chart.
    final madeOf = [title, chart.json, if (shows != null) saidFor(shows, state), then?.past.id, charting.isSending];
    if (old != null && sayTheSame(old.madeOf, madeOf)) {
      _faces[card.name] = (seen: seen, madeOf: madeOf, face: old.face);
      return old.face;
    }
    final face = ChartFace(
      chart: chart, title: title, state: state, parts: cardParts, onHeight: desk.setHeight,
      acts: then != null ? null : (onChange: desk.changeChart, onDelete: (chart) => unawaited(charting.delete(chart)), isSending: charting.isSending),
    );
    final all = then == null ? face : Here(server: desk.history.server, child: face);
    _faces[card.name] = (seen: seen, madeOf: madeOf, face: all);
    return all;
  }

  Editing _editing() {
    final menu = desk.menu;
    void open(String is_) => desk.menu = (is_: is_, from: null, at: null, to: null);
    bool isOpen(String is_) => menu?.is_ == is_ && menu?.from == null;
    return Editing(
      onConnect: desk.connect, onPull: desk.pull, onCut: desk.cut, onColour: desk.colouring.pick, onCloseMenu: () => desk.menu = null,
      buttons: [for (final (is_, words) in const [('step', '+ Step'), ('data', '+ Data'), ('chart', '+ Chart')]) Button(words, isLow: true, isOpen: isOpen(is_), onPress: () => open(is_))],
      menu: menu == null ? null : (at: menu.at, from: menu.from, isWide: menu.is_ == 'chart', content: _inMenu(menu)),
    );
  }

  Widget _inMenu(BoardMenu menu) {
    final (:is_, :from, :to, at: _) = menu;
    final source = from == null ? null : desk.drawableAt(from);
    // A pulled wire can lead to either.
    Widget orChart(bool canBe, Widget child) => !canBe ? child : Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      OneOf(
        words: 'What it leads to', isLow: true, all: const [('chart', 'Chart'), ('step', 'Step')], value: is_,
        onPick: (is_) => desk.menu = (is_: is_, from: from, at: menu.at, to: null),
      ),
      // What is long in it scrolls by itself. The other one scrolls as a whole.
      is_ == 'chart' ? Flexible(child: child) : child,
    ]);
    return switch (is_) {
      'step' => orChart(source != null, NewStep(
        from: from, isAnswer: desk.isChoiceAt(from), codeFor: (name, kind) => codeFor(name, kind, desk.shown.folder),
        onAdd: ({required name, required kind, required from}) => desk.add(Change.addStep(name: name, kind: kind, from: from), name, 'Code'),
      )),
      'chart' => orChart(from != null, NewChart(from: source?.name, chosen: desk.step?.name, parts: desk.charting.parts, state: desk.shown, onAdd: desk.addChart, onAsk: desk.beginChart)),
      'data' => NewData(nameFor: nameFor, onAdd: ({required name, required data}) => desk.add(Change.addData(name: name, data: data), name, 'Result')),
      _ => When(from: from!.step, to: to!, onPick: (answer) => desk.pickAnswer(from, to, answer)),
    };
  }

  Widget _story(Seen step) {
    final Desk(:then, :shown, :state, :telling) = desk;
    if (then != null) return StoryThen(step: step.name, state: then, parts: cardParts);
    final story = state.stories[step.name];
    // Another one as soon as the file is, or what the project says about it.
    return Story(step: step.name, state: shown, edits: telling, version: '${step.timesOfCode} ${story?.version} ${story?.trouble}', parts: cardParts);
  }

  Seen _seenOf(Step step) => Seen.of(step, times: desk.then == null ? '${desk.state.looks}' : 'run ${desk.then!.past.id}', timesOfCode: desk.state.looks);

  Widget _panel(BarOf bar) {
    final Desk(:step, :then, :state, :shown, :history, :order) = desk;
    Widget soft(String words) => Scrolled.one(isText: true, Note(words));
    return StepPanel(
      step: step == null ? null : _seenOf(step),
      state: then ?? shown, runThis: desk.runThis, bar: bar, order: order, pick: desk.pick, changes: desk.changes, turn: desk.turns.turn, open: desk.open,
      edits: desk.edits, telling: desk.telling,
      others: Others(
        code: (step) => Code(step: step.name, edits: desk.edits, version: '${step.timesOfCode}'), story: _story, terminal: (onLeave) => Terminal(shell: desk.shell, onLeave: onLeave, onSettings: widget.onSettings), page: pageOf, onCloser: desk.lookCloser, closer: (tab) => Around(tab, closer: desk.closer),
        scratchpad: (_) => then != null ? soft('The scratchpad works with the project as it is now. Click Back to now to use it.') : Scratchpad(state: shown, trying: desk.trying, onStep: (name) => desk.goTo(name, 'Result')),
        views: (_) => Scrolled.one(isText: true, then != null ? ViewsThen(key: ValueKey(then.past.id), state: then, cardOf: cardOf) : Views(viewing: desk.viewing, state: shown, chosen: step?.name, parts: cardParts)),
        history: (_) => Scrolled.one(isText: true, HistoryTab(history: history, state: shown, pictureOf: pictureOf)),
        proposals: (_) => then != null
            ? soft('A proposal is about the project as it is now. Click Back to now to see it.') : Scrolled.one(isText: true, ProposalsTab(proposing: desk.proposing, state: shown, cardOf: cardOf)),
      ),
    );
  }
}
