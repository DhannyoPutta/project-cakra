// One project that is open: what the core says about it, what somebody does with it, and what
// shows. The widgets of the board draw it (`board.dart`).

import 'dart:async';
import 'dart:ui' as ui show Image;

import 'package:flutter/painting.dart' show Offset;
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show WidgetsBinding;

import 'canvas/cards.dart';
import 'canvas/layout.dart' show saidOf;
import 'canvas/pictures.dart';
import 'canvas/pull.dart' show Start;
import 'change.dart';
import 'charts/charting.dart';
import 'charts/charts.dart';
import 'closer/closer.dart';
import 'code/edits.dart';
import 'colouring.dart';
import 'core/door.dart';
import 'core/server.dart';
import 'core/teller.dart';
import 'deleted.dart';
import 'history/history.dart';
import 'history/looking.dart';
import 'knobs/opened.dart';
import 'knobs/turns.dart';
import 'panel/areas.dart';
import 'panel/arranging.dart';
import 'panel/setup.dart' show isChoice;
import 'parts/toast.dart';
import 'places.dart';
import 'proposals/proposals.dart';
import 'proposals/proposing.dart';
import 'runs.dart';
import 'same.dart';
import 'scratch/tries.dart';
import 'scratch/trying.dart';
import 'state.dart';
import 'story/on_board.dart';
import 'tabs/closing.dart';
import 'terminal/shell_screen.dart';
import 'views/viewing.dart';
import 'views/views.dart';

/// Saves what was typed for these steps. Gives why that is not possible, or nothing.
Future<String?> saveAll(List<Edits> all, bool Function(String step) isOne) async {
  final open = await Future.wait([for (final edits in all) edits.flush().then((steps) => (what: edits.what, steps: steps.where(isOne).toList()))]);
  final first = open.where((one) => one.steps.isNotEmpty).firstOrNull;
  return first == null ? null : 'The ${first.what} of ${first.steps.join(', ')} is not saved yet. Its ${first.what == 'code' ? 'Code' : 'Story'} tab says why.';
}

/// What is open on the board: `step` or `chart` for a new one, `data`, or `when` for which answer
/// of a choice lets the step `to` run. `from` is the card where a wire was pulled.
typedef BoardMenu = ({String is_, Start? from, Offset? at, String? to});

/// The cards of a state, by their steps too.
typedef Cards = ({List<Step> steps, Map<String, Step> byName, List<Card> cards, List<Wire> wires});

const Cards _none = (steps: [], byName: {}, cards: [], wires: []);

class Desk extends Teller {
  Desk(this.server, this._state, {required bool hasTerminal, required this.arranging, required this.isTelling}) : _hasTerminal = hasTerminal {
    _hearAll([opened, runs, history, proposing, changes, turns, charting, trying, viewing, pictures, _picturesThen, closer]);
    placing.addListener(_onMoved);
    colouring.addListener(_onMoved);
    isTelling.addListener(_again);
    _put(_state);
  }

  final Server server;

  /// The user can switch it at any time.
  bool get hasTerminal => _hasTerminal;
  bool _hasTerminal;
  set hasTerminal(bool next) {
    if (next == _hasTerminal) return;
    _hasTerminal = next;
    if (next) {
      // Whoever switches it on wants to see it, but still has the settings before them.
      _seen = picking(_seen, 'Terminal', tabsWith(arranging.areas, 'Terminal'));
    } else {
      final old = _shell;
      _shell = null;
      // It shows until the next frame.
      WidgetsBinding.instance.addPostFrameCallback((_) => old?.dispose());
    }
    tell();
  }

  /// The same in all projects.
  final Arranging arranging;
  final Telling isTelling;

  /// What the core says now, also when it is only that there are mistakes.
  Project get state => _state;
  Project _state;

  /// The last one without mistakes, as it is after what runs elsewhere. Whoever saves half a sentence in an editor should
  /// not lose the board for that moment.
  Project? get good => _good;
  Project? _good;

  /// Two places for sentences: about the cards, and about what is around them. So the way back after
  /// a delete stays while a run or a proposal says something.
  final toasts = Toasts(), around = Toasts();

