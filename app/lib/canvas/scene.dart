// What is on the canvas right now, which part of it can be seen, and what is under a point of the
// window. It knows nothing of widgets: `world.dart` paints it, and `canvas.dart` turns what the
// mouse and the keyboard do into calls of it.
//
// Whoever paints listens to the scene itself, which speaks in every frame while something moves.
// What is built from widgets listens to `seldom`.

import 'dart:async';
import 'dart:math';
import 'dart:ui';

import 'package:flutter/foundation.dart';

import 'cards.dart';
import 'detour.dart';
import 'grid.dart';
import 'lanes.dart';
import 'notes.dart';
import 'pull.dart';
import 'view.dart';

/// A card that is being dragged. `grip` is where on the card the pointer took hold of it. `start` and
/// `pointer` are where the pointer was and is, in the window of the canvas.
typedef Held = ({String name, Offset grip, Offset start, Offset pointer});

/// A wire that is being pulled.
typedef Pulled = ({Start from, Offset start, Offset pointer});

/// Where the card is that is dragged, where it would land, and the cards that it could be level with.
typedef Drag = ({Rect box, Rect landing, List<Rect> others});

/// Where a pulled wire ends now. Some cards are closed to it.
typedef Aim = ({String? card, bool isClosed, Offset at});

/// How a wire goes, ready to be painted. `looked` is where a card could be in its way.
typedef Way = ({List<Stop> points, Path path, Rect box, Rect? looked});

/// How high the strip with the buttons is.
const buttonsHeight = 36.0;

/// How long the board stands still before the cards may look different, and are drawn sharp again.
const _still = Duration(milliseconds: 150);

/// How far beside a wire one can click it, in pixels of the window.
const _nearWire = 7.0;

/// The arrow of a wire, with half its width, may stand out so far.
const _besideWay = 6.0;

class Bell extends ChangeNotifier {
  void ring() => notifyListeners();
}

class Scene extends ChangeNotifier {
  Scene({required this.arrow});
  final Size arrow;
  final seldom = Bell();

  List<Card> cards = const [];
  List<Wire> wires = const [];

  /// Of the wires that somebody gave one.
  Map<Wire, String> colours = const {};
  Map<String, Card> byName = const {};
  Map<String, Rect> boxes = const {};
  Map<String, String> stories = const {};
  Map<String, Rect> notes = const {};

  /// What the wire of each chart carries.
  Map<String, String> shapes = const {};
  Map<Wire, Way> ways = const {};
  Map<Wire, Lane> _lanes = const {};
  ({List<Card> cards, List<Wire> wires}) _lanesFor = (cards: const [], wires: const []);

  /// For how many wires a way was looked for, when something was somewhere else the last time.
  @visibleForTesting
  int searched = 0;
  String? chosen;
  bool isSnapping = true;

  View view = start;

  /// Where the canvas is in the window of the app.
  Rect? _place;

  /// Until the user moves something, all of the board shows, also when cards grow.
  bool showsAll = true;

  /// Whether cards show only their name and grade. While somebody zooms, they stay as they are.
  bool isFar = false;
  bool isZooming = false;
  Timer? _later;

  Held? _held;
  Pulled? _pulled;
  Drag? _drag;

  /// Where a wire that is pulled cannot end.
  Set<String> closed = const {};

  /// The wire to a menu stays while that is open.
  ({Start from, Offset at})? _waiting;
  Wire? _clicked;
  String? _overFold;

  /// The card that was just opened. It should be seen whole, if there is room for it.
  String? _opening;

  /// The card that somebody chose here.
  String? _pressed;

  /// New cards that nobody chose yet: where all were before, and how far the board moved along since
  /// then. The board can hear of a card before it is chosen.
  final _fresh = <String, ({Map<String, Rect> before, Offset along})>{};
  bool _isBegun = false, _isOver = false;

  @override
  void dispose() {
    _isOver = true;
    _later?.cancel();
    seldom.dispose();
    super.dispose();
  }

  // What is there.

