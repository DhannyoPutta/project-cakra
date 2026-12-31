// The cards and the tabs of a step share the room. Each tab can be dragged next to an area or into
// its row, the lines between the areas can be dragged too, and each area can be folded. Everything
// also works with the keyboard, the moving through a small menu.

import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../hold.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/press.dart';
import '../parts/scrolled.dart';
import 'areas.dart';
import 'arranging.dart';
import 'move_menu.dart';

/// What an area needs for its row.
class BarOf {
  const BarOf._({
    required this.tabs, required this.fold, required this.side, required this.onPointerDown, required this.onOpen, required this.onTakeTab,
    required this.onMenu, required this.focusOf, required this.buttons, Iterable<FocusNode> nodes = const [],
  }) : _nodes = nodes;

  /// The row of a project without cards. There is nothing beside it, so it cannot be moved. Whoever
  /// makes one keeps it, and ends it with `dispose`.
  factory BarOf.ofProjectOnly() {
    final nodes = {for (final tab in ofProject) tab: FocusNode()};
    return BarOf._(
      tabs: ofProject, fold: null, side: 'bottom', onPointerDown: null, onOpen: null, onTakeTab: (_, _) {}, onMenu: null, focusOf: (tab) => nodes[tab]!,
      buttons: (_) => const SizedBox.shrink(), nodes: nodes.values,
    );
  }

  final List<String> tabs;

  /// All that a step has is here, so the row begins with its name.
  bool get isOfStep => ofStep.every(tabs.contains);

  /// What is left of it while it is folded, a `rail` or a `row`. Nothing while it is open.
  final String? fold;

  /// Where it stands: `left`, `right`, `top` or `bottom`.
  final String side;

  /// For the row itself, which is taken to move all of its tabs, or pressed while it is folded.
  final PointerDownEventListener? onPointerDown;

  /// Opens it, with this tab or as it was.
  final void Function([String? tab])? onOpen;

  /// For each tab.
  final void Function(PointerDownEvent event, String tab) onTakeTab;
  final void Function(String tab, FocusNode opener, Offset? at)? onMenu;

  /// The keyboard goes with a tab that moves.
  final FocusNode Function(String tab) focusOf;

  /// At the end of the row. `open` is the tab that shows, which the menu is about.
  final Widget Function(String open) buttons;

  /// Only of a row that stands alone.
  final Iterable<FocusNode> _nodes;

  void dispose() {
    for (final node in _nodes) {
      node.dispose();
    }
  }
}

typedef _Taken = ({String words, Offset at, ({Goal goal, Rect box})? goal});
typedef _Menu = ({String tab, List<String> tabs, FocusNode opener, Offset? at});

class Areas extends StatefulWidget {
  const Areas({
    super.key, required this.arranging, required this.cards, required this.question, required this.openOf, required this.area, required this.onMoved,
  });

  /// The same in all projects.
  final Arranging arranging;
  final Widget cards;

  /// It has to be seen, also if the areas are hidden.
  final Widget? question;

  /// Which one of these tabs shows.
  final String Function(List<String> tabs) openOf;
  final Widget Function(BarOf bar) area;

  /// After a tab went somewhere else.
  final ValueChanged<String> onMoved;

  @override
  State<Areas> createState() => _AreasState();
}

class _AreasState extends State<Areas> {
  /// Several projects that show hear the same key. Only the first one does it, for all of them.
  static KeyEvent? _heard;

  final _room = GlobalKey(), _hold = Hold(), _taken = ValueNotifier<_Taken?>(null);
  final _tabs = <String, FocusNode>{}, _more = <int, FocusNode>{}, _folds = <int, FocusNode>{};

  /// What is in an area is only built again if something about it changed, not for each size.
  final _built = <int, ({Object of, Widget area})>{};
  var _known = <KnownArea>[];
  late Laid _now;
  Rect _box = Rect.zero;
  _Menu? _menu;

  /// What was pressed last at the end of a row. It does not take the row along.
  int? _onButtons;
  bool _isSeen = true;

  /// The areas as they show. A question needs one that is open.
  Part get _areas {
    final Arranging(:shown, :last) = widget.arranging;
    return fitting(widget.question != null && shown.isAllFolded ? folding(shown, (_) => false) : shown, _box, last ?? (widget.question == null ? null : 'Result'));
  }