  late final edits = Edits(server, 'code'), telling = Edits(server, 'story');
  late final opened = Opened(server, _state.openCards);
  late final runs = Runs(server, _state, save: _saveForRun);
  late final history = History(server, say: _sayAround, save: _saveTyped);
  late final proposing = Proposing(server, Proposals(_state.proposals), say: _sayAround, save: _saveTyped);
  late final changes = Changes(
    server, save: (step) => saveAll([edits, telling], (name) => name == step), onGone: _offer,
    forget: (step) {
      edits.forget(step);
      telling.forget(step);
    },
  );
  late final turns = Turns(send: (step, name, value) => changes.send(Change.turn(step, name, value)), say: say);
  late final Charting charting = Charting(server, _viewsOf(_state.charts), say: say, onGone: (chart, id) {
    final title = titleOfChart(chart, charting.parts);
    _offerBack(id, [_plain('Deleted the chart '), _name(title), _plain('.')], [_name(title), _plain(' is back.')], idOf(chart.name));
  });
  late final placing = Placing(server);
  late final colouring = Colouring(server, say: say);
  late final trying = Trying(server, _triesOf(_state), say: say);
  late final viewing = Viewing(server, _viewsOf(_state.views), say: say);
  late final closer = Closer(() => then == null ? server : history.server);

  /// How the sides stand now: around the cards, or around what somebody looks closer at.
  Arranging get room => closer.isOpen ? closer.arrangingWith(hasTerminal: hasTerminal) : arranging;

  /// Lets a result fill the middle, or the first one that can.
  void lookCloser(String name, [String? result]) {
    final step = cards.byName[name];
    if (step == null || lookable(step, result) == null) return;
    if (name != this.step?.name) goTo(name);
    unawaited(closer.open(step, result: result));
  }

  late final pictures = CardPictures(), _picturesThen = CardPictures();

  /// Nothing while the terminal is switched off.
  ShellScreen? get shell => hasTerminal ? _shell ??= ShellScreen(server) : null;
  ShellScreen? _shell;

  final _heard = <ChangeNotifier>[];
  void _hearAll(List<ChangeNotifier> all) {
    for (final one in all) {
      _heard.add(one);
      one.addListener(_again);
    }
  }

  static List<View> _viewsOf(List<Json> all) => [for (final one in all) View(one)];
  static List<Try> _triesOf(Project state) => [for (final one in state.tries) Try(one)];
  static Word _plain(String text) => (text: text, isName: false);
  static Word _name(String text) => (text: text, isName: true);

  void say(String? words) => isGone ? null : toasts.say(words);
  void _sayAround(String? words) => isGone ? null : around.say(words);

  /// Code of a step that is gone holds up nothing. It is still there if the step comes back.
  bool _isHere(String step) => _good?.steps?.any((one) => one.name == step) ?? false;

  Future<String?> _saveTyped() => saveAll([edits, telling], _isHere);

  /// Waits until the project file has all changes. Gives why one was refused, or nothing.
  Future<String?> settled() async {
    final refused = await turns.settled();
    return await changes.settled() ?? refused;
  }

  Future<List<String>> _saveForRun() async {
    if (await settled() case final why?) throw Refusal('trouble', 'A change was refused, so nothing ran. ${large(why)}.');
    return [for (final step in await edits.flush()) if (_isHere(step)) step];
  }

  // What shows.

  /// The step that shows as it is on the cards, with the values as they will be.
  Project get shown => _shown!;
  Project? _shown;
  Cards _now = _none, _then = _none;
  Then? get then => history.then;

  /// What the cards and the tabs of a step show.
  Cards get cards => then == null ? _now : _then;
  Map<String, ui.Image> get picturesNow => then == null ? pictures.images : _picturesThen.images;
  Map<String, Offset> get places => then == null ? placing.places : _placesThen;
  Map<String, Offset> _placesThen = const {};
  Map<Wire, String> get colours => then == null ? colouring.colours : _coloursThen;
  Map<Wire, String> _coloursThen = const {};
  Map<String, String> get stories => _stories;
  Map<String, String> _stories = const {};