  void show({
    required List<Card> cards, required List<Wire> wires, required Map<String, Offset> places, required String? chosen, required bool isSnapping,
    Map<String, String> stories = const {}, Map<Wire, String> colours = const {},
  }) {
    final oldBoxes = boxes, oldNotes = notes, wasChosen = this.chosen;
    this.chosen = chosen;
    this.isSnapping = isSnapping;
    this.stories = stories;
    this.colours = colours;
    byName = {for (final card in this.cards = cards) card.name: card};
    boxes = {for (final card in cards) card.name: (places[card.name] ?? Offset.zero) & card.size};
    notes = notesOf(stories, boxes);
    final isMoved = !mapEquals(boxes, oldBoxes), isRewired = !listEquals(wires, this.wires);
    this.wires = wires;
    // Another list of points on a card moves its wires too, but then the card has another size.
    if (isMoved || isRewired) _findWays(oldBoxes);
    _drag = null;
    if (_pulled case final pulled?) closed = closedTo(pulled.from.step, cards, wires);
    if ((isMoved || !mapEquals(notes, oldNotes)) && showsAll && _place != null) _look(showingAll(_all, sizeAbove));
    if (isMoved && _opening != null) {
      if (boxes[_opening] case final box?) _look(revealing(view, box, sizeAbove));
      _opening = null;
    }
    if (_isBegun && (isMoved || chosen != wasChosen)) _makeRoom(oldBoxes);
    _isBegun = true;
    notifyListeners();
  }

  /// Most often only one card is somewhere else, and nothing else is different.
  void _findWays(Map<String, Rect> before) {
    final oldLanes = _lanes, isSame = identical(cards, _lanesFor.cards) && identical(wires, _lanesFor.wires);
    if (!isSame) {
      _lanesFor = (cards: cards, wires: wires);
      _lanes = lanesOf(wires, byName);
      shapes = {
        for (final wire in wires)
          if (byName[wire.to]?.chart != null) wire.to: ?byName[wire.from]?.results.where((port) => port.name == wire.result).firstOrNull?.shape,
      };
    }
    final old = ways, all = [...boxes.entries];
    final names = {for (final name in before.keys.followedBy(boxes.keys)) if (before[name] != boxes[name]) name};
    // Where they were, and where they are now.
    final changed = [for (final name in names) ...[?before[name], ?boxes[name]]];
    bool isFree(Way old) => old.looked == null || !changed.any(old.looked!.overlaps);
    bool isLike(Way old, Wire wire, Offset from, Offset to) => old.points.first.at == from && old.points.last.at == to && oldLanes[wire] == _lanes[wire] && isFree(old);
    searched = 0;
    ways = {
      for (final wire in wires)
        if (old[wire] case final way? when isSame && !names.contains(wire.from) && !names.contains(wire.to) && isFree(way))
          wire: way
        else if (endsOf(wire, byName, (name) => boxes[name]!.topLeft) case (final from, final to))
          wire: switch (old[wire]) { final way? when isLike(way, wire, from, to) => way, final way => _wayAround(wire, from, to, all, way) },
    };
  }

  /// `old` stays if the wire still goes the same way.
  Way _wayAround(Wire wire, Offset from, Offset to, List<MapEntry<String, Rect>> all, Way? old) {
    final lane = _lanes[wire];
    searched++;
    final others = [
      for (final MapEntry(:key, :value) in all)
        if (value.left < to.dx && value.right > from.dx && key != wire.from && key != wire.to) value,
    ];
    final (:way, :looked) = lookAround(from, to, others, lane);
    final points = pointsOf(from, to, way, lane);
    // The path stays the same one, and where it looked can be somewhere else.
    if (old != null && listEquals(points, old.points)) return old.looked == looked ? old : (points: old.points, path: old.path, box: old.box, looked: looked);
    return _wayOf(points, looked);
  }

  Way _wayOf(List<Stop> points, [Rect? looked]) {
    final path = wayOf(points, arrow);
    return (points: points, path: path, box: path.getBounds().inflate(_besideWay), looked: looked);
  }