  @override
  void initState() {
    super.initState();
    widget.arranging.addListener(_onNews);
    FocusManager.instance.addLateKeyEventHandler(_onKey);
  }

  @override
  void didUpdateWidget(Areas old) {
    super.didUpdateWidget(old);
    if (old.arranging != widget.arranging) {
      old.arranging.removeListener(_onNews);
      widget.arranging.addListener(_onNews);
    }
    _built.clear();
  }

  @override
  void dispose() {
    widget.arranging.removeListener(_onNews);
    FocusManager.instance.removeLateKeyEventHandler(_onKey);
    _hold.dispose();
    _taken.dispose();
    for (final node in [..._tabs.values, ..._more.values, ..._folds.values]) {
      node.dispose();
    }
    super.dispose();
  }

  void _onNews() {
    if (_areas.isAllFolded) _menu = null;
    // What had the keyboard can be gone now, so it goes to what brings it back.
    final at = FocusManager.instance.primaryFocus?.context, area = at?.findAncestorWidgetOfExactType<_Area>();
    if (area != null && at!.findAncestorStateOfType<_AreasState>() == this) {
      final isOpen = _now.leaves.any((leaf) => leaf.fold == null && leaf.tabs?.first == area.tabs.first);
      if (isOpen && tabsFolded(_areas).contains(area.tabs.first)) _focusNext(_folds[area.id]!);
    }
    setState(() {});
  }

  void _focusNext(FocusNode node) => WidgetsBinding.instance.addPostFrameCallback((_) => mounted && node.context != null ? node.requestFocus() : null);

  FocusNode _focusOf(String tab) => _tabs[tab] ??= FocusNode();

  KeyEventResult _onKey(KeyEvent event) {
    final keys = HardwareKeyboard.instance, arranging = widget.arranging, letter = event.character;
    if (event is! KeyDownEvent || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final side = letter == '[' ? 'left' : letter == ']' ? 'right' : null;
    if (side == null && event.logicalKey != LogicalKeyboardKey.keyP) return KeyEventResult.ignored;
    // What it asks has to be seen. Another project can still fold its own.
    if (isTyping() || !_isSeen || widget.question != null || identical(_heard, event)) return KeyEventResult.ignored;
    if (side != null && !arranging.turnSide(side, _areas)) return KeyEventResult.ignored;
    _heard = event;
    if (side == null) arranging.turnAll();
    _setMenu(null);
    return KeyEventResult.handled;
  }

  void _setMenu(_Menu? menu) {
    if (menu != _menu) setState(() => _menu = menu);
  }

  void _move(List<String> tabs, String shown, Goal goal) {
    _setMenu(null);
    // What is folded for now stays so, also if all of it was.
    widget.arranging.place(moved(widget.arranging.areas, tabs, goal), shown);
    widget.onMoved(shown);
    _focusNext(_focusOf(shown));
  }

  Offset _pointIn(PointerEvent event) => (_room.currentContext!.findRenderObject()! as RenderBox).globalToLocal(event.position);

  void _take(PointerDownEvent event, List<String> tabs, String shown, String words) {
    ({Goal goal, Rect box})? goal;
    _hold.begin(event, move: (move) {
      if (_taken.value == null && (move.position - event.position).distance < unsteady) return;
      final at = _pointIn(move);
      goal = goalAt(_now, tabs, at);
      _setMenu(null);
      _taken.value = (words: words, at: at, goal: goal);
    }, drop: () {
      if (goal case final goal?) _move(tabs, shown, goal.goal);
    }, end: () => _taken.value = null);
  }

  BarOf _barOf(int id, List<String> tabs, String? fold, String side) {
    final more = _more[id] ??= FocusNode(), isFolded = fold != null, arranging = widget.arranging;
    final where = side == 'left' || side == 'right' ? 'the $side side' : 'the $side', key = switch (side) { _ when tabs.length == _everyTab => ' (P)', 'left' => ' ([)', 'right' => ' (])', _ => '' };
    void turn() {
      _setMenu(null);
      arranging.fold(tabs.first, isFolded: !isFolded);
    }

    return BarOf._(
      tabs: tabs, fold: fold, side: side, focusOf: _focusOf,
      onOpen: ([tab]) {
        turn();
        if (tab != null) _focusNext(_focusOf(tab));
      },
      onPointerDown: isFolded ? null : (event) => event.pointer == _onButtons ? null : _take(event, tabs, widget.openOf(tabs), tabs.join(', ')),
      onTakeTab: (event, tab) => _take(event, [tab], tab, tab),
      onMenu: (tab, opener, at) => _setMenu((tab: tab, tabs: tabs, opener: opener, at: at)),
      buttons: (open) => Listener(
        onPointerDown: (event) => _onButtons = event.pointer,
        // What folds it is next to the cards on both sides.
        child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, textDirection: side == 'right' ? TextDirection.rtl : TextDirection.ltr, children: [
          if (!isFolded) SignButton(
            words: 'Move $open', sign: Signs.more, isLow: true, isOpen: _menu?.tab == open, focus: more,
            onPress: () => _setMenu(_menu?.tab == open ? null : (tab: open, tabs: tabs, opener: more, at: null)),
          ),
          SignButton(
            words: '${isFolded ? 'Open' : 'Fold'} $where$key', sign: Signs.sides[side]!.line, solid: Signs.sides[side]!.solid, isLow: true,
            focus: _folds[id] ??= FocusNode(), onPress: turn,
          ),
        ]),
      ),
    );
  }