  /// Whether the project has mistakes since the cards were like this.
  bool get isOld => _state.steps == null;

  /// Nobody knows its cards, only that there is a mistake.
  bool get isBare => isOld && then == null && shown.steps == null;

  final _heights = <String, double>{};

  /// A chart was drawn, and this is how high it wants to be.
  void setHeight(String id, double pixels) {
    final height = heightFor(pixels);
    // Nothing on a board that does not show has a size.
    if (height <= 0 || _heights[id] == height) return;
    _heights[id] = height;
    _again();
  }

  /// What the core says now.
  set state(Project next) {
    _put(next);
    tell();
  }

  void _put(Project next) {
    _isPutting = true;
    _state = next;
    if (next.steps != null) _good = withElsewhere(next);
    runs.state = next;
    proposing.proposals = Proposals(next.proposals);
    charting.charts = _viewsOf(next.charts);
    trying.tries = _triesOf(next);
    viewing.views = _viewsOf(next.views);
    turns.show(_good?.steps ?? const [], next.looks);
    _isPutting = false;
    _look();
  }

  /// While all of them get the new state, only the last one has to be heard.
  bool _isPutting = false;

  /// Where a card is changes nothing about it, and neither does the colour of a wire.
  void _onMoved() => _isPutting || isGone ? null : tell();

  void _again() {
    if (_isPutting || isGone) return;
    _look();
    tell();
  }

  /// Works out what shows. Cards and wires that say the same stay the same, so the canvas draws
  /// only what changed.
  void _look() {
    _isPutting = true;
    final seen = _good ?? _state, steps = seen.steps ?? const <Step>[], turned = turns.apply(steps);
    _shown = identical(turned, steps) ? seen : Project({...seen.json, 'steps': [for (final step in turned) step.json]});
    _now = _cardsOf(_shown!, charting.charts, pictures, _now, marks: marksOf(proposing.all));
    pictures.show(_now.steps, server);
    placing.show(_shown!, _now.cards, _now.wires);
    colouring.show(_shown!);
    final then = this.then;
    if (then != null) {
      _then = _cardsOf(then, _viewsOf(then.charts), _picturesThen, _then, isThen: true);
      _picturesThen.show(_then.steps, history.server);
      _placesThen = placesOf(then, _then.cards, _then.wires);
      _coloursThen = coloursIn(then);
    } else if (_then != _none) {
      _then = _none;
      _picturesThen.show(const [], server);
    }
    // While there are mistakes, the stories are newer than the steps.
    _stories = beginningsOf(then ?? Project({..._shown!.json, 'stories': _state.json['stories']}));
    _settle();
    closer.follow(step);
    _isPutting = false;
  }

  /// The cards of the steps, and all that they were made from. When the core says the same again, they stay.
  final _made = <CardPictures, ({List<Step> steps, String? heaviest, Map<String, ui.Image> images, List<Card> cards})>{};

  Cards _cardsOf(Project state, List<View> charts, CardPictures pictures, Cards before, {bool isThen = false, Map<String, String> marks = const {}}) {
    final steps = state.steps ?? const <Step>[], byName = {for (final step in steps) step.name: step}, heaviest = state.overall?.heaviest?.step;
    final last = _made[pictures], isSame = last != null && last.heaviest == heaviest && identical(last.images, pictures.images) && sayTheSame(steps, last.steps);
    final made = isSame ? last.cards : [for (final step in steps) cardOf(step, byName, heaviest, pictures.nameOf)];
    _made[pictures] = (steps: steps, heaviest: heaviest, images: pictures.images, cards: made);
    Card card(Card drawn) {
      final name = drawn.name, card = opened.names.contains(name) && drawn.knobs.isNotEmpty ? drawn.copy(isOpen: true) : drawn;
      // Nobody weighs what does not run any more.
      return isThen ? card.copy(hasGrade: false) : marks[name] == null ? card : card.copy(mark: marks[name]);
    }

    return (
      steps: steps, byName: byName,
      cards: _sameOf(before.cards, [for (final one in made) card(one), ...cardsOfCharts(charts, charting.parts, _heights)]),
      wires: _sameOf(before.wires, [...wiresOf(state), ...wiresOfCharts(charts, steps)]),
    );
  }

