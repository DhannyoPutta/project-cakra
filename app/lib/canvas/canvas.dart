// The board: cards on a grid, with wires between them. It can be moved and zoomed, and cards
// can be dragged, all with the mouse, a touchpad or the keyboard.
//
// It only says where a card should go and which one was chosen. Whoever uses it keeps both.
//
// The cards are painted (`world.dart`) and are no widgets. What was pressed is worked out from their
// boxes (`scene.dart`). Only charts and the fields for the settings are widgets above them.

import 'dart:async';
import 'dart:ui' as ui show Image;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas, View;

import '../knobs/knobs.dart';
import '../look/theme.dart' as sizes show arrow;
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/above.dart' show Over;
import '../parts/button.dart';
import '../parts/far.dart';
import '../parts/press.dart' show isToldLess;
import '../system/larger.dart' show larger;
import 'cards.dart';
import 'chart_card.dart';
import 'face.dart' show turn;
import 'grid.dart';
import 'knobs_on_top.dart';
import 'on_board.dart';
import 'pull.dart';
import 'scene.dart';
import 'view.dart';
import 'wheel.dart';
import 'wire_bar.dart';
import 'world.dart';

/// What to do when somebody changes a value on a card. `onMore` is for all values of a step, because
/// the card does not show them all.
typedef Turning = ({Turn onTurn, ValueChanged<String> onMore});

/// The layer that shows how the story of each card begins. `onOpen` is for all of it.
typedef Telling = ({Map<String, String> stories, bool isOn, ValueChanged<bool> onTurn, ValueChanged<String> onOpen});

/// What to do when somebody pulls a wire out of a card, gives one a colour or takes one away.
class Editing {
  const Editing({
    required this.onConnect, required this.onPull, required this.onCut, required this.onColour,
    required this.buttons, required this.menu, required this.onCloseMenu,
  });

  /// It was let go on a card, or on an empty place of the board.
  final void Function(Start from, String to, Offset at) onConnect;
  final void Function(Start from, Offset at) onPull;
  final ValueChanged<Wire> onCut;

  /// Without a colour, it looks as usual again.
  final void Function(Wire wire, String? colour) onColour;

  /// At the left of the strip at the bottom.
  final List<Widget> buttons;
  final Menu? menu;
  final VoidCallback onCloseMenu;
}

/// Lies above the board. Without a place, it is at the buttons. The wire `from` a card to it stays
/// while it is open.
typedef Menu = ({Offset? at, Start? from, bool isWide, Widget content});

/// How far the pointer moves before a click becomes a drag, in pixels.
const _unsteady = 4.0;

/// This close to the edge, a dragged card moves the board along, by so much in a second.
const _nearEdge = 40.0, _perSecond = 700.0;

/// The longest pause that counts, so that the board does not jump after one.
const _longestFrame = 0.05;

/// One press of an arrow key, for the board itself.
const _perKey = 3 * square, _zoomPerKey = 1.2;

/// So long the second click of a double click can take.
const _doubleClick = Duration(milliseconds: 400);

final _arrows = {
  LogicalKeyboardKey.arrowLeft: Direction.left, LogicalKeyboardKey.arrowRight: Direction.right,
  LogicalKeyboardKey.arrowUp: Direction.up, LogicalKeyboardKey.arrowDown: Direction.down,
};

class Canvas extends StatefulWidget {
  const Canvas({
    super.key, required this.cards, required this.wires, required this.places, required this.chosen, required this.onChoose, required this.isSnapping,
    required this.onSnap, required this.tidyWords, required this.onTidy, this.onPlace, this.telling, this.editing, this.turning, this.onFold, this.face,
    this.pictures = const {}, this.colours = const {}, this.isOld = false, this.onUnchoose, this.onCloser,
  });

  final List<Card> cards;
  final List<Wire> wires;

  /// Of the wires that somebody gave one, each a name of `Colours.wires`.
  final Map<Wire, String> colours;

  /// Whether the project is not like that any more. Then all of it is dim, but not the ground and the buttons.
  final bool isOld;

  /// Where each card is, on the grid.
  final Map<String, Offset> places;

  /// Without it, the cards stay where they are.
  final void Function(String name, Offset at)? onPlace;
  final String? chosen;
  final ValueChanged<String> onChoose;

  /// Then none is chosen any more.
  final VoidCallback? onUnchoose;

  /// Two clicks on a card: somebody wants to look closer at its result.
  final ValueChanged<String>? onCloser;

  /// Whether cards land on the lines of the grid.
  final bool isSnapping;
  final ValueChanged<bool> onSnap;

  /// Puts all cards in order, or takes that back.
  final String tidyWords;
  final VoidCallback onTidy;

  /// Without it, there is no layer with stories.
  final Telling? telling;

  /// Without it, wires can only be looked at.
  final Editing? editing;

  /// Without it, the values on the cards can only be looked at.
  final Turning? turning;

  /// Opens the settings of a card, or folds them.
  final ValueChanged<String>? onFold;

