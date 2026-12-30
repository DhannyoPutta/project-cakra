// The cards and the tabs of a step share the room. Each tab can be dragged next to an area or into
// its row, the lines between the areas can be dragged too, and all areas can be hidden. Everything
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
    required this.tabs, required this.isAlone, required this.isHidden, required this.onPointerDown, required this.onPress, required this.onTakeTab,
    required this.onMenu, required this.focusOf, required this.buttons, Iterable<FocusNode> nodes = const [],
  }) : _nodes = nodes;

  /// The row of a project without cards. There is nothing beside it, so it cannot be moved. Whoever
  /// makes one keeps it, and ends it with `dispose`.
  factory BarOf.ofProjectOnly() {
    final nodes = {for (final tab in ofProject) tab: FocusNode()};
    return BarOf._(
      tabs: ofProject, isAlone: true, isHidden: false, onPointerDown: null, onPress: null, onTakeTab: (_, _) {}, onMenu: null, focusOf: (tab) => nodes[tab]!,
      buttons: (_) => const SizedBox.shrink(), nodes: nodes.values,
    );
  }

  final List<String> tabs;

  /// There is no other one.
  final bool isAlone;

  /// Only the row shows. It says so by itself what brings the rest back.
  final bool isHidden;

  /// For the row itself, which is taken to move all of its tabs, or pressed while it is hidden.
  final PointerDownEventListener? onPointerDown;
  final VoidCallback? onPress;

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
  static const _hiddenId = 0;

  /// Several projects that show hear the same key. Only the first one does it, for all of them.
  static KeyEvent? _heard;

  final _room = GlobalKey(), _hold = Hold(), _taken = ValueNotifier<_Taken?>(null), _hide = FocusNode();
  final _tabs = <String, FocusNode>{}, _more = <int, FocusNode>{};

  /// What is in an area is only built again if something about it changed, not for each size.
  final _built = <int, ({Object of, Widget area})>{};
  var _known = <KnownArea>[];
  late Laid _now;
  Rect _box = Rect.zero;
  _Menu? _menu;

  /// What was pressed last at the end of a row. It does not take the row along.
  int? _onButtons;
  late bool _wasHidden = _isHidden;
  bool _isSeen = true;

  bool get _isHidden => widget.arranging.isHidden && widget.question == null;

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
    _afterHiding();
  }

  @override
  void dispose() {
    widget.arranging.removeListener(_onNews);
    FocusManager.instance.removeLateKeyEventHandler(_onKey);
    _hold.dispose();
    _taken.dispose();
    for (final node in [_hide, ..._tabs.values, ..._more.values]) {
      node.dispose();
    }
    super.dispose();
  }

  void _onNews() => setState(_afterHiding);

  /// What had the keyboard is gone now, so it goes to what brings it back.
  void _afterHiding() {
    if (_wasHidden == _isHidden) return;
    _wasHidden = _isHidden;
    if (_isHidden) _menu = null;
    final at = FocusManager.instance.primaryFocus?.context;
    if (at?.findAncestorWidgetOfExactType<_Area>() != null && at!.findAncestorStateOfType<_AreasState>() == this) _focusNext(_hide);
  }

  void _focusNext(FocusNode node) => WidgetsBinding.instance.addPostFrameCallback((_) => mounted && node.context != null ? node.requestFocus() : null);

  FocusNode _focusOf(String tab) => _tabs[tab] ??= FocusNode();

  void _toggle() {
    _setMenu(null);
    widget.arranging.isHidden = !widget.arranging.isHidden;
  }

  KeyEventResult _onKey(KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.keyP || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) {
      return KeyEventResult.ignored;
    }
    // What it asks has to be seen. Another project can still hide its own.
    if (isTyping() || !_isSeen || widget.question != null || identical(_heard, event)) return KeyEventResult.ignored;
    _heard = event;
    _toggle();
    return KeyEventResult.handled;
  }

  void _setMenu(_Menu? menu) {
    if (menu != _menu) setState(() => _menu = menu);
  }

  void _move(List<String> tabs, String shown, Goal goal) {
    _setMenu(null);
    widget.arranging.areas = moved(widget.arranging.areas, tabs, goal);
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

  BarOf _barOf(int id, List<String> tabs, {required bool isLast}) {
    final isAlone = tabs.length == _everyTab, isHidden = _isHidden, areas = widget.arranging.areas;
    // In a room with only the cards and all tabs, there is one other place that is of use.
    final other = areas.isSplit && areas.way == 'row' ? 'bottom' : 'right';
    final more = _more[id] ??= FocusNode();
    return BarOf._(
      tabs: tabs, isAlone: isAlone, isHidden: isHidden, focusOf: _focusOf, onPress: isHidden ? _toggle : null,
      onPointerDown: isHidden ? null : (event) => event.pointer == _onButtons ? null : _take(event, tabs, widget.openOf(tabs), tabs.join(', ')),
      onTakeTab: (event, tab) => _take(event, [tab], tab, tab),
      onMenu: (tab, opener, at) => _setMenu((tab: tab, tabs: tabs, opener: opener, at: at)),
      buttons: (open) => Listener(
        onPointerDown: (event) => _onButtons = event.pointer,
        child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
          if (!isHidden) SignButton(
            words: 'Move $open', sign: Signs.more, isLow: true, isOpen: _menu?.tab == open, focus: more,
            onPress: () => _setMenu(_menu?.tab == open ? null : (tab: open, tabs: tabs, opener: more, at: null)),
          ),
          if (!isHidden && isAlone) SignButton(
            words: 'Move to the $other', sign: other == 'right' ? Signs.toRight : Signs.toBottom, isLow: true,
            onPress: () => _move(tabs, open, (at: 'cards', side: other)),
          ),
          if (isHidden || isLast)
            SignButton(words: isHidden ? 'Show (P)' : 'Hide (P)', sign: isHidden ? Signs.show : Signs.hide, isLow: true, focus: _hide, onPress: _toggle),
        ]),
      ),
    );
  }

  Widget _areaOf(int id, List<String> tabs, {required bool isLast}) {
    final areas = widget.arranging.areas, of = (tabs.join(' '), isLast, _isHidden, areas.isSplit ? areas.way : '',
        tabs.contains(_menu?.tab) ? _menu!.tab : null);
    final old = _built[id];
    if (old != null && old.of == of) return old.area;
    final area = widget.area(_barOf(id, tabs, isLast: isLast));
    _built[id] = (of: of, area: area);
    return area;
  }

  @override
  Widget build(BuildContext context) {
    _isSeen = Visibility.of(context);
    final areas = widget.arranging.areas, least = _isHidden ? lowest : max(lowest, leastOf(areas).height);
    return LayoutBuilder(builder: (context, room) {
      _box = Offset.zero & Size(room.maxWidth, max(least, room.maxHeight.isFinite ? room.maxHeight : least));
      // Less room is only a part of what the board needs.
      return SingleChildScrollView(primary: false, child: SizedBox.fromSize(size: _box.size, child: _inRoom()));
    });
  }

  Widget _inRoom() {
    final Areas(:arranging, :cards, :question, :openOf) = widget;
    final areas = arranging.areas, isHidden = _isHidden, now = _now = isHidden ? laidHidden(_box) : laid(areas, _box);
    final all = [for (final leaf in now.leaves) ?leaf.tabs];
    if (!isHidden) {
      _known = named(_known, [for (final tabs in all) (tabs: tabs, open: openOf(tabs))]);
      _built.removeWhere((id, _) => !_known.any((one) => one.id == id));
    }
    final last = all.last, menu = _menu;
    // Whoever is asked something should not have to look for it.
    final asked = question == null ? null : largestOf(now);
    var i = 0;
    Widget of(Leaf leaf) {
      final tabs = leaf.tabs;
      if (tabs == null) return Positioned.fromRect(key: const ValueKey('cards'), rect: leaf.box, child: RepaintBoundary(child: cards));
      final id = isHidden ? _hiddenId : _known[i++].id;
      final isAsked = leaf == asked;
      return Positioned.fromRect(
        key: ValueKey(isAsked ? 'question' : id), rect: leaf.box,
        child: _Area(child: RepaintBoundary(child: isAsked ? question! : _areaOf(id, tabs, isLast: identical(tabs, last)))),
      );
    }

    return Stack(key: _room, children: [
      for (final leaf in now.leaves) of(leaf),
      for (final edge in now.edges)
        Positioned.fromRect(key: ValueKey([...edge.path, 'after', edge.after].join(' ')), rect: edge.box, child: _Line(
          edge: edge, pointIn: _pointIn, onSize: (edge, size) => arranging.areas = resized(arranging.areas, edge, size, _box),
          onEven: () => arranging.areas = evened(arranging.areas, edge, _box),
        )),
      Positioned.fill(child: IgnorePointer(child: ValueListenableBuilder(valueListenable: _taken, builder: (_, taken, _) => taken == null
          ? const SizedBox.shrink()
          : Stack(clipBehavior: Clip.none, children: [
              if (taken.goal case (:final goal, :final box)) Positioned.fromRect(rect: box, child: Target(goalWords(goal))),
              Positioned(left: taken.at.dx + 12, top: taken.at.dy + 10, child: InHand(taken.words)),
            ])))),
      if (menu != null && !isHidden)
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
  const _Area({required this.child});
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