  static List<T> _sameOf<T>(List<T> before, List<T> next) {
    late final known = {for (final one in before) one: one};
    // Most are where they were. Looking for the others takes longer.
    final all = [for (final (i, one) in next.indexed) i < before.length && before[i] == one ? before[i] : known[one] ?? one];
    return all.length == before.length && all.indexed.every((one) => identical(one.$2, before[one.$1])) ? before : all;
  }

  // Which step it is about.

  String? _clicked;

  /// A step that is on its way: a new one, or one that gets another name.
  ({String name, String? tab})? _next;

  /// The panel is about the step that feeds a chart. After the chart is gone, it stays with that.
  String? _fed;
  String? _seenOf;
  OpenTabs _seen = (picked: const [], before: const []);

  List<View> get _chartsNow => then == null ? charting.charts : _viewsOf(then!.charts);

  /// The chart that stands on this card.
  View? chartNamed(String? id) => id == null ? null : _chartsNow.where((chart) => idOf(chart.name) == id).firstOrNull;
  bool get _isNextThere => _next != null && (cards.byName.containsKey(_next!.name) || chartNamed(_next!.name) != null);
  String? get _wanted => _isNextThere ? _next!.name : _clicked;

  /// The chart that is chosen, or nothing.
  View? get chart => chartNamed(_wanted);

  /// What is chosen on the canvas.
  String? get chosen => _isUnchosen ? null : chart != null ? _wanted : step?.name;

  /// Somebody clicked beside all cards. The panel goes on with the last one, which may have something half typed.
  bool _isUnchosen = false;
  void unchoose() {
    _isUnchosen = true;
    tell();
  }

  /// The step that the panel is about.
  Step? get step => cards.byName[_fed] ?? cards.byName[_firstOf(shown)] ?? cards.byName[_firstOf(then ?? shown)];

  /// Many parts of the board ask for the step in one frame, and a project never changes. So it is looked for once for each.
  static final _firsts = Expando<({String? name})>();
  static String? _firstOf(Project state) => (_firsts[state.json] ??= (name: firstOf(state))).name;

  void _settle() {
    final wanted = _wanted, chart = this.chart, own = cards.byName.containsKey(wanted) ? wanted : null;
    _fed = (chart != null ? stepOfChart(chart, cards.steps) : own) ?? _fed;
    final name = step?.name;
    if (_seenOf == name) return;
    _seen = _seenOf == null ? _seen : nextStep(_seen, _isNextThere ? _next!.tab : null);
    _seenOf = name;
  }

  /// Which tabs come first in an area.
  List<String> get order => [...orderOf(_seen, isFailed: step?.standing.is_ == 'failed'), if (isBare) 'History'];

  void pick(String tab, List<String> tabs) {
    shell?.takesFocus = tab == 'Terminal';
    _seen = picking(_seen, tab, tabs);
    tell();
  }

  /// Around the data there are only a few tabs. For another one, the cards come back.
  void _backFor(String tab) {
    if (closer.isOpen && tabsWith(room.areas, tab).isEmpty) closer.close();
  }

  /// Opens a tab of the project, also if the panel is hidden.
  void showOfProject(String tab) {
    _backFor(tab);
    room.show(tab);
    pick(tab, tabsWith(room.areas, tab));
  }

  /// Shows a tab of a step. In the panel, a hidden one stays hidden.
  void open(String name, String tab) {
    _backFor(tab);
    if (name == step?.name) return pick(tab, [tab]);
    shell?.takesFocus = false;
    goTo(name, tab);
  }

  void showTab(String name, String tab) {
    _backFor(tab);
    room.show(tab);
    open(name, tab);
  }

  /// Goes to a step or a chart as soon as it is there.
  void goTo(String name, [String? tab]) {
    _isUnchosen = false;
    _next = (name: name, tab: tab);
    _settle();
    tell();
  }