  /// What is on the card of a chart. It gets the room of the card. Far away (`Far`), the card shows its
  /// title by itself, and only what one can see from there should be on it.
  final Widget Function(BuildContext context, Card card)? face;

  /// The pictures of the results, by what the cards call them (`CardLook.picture`). They belong to the giver.
  final Map<String, ui.Image> pictures;

  @override
  State<Canvas> createState() => CanvasState();
}

/// A press on the board that is still going on. `grip` is where on the card it is.
class _Press {
  _Press(this.start, {this.pointer, this.name, this.grip = Offset.zero, this.point, this.fold, this.isOnlyDrag = false}) : before = start;
  final Offset start, grip;

  /// Another finger is not the one that holds it. Of a chart, something else knows that.
  final int? pointer;
  final String? name, fold;
  final Start? point;

  /// The middle button and Space do nothing without a drag.
  final bool isOnlyDrag;
  Offset before;
  bool isDrag = false;
}

@visibleForTesting
class CanvasState extends State<Canvas> with SingleTickerProviderStateMixin {
  final scene = Scene(arrow: Size(sizes.arrow.length, sizes.arrow.width));
  final _drawings = Drawings();
  final _cursor = ValueNotifier<MouseCursor>(SystemMouseCursors.grab);

  final _board = FocusNode(debugLabel: 'board');
  final _corner = FocusNode(debugLabel: 'corner', canRequestFocus: false, skipTraversal: true), _menu = FocusNode(debugLabel: 'menu');
  final _bar = FocusNode(debugLabel: 'bar', canRequestFocus: false, skipTraversal: true);
  final _nodes = <String, FocusNode>{};

  /// Cards are no widgets, so those of the steps are put into the tree of the focus by hand.
  final _attached = <String, FocusAttachment>{};

  /// The one that gets the keyboard because of a click. Nothing moves away under the pointer for that.
  FocusNode? _asked;

  /// The card that had the keyboard before the canvas went to another place of the app.
  String? _wasFocused;

  /// Only somebody who uses the keyboard needs to see where the focus is.
  bool _usesPointer = false;
  String _said = '';

  _Press? _press;
  bool _isMoving = false;

  /// Space is down, so a drag moves the board, wherever it starts.
  bool _isSpaceDown = false, _isSpaceUsed = false;
  late final Ticker _edge = createTicker(_pullAtEdge);
  Duration _edgeAt = Duration.zero;
  double _scale = 1;

  /// Where a card was opened or folded just now. The board may have moved, so the second half of a
  /// double click would be on something else.
  Offset? _turnedAt;
  Timer? _turnedLater;

  /// The card under the pointer, and the one in which somebody types. Only these have real fields.
  String? _near, _typedIn;

  /// Counts how long steps run. The core says the time again with every bit of progress, and then it starts there.
  final _clock = Stopwatch()..start();
  final _since = <String, ({double seconds, Duration at})>{};
  Timer? _ticks;
  bool _isCalm = false;

  @override
  void initState() {
    super.initState();
    scene.seldom.addListener(_onSeldom);
    HardwareKeyboard.instance.addHandler(_hearAll);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _isCalm = MediaQuery.disableAnimationsOf(context);
    _ticks?.cancel();
    _ticks = null;
    _show();
  }

  @override
  void didUpdateWidget(Canvas old) {
    super.didUpdateWidget(old);
    _show();
  }

  /// The cards leave the focus before the board does, or it would still go to one of them.
  @override
  void deactivate() {
    _wasFocused = _focused;
    for (final one in _attached.values) {
      one.detach();
    }
    _attached.clear();
    super.deactivate();
  }

