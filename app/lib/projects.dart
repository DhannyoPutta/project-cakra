// All of the app below its frame: the tabs on top, and below them the project that shows. Two can
// stand next to each other.

import 'dart:async';

import 'package:flutter/widgets.dart';

import 'core/door.dart';
import 'core/server.dart';
import 'hold.dart';
import 'look/theme.dart';
import 'look/wear.dart';
import 'parts/menu.dart';
import 'parts/message.dart';
import 'parts/panel.dart';
import 'parts/popup.dart';
import 'parts/toast.dart';
import 'state.dart';
import 'tabs/leaving.dart';
import 'tabs/row.dart';
import 'tabs/sides.dart';
import 'tabs/tab_row.dart';
import 'tabs/window_row.dart' show WindowRow;

/// Saves what was typed in a project, and asks about what needs an answer after `show`. Gives
/// whether its tab can close.
typedef Leave = Future<bool> Function(VoidCallback show);

/// What the core says about all projects. It follows those that show.
class Following extends ChangeNotifier {
  Following(this.door, {String? sides, this.keep}) : _sides = readSides(sides) {
    _follow();
  }

  final Door door;

  /// Hears of other sides, as a text to begin with the next time.
  final void Function(String sides)? keep;

  TabsRow? _row;
  Sides _sides;
  final _states = <int, Project>{};
  String? _lost;
  Signal _signal = Signal();
  List<int> _shown = const [];

  TabsRow? get row => _row;
  Sides get sides => _sides;
  Project? stateOf(int at) => _states[at];

  /// Why nothing comes from the core any more.
  String? get lost => _lost;

  void _follow() {
    _signal.abort();
    final signal = _signal = Signal();
    _shown = [for (final side in _sides.all) side.on];
    unawaited(follow(door, _shown, signal).forEach((news) {
      if (!signal.isOver) _hear(news);
    }));
  }

  void _hear(News news) {
    if (news is LostNews) {
      _lost = news.why;
      // What ran has ended with it. If it is only slow, it says all of it again.
      _states.updateAll((_, state) => withoutRun(state));
      if (_row case final row?) _row = withoutRuns(row);
      return notifyListeners();
    }
    _lost = null;
    switch (news) {
      case RowNews(:final row):
        final next = TabsRow(row), open = {for (final tab in next.tabs) tab.at};
        final now = settled(_sides, _row, next);
        _row = next;
        // One that opens again starts anew.
        _states.removeWhere((at, _) => !open.contains(at));
        _change(now);
      case StateNews(:final at, :final state):
        _states[at] = state;
      case RunNews(:final at, :final run):
        if (_states[at] case final state?) _states[at] = withRun(state, run);
      case LostNews():
    }
    notifyListeners();
  }

  void _change(Sides next) {
    _sides = next;
    keep?.call(textOf(next));
    // Only another project is a reason to listen anew.
    if (_shown.join(' ') != [for (final side in next.all) side.on].join(' ')) _follow();
  }

  set sides(Sides next) {
    if (textOf(next) == textOf(_sides)) return;
    _change(next);
    notifyListeners();
  }

  @override
  void dispose() {
    _signal.abort();
    super.dispose();
  }
}

/// `build` gives the inside of a project. It stays as long as its tab is open.
typedef BuildProject = Widget Function(int at, Project state, {required bool isUnderTab, required bool isShown});

class Projects extends StatefulWidget {
  const Projects({super.key, required this.following, required this.wearing, required this.leaving, required this.build, this.chooseFolder, this.onNew, this.start});

  final Following following;
  final Wearing wearing;

  /// Each project that is open puts in here what it does before its tab closes.
  final Map<int, Leave> leaving;
  final BuildProject build;

  /// Lets the user choose a folder with the window that the system has for that, and opens it.
  final Future<void> Function()? chooseFolder;

  /// Opens the small window for a new project.
  final VoidCallback? onNew;

  /// What shows while no project is open.
  final WidgetBuilder? start;

  @override
  State<Projects> createState() => ProjectsState();
}

typedef _Held = ({String words, Offset at, String? to});
typedef _Menu = ({ProjectTab tab, FocusNode opener, Offset? at});

class ProjectsState extends State<Projects> {
  final toasts = Toasts();
  final _hold = Hold(), _held = ValueNotifier<_Held?>(null), _nodes = <int, FocusNode>{}, _bodies = <int, GlobalKey>{}, _closing = <int>{};
  _Menu? _menu;

  Following get _following => widget.following;

  @override
  void initState() {
    super.initState();
    _following.addListener(_hear);
  }