  /// Somebody clicked a card.
  void choose(String name) {
    _isUnchosen = false;
    if (charting.draft != null && charting.draft!.chart == null) charting.drop();
    // Going somewhere else is no answer, so nothing runs.
    if (runs.open != null) runs.close();
    shell?.takesFocus = false;
    _seen = onlyOfStep(_seen);
    _next = null;
    _clicked = name;
    _settle();
    tell();
  }

  // What one can do.

  /// The run button of the step. Nothing if it cannot run now.
  ({String words, bool isOff, void Function() start})? get runThis {
    final step = this.step, run = _state.run, isFree = then == null && !isOld && !_state.isRunningElsewhere && (run == null || run.isLight);
    final words = step == null || !isFree ? null : runWords(shown, step.name);
    return words == null ? null : (words: words, isOff: runs.isSending, start: () => unawaited(runs.start(step!.name)));
  }

  /// Sends a change. Gives why it was refused, or nothing.
  Future<String?> send(Change change, {String? from, Offset? at}) async {
    final before = shown, why = await changes.send(change, from == null || at == null ? null : saidOf(placing.beside(from, at)));
    if (why == null && change.does == 'rename') {
      final to = change.name!;
      opened.rename(change.step, to);
      goTo(to, 'Setup');
      say(leftOf(before.wires, before.steps, change.step));
    }
    return why;
  }

  Future<void> tellOf(Change change) async => say(await send(change));

  void _offer(Change change, int id) {
    final isData = change.does == 'delete' && cards.byName[change.step]?.kind == 'data';
    _offerWords(id, goneOf(change, isData: isData), backOf(change), change.does == 'delete' ? change.step : null);
  }

  /// The way back after a delete. `card` is what is chosen when it is there again.
  void _offerWords(int id, String? words, String back, String? card, {bool hasOffer = true}) {
    if (isGone) return;
    toasts.say(words, offer: !hasOffer ? null : (words: 'Undo', act: () => unawaited(_back(id, card, () => toasts.say(back), (why) => _offerWords(id, why, back, card)))));
  }

  void _offerBack(int id, List<Word> words, List<Word> back, String card) {
    if (isGone) return;
    toasts.sayOf(words, offer: (words: 'Undo', act: () => unawaited(_back(id, card, () => toasts.sayOf(back), (why) => _offerBack(id, [_plain(why)], back, card)))));
  }

  Future<void> _back(int id, String? card, void Function() done, void Function(String why) again) async {
    final no = await changes.undo(id);
    if (isGone) return;
    if (no != null) return no.isOver ? say(sentence(no.why)) : again(sentence(no.why));
    if (card != null) goTo(card);
    done();
  }

  // The small windows on the board.

  BoardMenu? _menu;
  BoardMenu? get menu => _menu;
  set menu(BoardMenu? next) {
    _menu = next;
    tell();
  }

  /// What a chart can draw of the result where a wire was pulled.
  Drawable? drawableAt(Start from) {
    final many = cards.byName[from.step]?.results.length ?? 0, name = many == 1 ? from.step : '${from.step}.${from.result}';
    return drawable(cards.steps).where((source) => source.name == name).firstOrNull;
  }

  bool isChoiceAt(Start? from) => from != null && cards.byName[from.step] != null && isChoice(cards.byName[from.step]!);

  /// A wire was let go on a card.
  void connect(Start from, String to, Offset at) => isChoiceAt(from)
      ? menu = (is_: 'when', from: from, to: to, at: at) : unawaited(tellOf(Change.connect(to, (step: from.step, result: from.result))));

  /// On an empty place. What is there can be looked at. Of a step that did not run, nobody knows
  /// the columns.
  void pull(Start from, Offset at) {
    final source = drawableAt(from), own = source == null ? null : sourceOf(source.name, cards.steps);
    menu = (is_: own != null && isThere(own) ? 'chart' : 'step', from: from, to: null, at: at);
  }

  /// Which answer of a choice lets a step run.
  Future<String?> pickAnswer(Start from, String to, String answer) async {
    final why = await send(Change.connect(to, (step: from.step, result: answer)));
    if (why == null && !isGone) menu = null;
    return why;
  }