  @override
  void activate() {
    super.activate();
    _tieNodes();
    _nodes[_wasFocused]?.requestFocus();
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_hearAll);
    _turnedLater?.cancel();
    _secondClick?.cancel();
    _ticks?.cancel();
    _edge.dispose();
    for (final node in [..._nodes.values, _corner, _menu, _bar, _board]) {
      node.dispose();
    }
    scene.dispose();
    _drawings.dispose();
    _cursor.dispose();
    super.dispose();
  }

  void _show() {
    final Canvas(:cards, :wires, :colours, :places, :chosen, :isSnapping, :telling, :editing, :pictures) = widget;
    scene.show(
      cards: cards, wires: wires, colours: colours, places: places, chosen: chosen, isSnapping: isSnapping,
      stories: telling != null && telling.isOn ? telling.stories : const {},
    );
    scene.waiting = switch (editing?.menu) { (:final at?, :final from?, isWide: _, content: _) => (from: from, at: at), _ => null };
    _drawings.show(scene, Look.of(context), pictures);
    _tieNodes();
    _count();
  }

  // Who has the keyboard.

  void _tieNodes() {
    for (final name in _nodes.keys.toList()) {
      final card = scene.byName[name];
      if (card != null && (card.chart == null || !_attached.containsKey(name))) continue;
      // Whoever was on a card that is gone goes on with the board.
      if (_nodes[name]!.hasFocus) _board.requestFocus();
      _attached.remove(name);
      _charts.remove(name);
      _nodes.remove(name)!.dispose();
    }
    for (final card in scene.cards) {
      final node = _nodes[card.name] ??= FocusNode(debugLabel: card.name)..addListener(() => _onFocus(card.name));
      if (card.chart == null) (_attached[card.name] ??= node.attach(context)).reparent(parent: _board);
    }
  }

  void _onFocus(String name) {
    if (!mounted) return;
    final node = _nodes[name];
    if (node != null && node.hasPrimaryFocus) {
      if (node != _asked) {
        _usesPointer = false;
        scene.reveal(name);
      }
      _asked = null;
    }
    setState(() {});
  }

  void _askFor(FocusNode node) {
    if (node.hasPrimaryFocus) return;
    _asked = node;
    node.requestFocus();
  }

  /// The card with the keyboard. What is on a chart has it for itself.
  String? get _focused => _nodes.entries.where((one) => one.value.hasPrimaryFocus).firstOrNull?.key;

  /// First the board, then the bar of a wire, the steps, the charts and what is on them, the buttons,
  /// and a menu.
  int _rankOf(FocusNode node) {
    if (node == _board) return 0;
    if (node.ancestors.contains(_bar)) return 1;
    if (node.ancestors.contains(_menu)) return 5;
    if (node.ancestors.contains(_corner)) return 4;
    return _attached.values.isNotEmpty && identical(node.context, context) ? 2 : 3;
  }

  void _onSeldom() {
    if (!mounted) return;
    if (scene.isFar) {
      // What somebody types in is not there far away. The card itself goes on having the keyboard.
      final own = _nodes.values.where((node) => node.hasFocus && !node.hasPrimaryFocus).firstOrNull ?? _nodes[_typedIn];
      if (own != null) _askFor(own);
      _near = null;
    }
    setState(() {});
  }

  // How long steps run.

  void _count() {
    final running = [for (final card in scene.cards) if (card.foot.seconds != null) card];
    _since.removeWhere((name, _) => !running.any((card) => card.name == name));
    for (final Card(:name, :foot) in running) {
      if (_since[name]?.seconds != foot.seconds) _since[name] = (seconds: foot.seconds!, at: _clock.elapsed);
    }
    if (running.isEmpty) {
      _ticks?.cancel();
      _ticks = null;
    } else {
      // Some people get ill from things that move.
      _ticks ??= Timer.periodic(_isCalm ? const Duration(seconds: 1) : turn, (_) => scene.isFar ? null : scene.repaint());
    }
  }

  double _secondsOf(Card card) => switch (_since[card.name]) {
    (:final seconds, :final at) => seconds + (_clock.elapsed - at).inMicroseconds / Duration.microsecondsPerSecond,
    null => card.foot.seconds ?? 0,
  };

  // The pointer.

  Offset _inFrame(Offset global) => (context.findRenderObject()! as RenderBox).globalToLocal(global);

  void _onDown(PointerDownEvent event) {
    if (_press != null || (event.buttons != kPrimaryButton && event.buttons != kMiddleMouseButton)) return;
    final at = event.localPosition, isPrimary = event.buttons == kPrimaryButton;
    if (_turnedAt case final turned? when (at - turned).distance < _unsteady) return;
    if (_isSpaceDown) _isSpaceUsed = true;
    // The middle button and Space move the board, also if that starts on a card.
    if (!isPrimary || _isSpaceDown) return _take(_Press(at, pointer: event.pointer, isOnlyDrag: true));
    if (widget.turning != null) _seeNear(at);
    final point = widget.editing == null ? null : scene.pointAt(at), name = point?.step ?? scene.cardAt(at);
    final fold = point == null && widget.onFold != null ? scene.foldAt(at) : null;
    _take(_Press(at, pointer: event.pointer, name: name, point: point, fold: fold, grip: name == null ? Offset.zero : toBoard(scene.view, at) - scene.boxes[name]!.topLeft));
  }

  void _take(_Press press) {
    _press = press;
    widget.editing?.onCloseMenu();
    _askFor(_nodes[press.name] ?? _board);
    setState(() => _usesPointer = true);
  }

  void _onMove(PointerMoveEvent event) {
    if (event.pointer == _press?.pointer) _moveTo(event.localPosition);
  }

  void _moveTo(Offset at) {
    final press = _press;
    if (press == null) return;
    final takesCard = press.name != null && widget.onPlace != null;
    if (!press.isDrag) {
      if ((at - press.start).distance < _unsteady) return;
      press.isDrag = true;
      // From now on, nothing but the user moves the board.
      scene.showsAll = false;
      if (!takesCard && press.point == null) setState(() => _isMoving = true);
    }
    if (press.point case final from?) {
      scene.pull((from: from, start: press.start, pointer: at));
    } else if (takesCard) {
      scene.hold((name: press.name!, grip: press.grip, start: press.start, pointer: at));
    } else {
      scene.look(moved(scene.view, at - press.before));
    }
    if (scene.isHolding && !_edge.isActive) {
      _edgeAt = Duration.zero;
      _edge.start();
    }
    press.before = at;
    _setCursor(at);
  }

  void _onUp(PointerUpEvent event) {
    if (event.pointer == _press?.pointer) _drop(event.localPosition);
  }

  /// The card of the last click, and how long another one counts as its second.
  String? _clicked;
  Timer? _secondClick;

  /// Where the pointer is now. What was painted last can be a moment older.
  void _drop(Offset at) {
    final press = _press;
    if (press == null) return;
    _moveTo(at);
    final _Press(:point, :name, :fold, :isDrag, :start, :isOnlyDrag) = press;
    final aim = scene.aimAt(at), landing = scene.drag?.landing.topLeft;
    _end();
    if (point != null && isDrag) {
      if (aim.card == null) {
        widget.editing?.onPull(point, aim.at);
      } else if (!aim.isClosed) {
        widget.editing?.onConnect(point, aim.card!, aim.at);
      }
    } else if (isDrag) {
      if (landing != null) _place(name!, landing);
    } else if (fold != null) {
      _turnFold(fold);
      _rest(start);
    } else if (name != null) {
      scene.picked = null;
      final isSecond = name == _clicked && (_secondClick?.isActive ?? false);
      _secondClick?.cancel();
      _pick(name);
      if (isSecond) {
        widget.onCloser?.call(name);
      } else {
        _clicked = name;
        _secondClick = Timer(kDoubleTapTimeout, () {});
      }
    } else if (!isOnlyDrag) {
      _pressEmpty(start);
    }
    _setCursor(at);
  }

  void _pressEmpty(Offset at) {
    final note = scene.noteAt(at), wire = widget.editing != null && note == null ? scene.wireNear(at) : null;
    scene.picked = wire;
    if (note != null) widget.telling?.onOpen(note);
    if (note == null && wire == null) _unchoose();
    if (wire != null) _sayWire(wire);
  }

  void _sayWire(Wire wire) {
    final to = scene.byName[wire.to]!, colour = widget.colours[wire];
    _say('The wire from ${wire.from} to ${to.chart == null ? to.name : to.kind}${colour == null ? '' : ', $colour'}. '
        'Tab goes to its colours.${scene.canCut(wire) ? ' Delete removes it.' : ''}');
  }

  /// Whoever was on the bar of the wire goes on with the board.
  void _leaveWire() {
    if (_bar.hasFocus) _askFor(_board);
    scene.picked = null;
  }

  void _end() {
    _press = null;
    _edge.stop();
    scene
      ..hold(null)
      ..pull(null);
    if (mounted) setState(() => _isMoving = false);
  }

  void _rest(Offset at) {
    _turnedLater?.cancel();
    _turnedLater = Timer(_doubleClick, () => setState(() => _turnedAt = null));
    setState(() => _turnedAt = at);
  }

  /// A card near the edge moves the board along.
  void _pullAtEdge(Duration elapsed) {
    // Screens differ in how many frames they show.
    final passed = (elapsed - _edgeAt).inMicroseconds / Duration.microsecondsPerSecond, far = _perSecond * passed.clamp(0, _longestFrame);
    _edgeAt = elapsed;
    final (:start, :pointer) = switch ((scene.held, scene.pulled)) {
      (final held?, _) => (start: held.start, pointer: held.pointer),
      (_, final pulled?) => (start: pulled.start, pointer: pulled.pointer),
      _ => (start: Offset.zero, pointer: Offset.zero),
    };
    if (!scene.isHolding) return;
    // A card can be near the edge already. It then has to go further out.
    double pull(double from, double at, double space) => at < _nearEdge && at < from ? far : at > space - _nearEdge && at > from ? -far : 0;
    final by = Offset(pull(start.dx, pointer.dx, scene.size.width), pull(start.dy, pointer.dy, scene.size.height));
    if (by != Offset.zero) scene.look(moved(scene.view, by));
  }

  void _onHover(PointerHoverEvent event) {
    if (_press != null) return;
    final at = event.localPosition;
    _setCursor(at);
    scene.overFold = widget.onFold == null ? null : scene.foldAt(at);
    if (widget.turning != null) _seeNear(at);
  }

  void _seeNear(Offset at) {
    final name = scene.isFar ? null : scene.cardAt(at);
    if (name != _near) setState(() => _near = name);
  }

  void _setCursor(Offset at) {
    final isEditing = widget.editing != null;
    _cursor.value = scene.pulled != null ? SystemMouseCursors.precise
        : scene.held != null || _isMoving ? SystemMouseCursors.grabbing
        : isEditing && scene.pointAt(at) != null ? SystemMouseCursors.precise
        : scene.cardAt(at) != null || scene.noteAt(at) != null || (isEditing && scene.wireNear(at) != null) ? SystemMouseCursors.click
        : SystemMouseCursors.grab;
  }

  void _onSignal(PointerSignalEvent event) {
    if (event is PointerScaleEvent) return scene.look(zoomed(scene.view, event.scale, event.localPosition));
    if (event is! PointerScrollEvent) return;
    final keys = HardwareKeyboard.instance;
    // A list on a chart comes first, as long as it can go on.
    GestureBinding.instance.pointerSignalResolver.register(event, (_) => scene.look(turned(
      scene.view, event.scrollDelta, event.localPosition,
      isMouse: event.kind != PointerDeviceKind.trackpad, isCtrl: keys.isControlPressed || keys.isMetaPressed, isShift: keys.isShiftPressed,
    )));
  }

  void _onPanZoom(PointerPanZoomUpdateEvent event) {
    scene.look(zoomed(moved(scene.view, event.localPanDelta), event.scale / _scale, event.localPosition));
    _scale = event.scale;
  }

  // What somebody does with a card.

  void _pick(String name) {
    scene.press(name);
    widget.onChoose(name);
  }

  void _unchoose() => widget.chosen == null ? null : widget.onUnchoose?.call();

  void _place(String name, Offset at) {
    widget.onPlace!(name, at);
    final to = snap(at) / square;
    _say('$name moved to column ${to.dx.round()}, row ${to.dy.round()}');
  }

  void _turnFold(String name) {
    final isOpen = !scene.byName[name]!.isOpen;
    scene.turnFold(name, isOpen: isOpen);
    widget.onFold!(name);
    _say('The settings of $name are ${isOpen ? 'open' : 'folded'}.');
  }

  void _say(String words) => setState(() => _said = words);

  // The keyboard.

  /// Escape ends a drag, whoever has the keyboard. And Space is watched, because the board moves with it.
  bool _hearAll(KeyEvent event) {
    if (event.logicalKey == LogicalKeyboardKey.space) {
      final isDown = event is! KeyUpEvent;
      if (!isDown || (!_isSpaceDown && (_board.hasPrimaryFocus || _focused != null))) _isSpaceDown = isDown;
    }
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape || _press == null) return false;
    _end();
    return true;
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final name = _focused;
    // What is typed into a menu, a field or a chart is not for the board.
    if (name == null && (_typedIn != null || _menu.hasFocus || _nodes.values.any((node) => node.hasFocus))) return KeyEventResult.ignored;
    final key = event.logicalKey, isStep = name != null && scene.byName[name]!.chart == null;
    if (key == LogicalKeyboardKey.space && (name != null || _board.hasPrimaryFocus)) return _onSpace(event, isStep ? name : null);
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    // Escape after a click only leaves something. With a ring, the card would look chosen again.
    if (_usesPointer && key != LogicalKeyboardKey.escape) setState(() => _usesPointer = false);
    final keys = HardwareKeyboard.instance;
    // Others have a meaning for the whole app.
    if (keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    if (_arrows[key] case final direction?) {
      name != null && widget.onPlace != null ? _step(name, direction, isWide: keys.isShiftPressed) : scene.look(moved(scene.view, -direction.way * (_perKey / square)));
      return KeyEventResult.handled;
    }
    final letter = (event.character ?? key.keyLabel).toLowerCase(), picked = scene.picked;
    switch (key) {
      case LogicalKeyboardKey.enter || LogicalKeyboardKey.numpadEnter when name != null:
        if (event is KeyDownEvent) _pick(name);
      case LogicalKeyboardKey.delete || LogicalKeyboardKey.backspace when picked != null:
        if (scene.canCut(picked)) _cut(picked);
      case LogicalKeyboardKey.escape when picked != null:
        _leaveWire();
      case LogicalKeyboardKey.escape when widget.chosen != null && widget.onUnchoose != null:
        _unchoose();
      case _ when letter == '+' || letter == '=' || key == LogicalKeyboardKey.numpadAdd:
        scene.zoomBy(_zoomPerKey);
      case _ when letter == '-' || key == LogicalKeyboardKey.numpadSubtract:
        scene.zoomBy(1 / _zoomPerKey);
      case _ when letter == '0':
        scene.zoomBy(null);
      case _ when letter == 'f':
        scene.seeAll();
      case _ when letter == 's' && isStep && widget.onFold != null && !scene.isFar && scene.byName[name]!.knobs.isNotEmpty:
        if (event is KeyDownEvent) _turnFold(name);
      default:
        return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  void _cut(Wire wire) {
    if (_bar.hasFocus) _askFor(_board);
    widget.editing?.onCut(wire);
  }

  /// It chooses a card when it is let go, unless the board was moved with it.
  KeyEventResult _onSpace(KeyEvent event, String? name) {
    if (event is KeyDownEvent) {
      _isSpaceUsed = false;
      setState(() => _usesPointer = false);
    }
    if (event is KeyUpEvent && !_isSpaceUsed && name != null) _pick(name);
    return KeyEventResult.handled;
  }

  void _step(String name, Direction direction, {required bool isWide}) {
    final others = [for (final MapEntry(:key, :value) in scene.boxes.entries) if (key != name) value];
    final at = step(scene.boxes[name]!, direction, isWide ? strongLine : 1, others, isSnapping: widget.isSnapping);
    _place(name, at);
    scene.follow(name, at);
  }

  String get _help => [
    'Tab goes to the next card, Enter shows it${widget.onPlace == null ? '.' : ', and the arrow keys move it by one square, or by five with Shift. Escape cancels a drag, and leaves the chosen card.'}',
    'On the board itself, the arrow keys move the view.',
    if (widget.editing != null) 'Delete removes a wire that was clicked. The Setup tab of a step does it without a mouse.',
    if (widget.onFold != null) 'S opens or folds the settings on a card.',
    'Plus and minus zoom, 0 is the real size, and F shows all cards.',
  ].join(' ');

  // What it looks like.

  /// One that is like the one before is not built again.
  final _charts = <String, ChartCard>{};

  Widget _chartOf(Card card) {
    final next = _makeChart(card), old = _charts[card.name];
    return old != null && old.isLike(next) ? old : _charts[card.name] = next;
  }

  ChartCard _makeChart(Card card) => ChartCard(
    key: ValueKey(card.name), card: card, shape: scene.shapes[card.name], isChosen: card.name == widget.chosen,
    hasRing: !_usesPointer && _nodes[card.name]!.hasPrimaryFocus, focus: _nodes[card.name]!,
    onPress: () {
      widget.editing?.onCloseMenu();
      scene.picked = null;
      _askFor(_nodes[card.name]!);
      setState(() => _usesPointer = true);
      _pick(card.name);
    },
    onTake: (at) {
      final own = _inFrame(at);
      if (_press == null) _take(_Press(own, name: card.name, grip: toBoard(scene.view, own) - scene.boxes[card.name]!.topLeft));
    },
    onMove: (at) => _press?.pointer == null ? _moveTo(_inFrame(at)) : null,
    onDrop: () => _press != null && _press!.pointer == null ? _drop(_press!.before) : null,
    onLose: () => _press != null && _press!.pointer == null ? _end() : null,
    child: widget.face?.call(context, card) ?? const SizedBox(),
  );

  /// Whether this card has real fields now. What is held moves away from under them.
  bool _hasFields(Card card) =>
      widget.turning != null && !scene.isHolding && _turnedAt == null && card.isOpen && card.knobs.isNotEmpty && (card.name == _typedIn || (card.name == _near && !scene.isFar));

  void _onTyping(String name, bool isTyping) {
    if (!mounted || !(isTyping || _typedIn == name)) return;
    setState(() => _typedIn = isTyping ? name : null);
  }

  List<Widget> get _buttons {
    final Canvas(:onPlace, :isSnapping, :onSnap, :tidyWords, :onTidy, :telling) = widget;
    return [
      if (onPlace != null) ...[
        Button(tidyWords, isLow: true, onPress: () {
          onTidy();
          // Cards that go somewhere else now are shown too.
          scene.seeAll();
        }),
        Button('Snap: ${isSnapping ? 'on' : 'off'}', isLow: true, isOn: isSnapping, onPress: () => onSnap(!isSnapping)),
      ],
      if (telling != null && (telling.isOn || telling.stories.isNotEmpty))
        Button(
          'Stories: ${telling.isOn ? 'on' : 'off'}', isLow: true, isOn: telling.isOn, hint: 'Shows how the story of each step begins',
          onPress: () => telling.onTurn(!telling.isOn),
        ),
      Button('−', isLow: true, about: 'Smaller', onPress: () => scene.zoomBy(1 / _zoomPerKey)),
      Button('100%', isLow: true, onPress: () => scene.zoomBy(null)),
      Button('+', isLow: true, about: 'Larger', onPress: () => scene.zoomBy(_zoomPerKey)),
      Button('See all', isLow: true, onPress: scene.seeAll),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), editing = widget.editing, menu = editing?.menu, focused = _focused, strength = widget.isOld ? oldStrength : 1.0;
    final world = World(
      scene: scene, drawings: _drawings, look: look, pixel: MediaQuery.devicePixelRatioOf(context), focused: _usesPointer ? null : focused, secondsOf: _secondsOf, strength: strength,
    );
    final charts = [for (final card in widget.cards) if (card.chart != null) card];
    final fields = [for (final card in widget.cards) if (_hasFields(card)) card];
    final cards = Listener(
      onPointerDown: _onDown, onPointerMove: _onMove, onPointerUp: _onUp, onPointerHover: _onHover,
      onPointerCancel: (event) => event.pointer == _press?.pointer ? _end() : null,
      child: MouseRegion(
        onExit: (_) => scene.overFold = null,
        child: ValueListenableBuilder(
          valueListenable: _cursor, builder: (context, cursor, child) => MouseRegion(cursor: cursor, child: child),
          child: RepaintBoundary(child: CustomPaint(painter: WorldPainter(world), isComplex: true, size: Size.infinite)),
        ),
      ),
    );
    final said = CustomPaint(size: Size.infinite, painter: _SaidPainter(
      scene: scene, focused: focused, onPick: _pick, onFocus: (name) => _nodes[name]?.requestFocus(), onStory: widget.telling == null ? null : (name) => widget.telling?.onOpen(name),
    ));
    return FocusTraversalGroup(
      policy: _InOrder(_rankOf),
      child: Focus(
        focusNode: _board, includeSemantics: false, onKeyEvent: _onKey, onFocusChange: (_) => setState(() {}),
        child: Semantics(
          container: true, explicitChildNodes: true, label: 'Board', hint: _help, tooltip: isToldLess ? _help : null,
          focusable: true, focused: _board.hasPrimaryFocus, onFocus: _board.requestFocus,
          child: _Settled(
            onPlace: (place) => scene.settle(place, size: larger.value),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(Shapes.roundPanel),
              child: Stack(fit: StackFit.expand, children: [
                Listener(
                  onPointerDown: _onAnyDown, onPointerMove: _onMove, onPointerUp: _onUp,
                  onPointerSignal: _onSignal, onPointerPanZoomStart: (_) => _scale = 1, onPointerPanZoomUpdate: _onPanZoom,
                  child: Stack(fit: StackFit.expand, children: [
                    cards,
                    IgnorePointer(child: said),
                    Opacity(opacity: strength, child: Far(isFar: scene.isFar, child: Flow(
                      delegate: _OnWorld(scene, [
                        for (final card in charts) (name: card.name, size: card.size, down: 0.0),
                        for (final card in fields) (name: card.name, size: sizeOnTop(card), down: topOfKnobs(card)),
                      ]),
                      children: [
                        for (final card in charts) _chartOf(card),
                        for (final card in fields)
                          KnobsOnTop(
                            key: ValueKey((card.name, 'fields')), card: card, onTurn: widget.turning!.onTurn, onMore: widget.turning!.onMore,
                            onTyping: (isTyping) => _onTyping(card.name, isTyping),
                          ),
                      ],
                    ))),
                    IgnorePointer(child: RepaintBoundary(child: CustomPaint(painter: WorldPainter(world, isHeld: true)))),
                  ]),
                ),
                if (_board.hasPrimaryFocus && !_usesPointer) IgnorePointer(child: CustomPaint(painter: _BoardRing(look.canvas.main))),
                Positioned(
                  left: Gaps.m, right: Gaps.m, bottom: Gaps.m,
                  child: Focus(
                    focusNode: _corner, includeSemantics: false,
                    child: Row(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s, children: [
                      for (final one in editing?.buttons ?? const <Widget>[]) Over(child: one),
                      Expanded(child: Wrap(alignment: WrapAlignment.end, spacing: Gaps.s, runSpacing: Gaps.s, children: [for (final one in _buttons) Over(child: one)])),
                    ]),
                  ),
                ),
                Positioned(left: 0, top: 0, width: 1, height: 1, child: Semantics(container: true, liveRegion: true, label: _said, child: const SizedBox.expand())),
                if (scene.picked case final wire? when editing != null && !scene.isHolding)
                  AtWire(scene: scene, child: Focus(focusNode: _bar, includeSemantics: false, child: Over(child: WireBar(
                    colour: widget.colours[wire], onPick: (colour) => editing.onColour(wire, colour), onCut: scene.canCut(wire) ? () => _cut(wire) : null,
                  )))),
                if (menu != null)
                  OnBoard(
                    scene: scene, at: menu.at, isWide: menu.isWide, focus: _menu, child: menu.content,
                    onClose: () {
                      editing!.onCloseMenu();
                      _askFor(_board);
                    },
                  ),
              ]),
            ),
          ),
        ),
      ),
    );
  }

  /// A chart does not take the middle button, nor any while Space is down.
  void _onAnyDown(PointerDownEvent event) {
    if (event.buttons == kMiddleMouseButton || _isSpaceDown) _onDown(event);
  }
}