  @override
  void didUpdateWidget(Projects old) {
    super.didUpdateWidget(old);
    if (old.following == _following) return;
    old.following.removeListener(_hear);
    _following.addListener(_hear);
  }

  @override
  void dispose() {
    _answer(isLeft: false);
    _following.removeListener(_hear);
    _hold.dispose();
    _held.dispose();
    toasts.dispose();
    for (final node in _nodes.values) {
      node.dispose();
    }
    super.dispose();
  }

  void _hear() => setState(() {
    // It is done, so there is nothing to ask any more, and whoever waited for it can look at it.
    if (_running.isEmpty && _busy.isEmpty) _answer(isLeft: false);
    final open = {for (final tab in _following.row?.tabs ?? const <ProjectTab>[]) tab.at};
    _bodies.removeWhere((at, _) => !open.contains(at));
    for (final at in _nodes.keys.where((at) => !open.contains(at)).toList()) {
      final node = _nodes.remove(at)!;
      // Its tab is still there until the next frame.
      WidgetsBinding.instance.addPostFrameCallback((_) => node.dispose());
    }
    // The project closed, or it is the only one now.
    if (_menu case final menu? when waysOf(_following.sides, menu.tab.at).isEmpty) _menu = null;
  });

  FocusNode _focusOf(int at) => _nodes[at] ??= FocusNode();
  void _change(Sides Function(Sides sides) how) => _following.sides = how(_following.sides);

  /// Also when the window closes: gives whether nothing is lost with it.
  Future<bool> leaveAll() async {
    for (final MapEntry(:key, :value) in widget.leaving.entries.toList()) {
      if (!await value(() => _change((sides) => showing(sides, key)))) return false;
    }
    return _leaveRuns();
  }

  /// Waits for an answer while something runs that would stop with the window.
  Completer<bool>? _leaving;

  /// The projects in whose terminal a program ran when the window was about to close.
  List<String> _busy = const [];
  List<String> get _running => _following.row?.running ?? const [];
  void _answer({required bool isLeft}) => _leaving?.isCompleted ?? true ? null : _leaving!.complete(isLeft);

  Future<bool> _leaveRuns() async {
    final busy = await busyNow() ?? const <String>[];
    if (!mounted || _running.isEmpty && busy.isEmpty) return true;
    _busy = busy;
    final leaving = Completer<bool>();
    setState(() => _leaving = leaving);
    final isLeft = await leaving.future;
    _busy = const [];
    if (mounted) setState(() => _leaving = null);
    return isLeft;
  }

  /// The projects in whose terminal a program runs. Only the core knows it, and it does not tell when that changes. Null if it does not answer.
  Future<List<String>?> busyNow() async {
    if (_following.lost != null) return null;
    if (!(_following.row?.hasTerminal ?? false)) return const [];
    try {
      final said = await _following.door.get('/api/terminals').timeout(const Duration(seconds: 2));
      return [for (final one in said['busy'] as List) titleOf(Project(one))];
    } on Object {
      return null;
    }
  }

  Future<void> _close(ProjectTab tab) async {
    void show() => _change((sides) => showing(sides, tab.at));
    // It asks already.
    if (!_closing.add(tab.at)) return show();
    try {
      final leave = widget.leaving[tab.at];
      if (leave != null && !await leave(show)) return;
      // The answer can have taken a while.
      final isRunning = _following.row?.tabs.any((one) => one.at == tab.at && one.is_ == 'running') ?? false;
      await closeTab(_following.door, tab.at);
      if (mounted) toasts.say(isRunning ? '${tab.title} is still running. Press + to open it again.' : null);
    } on Object catch (error) {
      if (mounted) toasts.say(wordsOf(error));
    } finally {
      _closing.remove(tab.at);
    }
  }