  Widget _areaOf(int id, List<String> tabs, String? fold, String side) {
    final of = (tabs.join(' '), fold, side, tabs.contains(_menu?.tab) ? _menu!.tab : null), old = _built[id];
    if (old != null && old.of == of) return old.area;
    final area = widget.area(_barOf(id, tabs, fold, side));
    _built[id] = (of: of, area: area);
    return area;
  }

  @override
  Widget build(BuildContext context) {
    _isSeen = Visibility.of(context);
    final least = max(lowest, leastOf(_areas).height);
    return LayoutBuilder(builder: (context, room) {
      _box = Offset.zero & Size(room.maxWidth, max(least, room.maxHeight.isFinite ? room.maxHeight : least));
      // Less room is only a part of what the board needs.
      return SingleChildScrollView(primary: false, child: SizedBox.fromSize(size: _box.size, child: _inRoom()));
    });
  }

  Widget _inRoom() {
    final Areas(:arranging, :cards, :question, :openOf) = widget;
    final areas = arranging.areas, shown = _areas, now = _now = laid(shown, _box);
    final all = [for (final leaf in now.leaves) ?leaf.tabs];
    _known = named(_known, [for (final tabs in all) (tabs: tabs, open: openOf(tabs))]);
    _built.removeWhere((id, _) => !_known.any((one) => one.id == id));
    final menu = _menu;
    // Whoever is asked something should not have to look for it.
    final asked = question == null ? null : largestOf(now);
    var i = 0;
    Widget of(Leaf leaf) {
      final tabs = leaf.tabs;
      if (tabs == null) return Positioned.fromRect(key: const ValueKey('cards'), rect: leaf.box, child: RepaintBoundary(child: cards));
      final id = _known[i++].id, isAsked = leaf == asked;
      return Positioned.fromRect(
        key: ValueKey(isAsked ? 'question' : id), rect: leaf.box,
        child: _Area(id: id, tabs: tabs, child: RepaintBoundary(child: isAsked ? question! : _areaOf(id, tabs, leaf.fold, leaf.side))),
      );
    }

    return Stack(key: _room, children: [
      for (final leaf in now.leaves) of(leaf),
      for (final edge in now.edges)
        Positioned.fromRect(key: ValueKey([...edge.path, 'after', edge.after].join(' ')), rect: edge.box, child: _Line(
          edge: edge, pointIn: _pointIn, onSize: (edge, size) => arranging.areas = foldedAs(resized(_areas, edge, size, _box), arranging.areas),
          onEven: () => arranging.areas = foldedAs(evened(_areas, edge, _box), arranging.areas),
        )),
      Positioned.fill(child: IgnorePointer(child: ValueListenableBuilder(valueListenable: _taken, builder: (_, taken, _) => taken == null
          ? const SizedBox.shrink()
          : Stack(clipBehavior: Clip.none, children: [
              if (taken.goal case (:final goal, :final box)) Positioned.fromRect(rect: box, child: Target(goalWords(goal))),
              Positioned(left: taken.at.dx + 12, top: taken.at.dy + 10, child: InHand(taken.words)),
            ])))),
      if (menu != null)
        Positioned(left: 0, top: 0, child: MoveMenu(
          tab: menu.tab, tabs: menu.tabs, opener: menu.opener, at: menu.at, others: [for (final tabs in all) if (!tabs.contains(menu.tab)) tabs],
          isUsual: isUsual(areas),
          onMove: (goal) => _move([menu.tab], menu.tab, goal), onClose: () => _setMenu(null),
          onReset: () {
            _setMenu(null);
            arranging.areas = usual();
            _focusNext(_focusOf(menu.tab));
          },
        )),
    ]);
  }
}