/// Puts the widgets above the cards where the board is now, and as large. While it moves, they are
/// not built or laid out again.
class _OnWorld extends FlowDelegate {
  _OnWorld(this.scene, this.children) : _view = scene.view, super(repaint: scene);
  final Scene scene;

  /// `down` is how far below the top of its card a child is.
  final List<({String name, Size size, double down})> children;

  /// Screen readers hear of a place only when something is laid out again. That is once the board rests.
  final View _view;

  @override
  BoxConstraints getConstraintsForChild(int i, BoxConstraints constraints) => BoxConstraints.tight(children[i].size);

  @override
  void paintChildren(FlowPaintingContext context) {
    final held = scene.held?.name, seen = Offset.zero & context.size;
    // The one that is dragged is above the others.
    final order = [for (final (i, child) in children.indexed) if (child.name != held) i, for (final (i, child) in children.indexed) if (child.name == held) i];
    for (final i in order) {
      final (:name, :size, :down) = children[i];
      final zoom = scene.view.zoom;
      final at = toWindow(scene.view, scene.placeOf(name) + Offset(0, down)), isSeen = (at & size * zoom).inflate(strongLine * square).overlaps(seen);
      final strength = !isSeen ? 0.0 : name == held ? heldStrength : scene.closed.contains(name) ? closedStrength : 1.0;
      context.paintChild(i, transform: Matrix4.translationValues(at.dx, at.dy, 0)..scaleByDouble(zoom, zoom, 1, 1), opacity: strength);
    }
  }