  void _move(int at, String to) {
    setState(() => _menu = null);
    if (_following.row case final row?) _change((sides) => put(sides, at, to, row));
    // The tab gets the keyboard when it is there.
    WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _nodes[at]?.requestFocus() : null);
  }

  void _take(PointerDownEvent event, ProjectTab tab) {
    final ways = waysOf(_following.sides, tab.at);
    if (ways.isEmpty) return;
    final start = event.position;
    _hold.begin(
      event,
      move: (event) {
        if (_held.value == null && (event.position - start).distance < unsteady) return;
        final box = context.findRenderObject()! as RenderBox, at = box.globalToLocal(event.position);
        _held.value = (words: tab.title, at: at, to: goalOf(ways, x: at.dx, y: at.dy, width: box.size.width, high: TabRow.height));
      },
      drop: () => switch (_held.value?.to) { final to? => _move(tab.at, to), _ => null },
      end: () => _held.value = null,
    );
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), row = _following.row, lost = _following.lost, sides = _following.sides;
    final waiting = Text('Looking at the project…', style: look.words(colour: look.colours.soft)), hasTop = _leaving != null || lost != null || row == null;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.m, children: [
      if (hasTop) const WindowRow(),
      if (_leaving != null)
        LeavingRun(running: _running, busy: _busy, onClose: () => _answer(isLeft: true), onStay: () => _answer(isLeft: false)),
      if (lost != null) Message(kind: 'note', isSaid: true, child: Text(lost)),
      if (row != null) Expanded(child: _all(row, sides, waiting, isTop: !hasTop)) else if (lost == null) waiting,
    ]);
  }

  /// `isTop` if nothing stands above the tabs.
  Widget _all(TabsRow row, Sides sides, Widget waiting, {required bool isTop}) {
    final tabs = row.tabs, ends = endsOf(tabs);
    // Without any project, the + is still there.
    final all = sides.all.isEmpty ? const <Side>[(tabs: [], on: 0)] : sides.all;
    final opening = (door: _following.door, say: toasts.say, wearing: widget.wearing, chooseFolder: widget.chooseFolder, onNew: widget.onNew);
    void use(int index) => _change((sides) => using(sides, index));
    Widget side(int index) {
      final (tabs: own, :on) = all[index];
      return Listener(
        onPointerDown: (_) => use(index),
        child: Focus(
          canRequestFocus: false, skipTraversal: true, onFocusChange: (hasFocus) => hasFocus ? use(index) : null,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            TabRow(
              tabs: [for (final tab in tabs) if (own.contains(tab.at)) tab], ends: ends, at: on, isFirst: isTop && index == 0, isLast: isTop && index == all.length - 1,
              opening: opening, focusOf: _focusOf,
              onChoose: (at) => _change((sides) => showing(sides, at)), onClose: (tab) => unawaited(_close(tab)), onTake: _take,
              onMenu: (opener, at, tab) => waysOf(sides, tab.at).isEmpty ? null : setState(() => _menu = (tab: tab, opener: opener, at: at)),
            ),
            Expanded(child: tabs.isEmpty ? widget.start?.call(context)
                ?? Align(alignment: Alignment.topCenter, child: Panel(child: SizedBox(width: double.infinity, child: Text('No project is open. Press + to open one.', style: _soft(context)))))
                : Stack(fit: StackFit.expand, children: [
                    // The others are there too, as they were left. With a key of its own, none begins anew on the other side.
                    for (final tab in tabs)
                      if (own.contains(tab.at)) _body(tab, isShown: tab.at == on, isUnderTab: own.firstOrNull == tab.at, waiting: waiting),
                  ])),
          ]),
        ),
      );
    }

    final menu = _menu;
    return Stack(children: [
      Positioned.fill(child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.m, children: [for (final (i, _) in all.indexed) Expanded(key: ValueKey(i), child: side(i))])),
      Positioned.fill(child: ValueListenableBuilder(
        valueListenable: _held,
        builder: (context, held, _) => held == null ? const SizedBox() : IgnorePointer(child: Stack(children: [
          if (held.to case final to?)
            Positioned.fill(child: FractionallySizedBox(alignment: to == 'left' ? Alignment.centerLeft : Alignment.centerRight, widthFactor: 0.5, child: Target('On the $to'))),
          Positioned(left: held.at.dx + 12, top: held.at.dy + 10, child: InHand(held.words)),
        ])),
      )),
      if (menu != null)
        Popup(
          title: menu.tab.title, opener: menu.opener, at: menu.at, onClose: () => setState(() => _menu = null),
          children: [for (final to in waysOf(sides, menu.tab.at)) Item('Show on the $to', onPress: () => _move(menu.tab.at, to))],
        ),
      Positioned.fill(child: Toast(toasts)),
    ]);
  }

  TextStyle _soft(BuildContext context) => Look.of(context).words(colour: Look.of(context).colours.soft);

  Widget _body(ProjectTab tab, {required bool isShown, required bool isUnderTab, required Widget waiting}) {
    final state = _following.stateOf(tab.at);
    return Offstage(
      key: _bodies[tab.at] ??= GlobalKey(), offstage: !isShown,
      child: TickerMode(enabled: isShown, child: ExcludeFocus(
        excluding: !isShown,
        child: Semantics(container: true, explicitChildNodes: true, label: tab.title, child: state == null
            ? Align(alignment: Alignment.topCenter, child: Panel(isUnderTab: isUnderTab, child: SizedBox(width: double.infinity, child: waiting)))
            : widget.build(tab.at, state, isUnderTab: isUnderTab, isShown: isShown)),
      )),
    );
  }
}