  /// Cards make room for a new one, and close up when one goes. The board moves along, so that
  /// most of them stay where they were in the window. A card that is new and open at once should
  /// not have to be looked for: the one that feeds it stays, and the new one is where the wire
  /// was let go.
  void _makeRoom(Map<String, Rect> before) {
    // A new card can have the name of one that is gone.
    if (!boxes.containsKey(_pressed)) _pressed = null;
    final isSame = before.length == boxes.length && boxes.keys.every(before.containsKey);
    for (final name in boxes.keys) {
      if (!before.containsKey(name)) _fresh[name] = (before: before, along: Offset.zero);
    }
    final box = boxes[chosen], own = box == null ? null : _fresh.remove(chosen);
    if (showsAll) return;
    if (own == null) {
      // Whoever drags a card wants it to move.
      if (isSame) return;
      Map<String, Offset> corners(Map<String, Rect> boxes) => {for (final MapEntry(:key, :value) in boxes.entries) key: value.topLeft};
      final by = shiftOfMost(corners(before), corners(boxes));
      _fresh.updateAll((_, one) => (before: one.before, along: one.along + by));
      return _look(moved(view, by * view.zoom));
    }
    // Whoever pressed on it sees it.
    if (_pressed == chosen) return;
    final from = wires.where((wire) => wire.to == chosen && own.before.containsKey(wire.from)).firstOrNull?.from;
    final by = (from == null ? own.along : own.before[from]!.topLeft - boxes[from]!.topLeft) - own.along;
    _look(revealing(moved(view, by * view.zoom), box!, sizeAbove));
  }

  // How it is seen.

  Size get size => _place?.size ?? Size.zero;

  /// Without the strip at the bottom where the buttons are.
  static Size sizeAboveOf(Size size) => Size(size.width, max(size.height - buttonsHeight, size.height / 2));
  Size get sizeAbove => sizeAboveOf(size);

  /// How large everything in the window was then (`system/larger.dart`).
  double _size = 1;
  Iterable<Rect> get _all => [...boxes.values, ...notes.values];

  /// The canvas has another place in the window. This comes just before it is painted, so nobody has
  /// to be told, and no frame shows the cards where they were.
  void settle(Rect place, {double size = 1}) {
    final old = _place;
    // Nothing fits into a board that is not shown, and it gets its size again later.
    if (place.isEmpty || place == old) return;
    final isOtherSize = size != _size;
    _place = place;
    _size = size;
    if (isOtherSize && old != null) {
      // Someone wants to have the cards larger or smaller too, and not only to have less room for them.
      showsAll = false;
      Offset middle(Size one) => sizeAboveOf(one).center(Offset.zero);
      view = moved(view, middle(place.size) - middle(old.size));
      _drag = null;
      scheduleMicrotask(() => _isOver ? null : seldom.ring());
      return;
    }
    final by = old == null ? 0.0 : old.top - place.top;
    // A warning above came or went. No card moves away from under the pointer for that.
    final same = moved(view, Offset(0, by));
    final canStay = !showsAll || (by != 0 && old!.width == place.width && showsEach(same, _all, sizeAbove));
    view = canStay ? same : showingAll(_all, sizeAbove);
    if (showsAll) isFar = isSimple(view);
    _drag = null;
    scheduleMicrotask(() => _isOver ? null : seldom.ring());
  }

  void _look(View next) {
    if (next == view) return;
    if (next.zoom != view.zoom) isZooming = true;
    view = next;
    _drag = null;
    // Nobody zooms, so the first picture is right already.
    if (showsAll) isFar = isSimple(view);
    _later?.cancel();
    _later = Timer(_still, () {
      isZooming = false;
      isFar = isSimple(view);
      notifyListeners();
      seldom.ring();
    });
  }

  /// The user looks somewhere else.
  void look(View next) {
    showsAll = false;
    _look(next);
    notifyListeners();
  }

  void seeAll() {
    showsAll = true;
    _look(showingAll(_all, sizeAbove));
    notifyListeners();
  }

  void reveal(String name) {
    if (boxes[name] case final box?) _look(revealing(view, box, sizeAbove));
    notifyListeners();
  }

  /// A card moved with the keyboard, and stays in sight. Only then the board moves by hand.
  void follow(String name, Offset at) => look(revealing(view, at & boxes[name]!.size, sizeAbove));

  /// Larger or smaller around the middle, or back to the real size.
  void zoomBy(double? factor) => look(zoomed(view, factor ?? 1 / view.zoom, size.center(Offset.zero)));

  // What is under a point of the window. The last card lies on top.

  String? _lastAt(Map<String, Rect> all, Offset at) {
    final point = toBoard(view, at);
    String? found;
    for (final MapEntry(:key, :value) in all.entries) {
      if (value.contains(point)) found = key;
    }
    return found;
  }

  String? cardAt(Offset at) => _lastAt(boxes, at);

  /// The card with the story there.
  String? noteAt(Offset at) => _lastAt(notes, at);
  Start? pointAt(Offset at) => startAt(toBoard(view, at), byName, boxes, view.zoom);