  @override
  bool shouldRelayout(_OnWorld old) => old._view != _view || !listEquals(old.children, children);
  @override
  bool shouldRepaint(_OnWorld old) => true;
}

/// Says where the canvas is in the window, just before it is painted there.
class _Settled extends SingleChildRenderObjectWidget {
  const _Settled({required this.onPlace, super.child});
  final ValueChanged<Rect> onPlace;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderSettled(onPlace);
  @override
  void updateRenderObject(BuildContext context, _RenderSettled renderObject) => renderObject.onPlace = onPlace;
}

class _RenderSettled extends RenderProxyBox {
  _RenderSettled(this.onPlace);
  ValueChanged<Rect> onPlace;

  @override
  void paint(PaintingContext context, Offset offset) {
    onPlace(localToGlobal(Offset.zero) & size);
    super.paint(context, offset);
  }
}

/// What a screen reader is told: every card is a button with its words, and every story too.
class _SaidPainter extends CustomPainter {
  _SaidPainter({required this.scene, required this.focused, required this.onPick, required this.onFocus, required this.onStory})
    : _all = (scene.cards, scene.boxes, scene.notes, scene.stories), _seen = (scene.view, scene.chosen, focused, onStory == null);
  final Scene scene;
  final String? focused;
  final ValueChanged<String> onPick, onFocus;
  final ValueChanged<String>? onStory;