final _everyTab = tabs.length;

/// Says that something stands in an area, and not among the cards.
class _Area extends StatelessWidget {
  const _Area({required this.id, required this.tabs, required this.child});
  final int id;
  final List<String> tabs;
  final Widget child;

  @override
  Widget build(BuildContext context) => child;
}

/// The line between two parts, which can be moved.
class _Line extends StatefulWidget {
  const _Line({required this.edge, required this.pointIn, required this.onSize, required this.onEven});
  final Edge edge;
  final Offset Function(PointerEvent event) pointIn;
  final void Function(Edge edge, double size) onSize;
  final VoidCallback onEven;

  @override
  State<_Line> createState() => _LineState();
}

class _LineState extends State<_Line> {
  static const _perKey = 20.0, _long = 44.0, _thick = 3.0;

  final _hold = Hold(), _focus = FocusNode();
  bool _isOver = false, _isFocused = false, _isHeld = false;

  @override
  void dispose() {
    _hold.dispose();
    _focus.dispose();
    super.dispose();
  }

  bool get _isRow => widget.edge.way == 'row';
  double _along(Offset at) => _isRow ? at.dx : at.dy;

  void _take(PointerDownEvent event) {
    // As far from the pointer as it was when it was taken.
    final edge = widget.edge, first = _along(widget.pointIn(event)) - edge.size, onSize = widget.onSize;
    _focus.requestFocus();
    _hold.begin(event, move: (move) => onSize(edge, _along(widget.pointIn(move)) - first), end: () => mounted ? setState(() => _isHeld = false) : null);
    if (_hold.isHeld) setState(() => _isHeld = true);
  }

  void _by(double far) => widget.onSize(widget.edge, widget.edge.size + far);

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final (less, more) = _isRow ? (LogicalKeyboardKey.arrowLeft, LogicalKeyboardKey.arrowRight) : (LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowDown);
    final by = event.logicalKey == less ? -_perKey : event.logicalKey == more ? _perKey : null;
    if (by == null || event is KeyUpEvent) return KeyEventResult.ignored;
    _by(by);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final edge = widget.edge, colours = Look.of(context).colours;
    String said(double size) => '${size.round()}';
    return Semantics(
      container: true, slider: true, label: 'Size of the areas', value: said(edge.size),
      increasedValue: said(min(edge.most, edge.size + _perKey)), decreasedValue: said(max(edge.least, edge.size - _perKey)),
      onIncrease: () => _by(_perKey), onDecrease: () => _by(-_perKey),
      child: Focus(
        focusNode: _focus, onKeyEvent: _onKey,
        onFocusChange: (isFocused) => setState(() => _isFocused = isFocused && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
        child: MouseRegion(
          cursor: _isRow ? SystemMouseCursors.resizeLeftRight : SystemMouseCursors.resizeUpDown,
          onEnter: (_) => setState(() => _isOver = true), onExit: (_) => setState(() => _isOver = false),
          child: Listener(onPointerDown: _take, child: GestureDetector(
            behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onDoubleTap: widget.onEven,
            child: Center(child: CustomPaint(
              foregroundPainter: _isFocused ? RingPainter(colours.main, round: Shapes.roundWell, away: 0) : null,
              child: Container(
                width: _isRow ? _thick : _long, height: _isRow ? _long : _thick,
                decoration: BoxDecoration(color: _isOver || _isFocused || _isHeld ? colours.main : colours.tagEdge,
                    borderRadius: BorderRadius.circular(Shapes.roundWell)),
              ),
            )),
          )),
        ),
      ),
    );
  }
}