  void cut(Wire wire) => unawaited(tellOf(Change.disconnect(wire.to, input: wire.input, from: (step: wire.from, result: wire.input == null ? wire.label : wire.result))));

  /// A new step or new data from the menu, which goes away when it is done.
  Future<String?> add(Change change, String name, String tab) async {
    final menu = _menu, why = await send(change, from: menu?.from?.step, at: menu?.at);
    if (why != null || isGone) return why;
    _menu = null;
    shell?.takesFocus = false;
    goTo(name, tab);
    return null;
  }

  /// Where a new chart goes, if a wire was pulled for it.
  Json? get _placeOfChart => switch (_menu) { (:final from?, :final at?, is_: _, to: _) => saidOf(placing.beside(from.step, at, isChart: true)), _ => null };

  Future<String?> addChart(Json shows) async {
    final (:id, :why) = await charting.add(Shows({...nothingShown.json, ...shows}), _placeOfChart);
    if (why != null || isGone) return why;
    _menu = null;
    goTo(id!);
    return null;
  }

  /// One that needs something before it can be drawn. The panel asks for it.
  void beginChart(Show show) {
    charting.begin({'show': show.json}, _placeOfChart);
    menu = null;
  }

  void changeChart(View chart) {
    charting.change(chart);
    goTo(idOf(chart.name));
  }

  /// Whether the form for the chart takes the place of the largest area.
  bool get isDrafting => switch (charting.draft) { null => false, final draft => then == null && (draft.chart == null || _wanted == idOf(draft.chart!)) };

  Future<String?> saveChart() async {
    final (:id, :why) = await charting.save();
    if (why == null && id != null) goTo(id);
    return why;
  }

  // Before its tab closes.

  ({Undecided open, Completer<bool> answer})? _undecided;
  Undecided? get undecided => _undecided?.open;
  void decide({required bool isKept}) => _undecided?.answer.isCompleted ?? true ? null : _undecided!.answer.complete(isKept);

  /// Both versions are in a tab of the step as it is now.
  void compareUndecided() {
    final open = undecided;
    decide(isKept: false);
    if (open == null) return;
    if (then != null) history.leave();
    if (runs.open != null) runs.close();
    trying.close();
    showTab(open.step, open.tab);
  }

  /// What the user knows that is lost with the tab.
  String? _warned;

  /// Saves what was typed, and asks about what needs an answer after `show`. Gives whether the tab
  /// can close.
  Future<bool> leave(void Function() show) async {
    while (true) {
      if (await settled() != null) {
        // Its reason is on the page of the project.
        show();
        return false;
      }
      await Future.wait([edits.flush(), telling.flush()]);
      if (isGone) return true;
      final open = [
        for (final one in [edits, telling]) for (final MapEntry(:key, :value) in one.undecided().entries) (step: key, tab: one.what == 'code' ? 'Code' : 'Story', edit: value),
      ].where((one) => _isHere(one.step)).firstOrNull;
      if (open == null) break;
      show();
      final answer = Completer<bool>();
      _undecided = (open: open, answer: answer);
      tell();
      final isKept = await answer.future;
      _undecided = null;
      tell();
      if (!isKept) return false;
    }
    final lost = await _saveTyped() ?? await trying.flush(), isKnown = lost == null || lost == _warned;
    _warned = isKnown ? null : lost;
    if (isKnown) return true;
    show();
    _sayAround('$lost To close the tab without it, click × again.');
    return false;
  }

  @override
  void dispose() {
    // Another window can close the tab too, and then nobody answers any more.
    decide(isKept: false);
    isTelling.removeListener(_again);
    for (final one in _heard) {
      one.removeListener(_again);
    }
    super.dispose();
    for (final one in [placing..removeListener(_onMoved), colouring..removeListener(_onMoved), ..._heard.reversed]) {
      one.dispose();
    }
    _shell?.dispose();
    edits.dispose();
    telling.dispose();
    toasts.dispose();
    around.dispose();
  }
}