  /// How it was when this was made. The scene goes on.
  final (List<Card>, Map<String, Rect>, Map<String, Rect>, Map<String, String>) _all;
  final Record _seen;

  @override
  void paint(canvas, size) {}

  @override
  SemanticsBuilderCallback get semanticsBuilder => (size) => [
    for (final (i, card) in scene.cards.indexed)
      if (card.chart == null)
        CustomPainterSemantics(
          key: ValueKey(card.name), rect: boxInWindow(scene.view, scene.boxes[card.name]!),
          properties: SemanticsProperties(
            label: wordsOfCard(card, isChosen: isToldLess && card.name == scene.chosen), button: true, toggled: card.name == scene.chosen,
            focused: card.name == focused, textDirection: TextDirection.ltr, sortKey: OrdinalSortKey(i.toDouble()),
            onTap: () => onPick(card.name), onFocus: () => onFocus(card.name),
          ),
        ),
    for (final (i, MapEntry(key: name, value: box)) in scene.notes.entries.indexed)
      CustomPainterSemantics(
        key: ValueKey((name, 'story')), rect: boxInWindow(scene.view, box),
        properties: SemanticsProperties(
          label: 'Story of $name, ${scene.stories[name]}', button: true, textDirection: TextDirection.ltr, sortKey: OrdinalSortKey((scene.cards.length + i).toDouble()),
          onTap: onStory == null ? null : () => onStory!(name),
        ),
      ),
  ];