  Wire? wireNear(Offset at) {
    final point = toBoard(view, at), reach = _nearWire / view.zoom;
    return wireAt(point, [
      for (final MapEntry(key: wire, value: way) in ways.entries)
        if (way.box.inflate(reach).contains(point)) (wire, way.points),
    ], reach);
  }

  /// Without its wire, a chart would be about nothing.
  bool canCut(Wire wire) => byName[wire.to]?.chart == null;

  /// The card whose settings a click there opens or folds.
  String? foldAt(Offset at) {
    final name = isFar ? null : cardAt(at), fold = name == null ? null : foldOf(byName[name]!);
    if (fold == null) return null;
    final below = toBoard(view, at).dy - boxes[name]!.top;
    return below >= fold.top && below < fold.top + fold.height ? name : null;
  }

  // What somebody does.

  Held? get held => _held;
  Pulled? get pulled => _pulled;
  bool get isHolding => _held != null || _pulled != null;

  void hold(Held? held) {
    final isOther = held?.name != _held?.name;
    _held = held;
    _drag = null;
    notifyListeners();
    if (isOther) seldom.ring();
  }

  void pull(Pulled? pulled) {
    final isOther = pulled?.from != _pulled?.from;
    _pulled = pulled;
    if (isOther) closed = pulled == null ? const {} : closedTo(pulled.from.step, cards, wires);
    notifyListeners();
    if (isOther) seldom.ring();
  }

  /// The card follows the pointer. The board can move under it at the same time.
  Drag? get drag => _drag ??= switch (_held) {
    final held? when boxes.containsKey(held.name) => _dragOf(held),
    _ => null,
  };

  Drag _dragOf(Held held) {
    final box = (toBoard(view, held.pointer) - held.grip) & boxes[held.name]!.size;
    final others = [for (final MapEntry(:key, :value) in boxes.entries) if (key != held.name) value];
    return (box: box, landing: nearestPlace(box, others, isSnapping: isSnapping) & box.size, others: others);
  }

  Aim aimAt(Offset pointer) {
    final card = cardAt(pointer);
    return (card: card, isClosed: closed.contains(card), at: toBoard(view, pointer));
  }

  /// The card where the wire would end that is pulled.
  String? get target => switch (_pulled) {
    null => null,
    Pulled(:final pointer) => switch (aimAt(pointer)) { (:final card, isClosed: false, at: _) => card, _ => null },
  };

  set waiting(({Start from, Offset at})? wire) {
    if (wire == _waiting) return;
    _waiting = wire;
    notifyListeners();
  }

  /// The wires that end in no card yet.
  List<(Offset, Offset)> get loose => [
    if (_waiting case (:final from, :final at)) (startOf(from), at),
    if (_pulled case (:final from, start: _, :final pointer)) (startOf(from), toBoard(view, pointer)),
  ];

  Offset placeOf(String name) => name == _held?.name && drag != null ? drag!.box.topLeft : boxes[name]?.topLeft ?? Offset.zero;
  Offset startOf(Start from) => byName[from.step] == null ? Offset.zero : resultPoint(byName[from.step]!, placeOf(from.step), from.result);
  bool moves(Wire wire) => _held != null && (wire.from == _held!.name || wire.to == _held!.name);

  /// The wires of the card that is dragged. They go straight.
  List<(Wire, Way)> get heldWays => [
    for (final wire in wires)
      if (moves(wire))
        if (endsOf(wire, byName, placeOf) case (final from, final to)) (wire, _wayOf(pointsOf(from, to, null, _lanes[wire]))),
  ];

  /// The wire that was clicked. It may be gone, or be another one now.
  Wire? get picked => wires.contains(_clicked) ? _clicked : null;
  set picked(Wire? wire) {
    if (wire == _clicked) return;
    _clicked = wire;
    notifyListeners();
    seldom.ring();
  }

  Offset? get middleOfPicked => switch (ways[picked]) { final way? => toWindow(view, middleOf(way.points)), null => null };

  String? get overFold => _overFold;
  set overFold(String? name) {
    if (name == _overFold) return;
    _overFold = name;
    notifyListeners();
  }

  void press(String name) => _pressed = name;

  /// Somebody opens or folds the settings of a card. The line that was clicked stays under the pointer if there is room below.
  void turnFold(String name, {required bool isOpen}) {
    showsAll = false;
    _opening = isOpen ? name : null;
  }

  void repaint() => notifyListeners();
}