  @override
  bool shouldRepaint(_SaidPainter old) => false;
  @override
  bool shouldRebuildSemantics(_SaidPainter old) {
    final (cards, boxes, notes, stories) = _all;
    final (oldCards, oldBoxes, oldNotes, oldStories) = old._all;
    return _seen != old._seen || !listEquals(cards, oldCards) || !mapEquals(boxes, oldBoxes) || !mapEquals(notes, oldNotes) || !mapEquals(stories, oldStories);
  }
}

class _BoardRing extends CustomPainter {
  const _BoardRing(this.colour);
  final Color colour;

  @override
  void paint(canvas, size) => canvas.drawRRect(
    RRect.fromRectAndRadius((Offset.zero & size).deflate(Shapes.focus / 2), const Radius.circular(Shapes.roundPanel - Shapes.focus / 2)),
    Paint()
      ..color = colour
      ..style = PaintingStyle.stroke
      ..strokeWidth = Shapes.focus,
  );

  @override
  bool shouldRepaint(_BoardRing old) => old.colour != colour;
}

/// The order in which Tab goes through the canvas.
class _InOrder extends WidgetOrderTraversalPolicy {
  _InOrder(this.rankOf);
  final int Function(FocusNode node) rankOf;

  @override
  Iterable<FocusNode> sortDescendants(Iterable<FocusNode> descendants, FocusNode currentNode) {
    final all = [...descendants];
    mergeSort(all, compare: (one, other) => rankOf(one) - rankOf(other));
    return all;
  }
}
