// Numbers in two directions: a matrix, two directions of a tensor, or one slice of a scan. A colour
// says how large each number is, and from near one reads the numbers themselves.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../look/colours.dart';
import '../../look/theme.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../../parts/button.dart';
import '../../parts/list.dart';
import '../../state.dart' show inGroups;
import '../lens.dart';
import 'cells.dart';
import 'plane_sides.dart';
import 'plane_view.dart';
import 'sight.dart';
import 'toned.dart';

/// One direction of a scan: how far a step is, and from which side of the body it goes to which.
typedef Side = ({double? step, String? from, String? to});

/// What stands in a plane, as the core counted it.
extension type Sum(Json json) {
  double? get low => _number('low');
  double? get high => _number('high');
  double? get mean => _number('mean');
  List<double>? get middle => json['middle'] == null ? null : [for (final one in json['middle'] as List) (one as num).toDouble()];
  Cell? get lowAt => _cell('low_at');
  Cell? get highAt => _cell('high_at');
  Cell? get oddAt => _cell('odd_at');
  int get numbers => json['numbers'];
  int get nan => json['nan'];
  int get endless => (json['above'] as int) + (json['below'] as int);
  int get missing => json['missing'];

  /// So many of the numbers stand for all of them in the spread.
  int get sorted => json['sorted'];
  List<int> get spread => (json['spread'] as List).cast();
  List<int> get spreadMiddle => (json['spread_middle'] as List).cast();
  List<Unusual> get rows => _unusual('rows');
  List<Unusual> get columns => _unusual('columns');

  double? _number(String name) => (json[name] as num?)?.toDouble();
  Cell? _cell(String name) => json[name] == null ? null : (row: (json[name] as List)[0] as int, column: (json[name] as List)[1] as int);
  List<Unusual> _unusual(String name) => [for (final one in (json[name] as List).cast<Json>()) (at: one['at'], why: one['why'], mean: (one['mean'] as num?)?.toDouble())];
}

typedef Cell = ({int row, int column});

/// A row or column that is not like the others. `why` is `high`, `low`, `same` or `none`.
typedef Unusual = ({int at, String why, double? mean});

/// The place that somebody picked, in all directions of the file, and what is known about it.
class Pick {
  Pick(this.at);
  final List<int> at;
  double? value;

  /// The number with all of its digits as the file has it, and why it is none: `nan`, `above`,
  /// `below` or `missing`.
  String? words, odd;
  bool isKnown = false;

  /// All of its row and all of its column.
  Cells? row, column;
}

class PlaneLens extends Lens {
  PlaneLens(this.thing) {
    final more = thing.about.more;
    shape = (more['shape'] as List).cast();
    type = more['type'];
    all = more['all'];
    there = more['there'];
    scale = (more['scale'] as List?)?.cast<num>().map((one) => one.toDouble()).toList();
    sides = [for (final one in (more['sides'] as List? ?? const []).cast<Json>()) (step: (one['step'] as num?)?.toDouble(), from: one['from'], to: one['to'])];
    unit = more['unit'];
    // The middle of a body says more than its edge.
    at = [for (var axis = 0; axis < shape.length; axis++) isScan && axis < 3 ? shape[axis] ~/ 2 : 0];
    _plane = !isScan ? (shape.length - 2, shape.length - 1) : views.values.firstOrNull ?? (1, 0);
    // A scan has the same colours in all of its slices, unless that is a lot to read.
    isForAll = isScan && shape.length > 2 && thing.about.bytes < _few;
    _turned();
  }

  final OneThing thing;
  late final List<int> shape;
  late final String type;

  /// How many numbers there should be, and how many the file has.
  late final int all, there;
  late final List<double>? scale;
  late final List<Side> sides;
  late final String? unit;
  bool get isScan => sides.isNotEmpty;

  static const _few = 200 * 1000 * 1000;

  // Which plane.

  (int down, int across) _plane = (0, 1);
  int get down => _plane.$1;
  int get across => _plane.$2;

  /// The place in each direction. In the two of the plane, it does not count.
  late List<int> at;

  /// The directions that a slider goes through.
  List<int> get others => [for (var axis = 0; axis < shape.length; axis++) if (axis != down && axis != across && shape[axis] > 1) axis];

  /// The three sides from which one looks at a scan, as the directions down and across.
  late final Map<String, (int, int)> views = _viewsOf();

  Map<String, (int, int)> _viewsOf() {
    // If the file does not say which direction is which, they are as most files have them.
    int axisOf(String side, int usual) => knowsSides ? sides.indexWhere((one) => one.from == side || one.to == side) : usual;
    final right = axisOf('left', 0), front = axisOf('front', 1), up = axisOf('top', 2);
    // One slice alone shows only from one side.
    bool isThere((int, int) plane) => plane.$1 != plane.$2 && min(plane.$1, plane.$2) >= 0 && max(plane.$1, plane.$2) < shape.length;
    return {for (final (name, plane) in [('From above', (front, right)), ('From the front', (up, right)), ('From the side', (up, front))]) if (isThere(plane)) name: plane};
  }

  /// Which of them shows, if it is one of them.
  String? get view => views.entries.where((one) => one.value == _plane).firstOrNull?.key;
  bool get knowsSides => sides.isNotEmpty && sides.first.from != null;

  late Sight sight;

  void _turned() {
    final isKnown = isScan && sides.length > max(down, across);
    double step(int axis) => isKnown ? sides[axis].step ?? 1 : 1;
    // What is above or at the front of a body is above, and its left is at the left.
    bool isAway(int axis, Set<String> wanted) => isKnown && wanted.contains(sides[axis].to);
    sight = Sight(
      rows: shape[down], columns: shape[across], isTrue: isKnown, ratio: isKnown ? (step(down) / step(across)).clamp(0.05, 20.0) : 1,
      isUpward: isKnown && !isAway(down, const {'bottom', 'back'}), isBackward: isAway(across, const {'left', 'front'}),
    )..addListener(_onSight);
    _sum = _asks = null;
    _cells = _whole = wholeToned.cells = cellsToned.cells = null;
    unawaited(_load());
  }

  /// Shows these two directions.
  void turn({int? down, int? across}) {
    var (y, x) = (down ?? this.down, across ?? this.across);
    // Whoever takes the one that the other has gets both exchanged.
    if (y == x) down != null ? x = this.down : y = this.across;
    if ((y, x) == _plane) return;
    _plane = (y, x);
    // From another side, somebody still wants to see the place that was picked.
    if (chosen case final chosen?) at = [...chosen.at];
    _change();
  }

  void go(int axis, int place) {
    final to = place.clamp(0, shape[axis] - 1);
    if (to == at[axis]) return;
    at = [...at]..[axis] = to;
    _sum = null;
    _asks = null;
    unawaited(_load());
    tell();
  }

  void _change() {
    final old = sight, room = old.room;
    _turned();
    sight.room = room;
    WidgetsBinding.instance.addPostFrameCallback((_) => old.dispose());
    // It has another row and another column now.
    if (chosen case final chosen?) pickCell(chosen.at[down], chosen.at[across]);
    tell();
  }

  Json get _of => {'down': down, 'across': across, 'at': at};

  // What is in it.

  Sum? get sum => _sum;
  Sum? _sum;
  Sum? _sumOfAll;

  /// What the plane has to be read for, if that is a lot.
  HeavyRead? get asks => _asks;
  HeavyRead? _asks;
  bool _knows = false;

  /// What all planes have to be read for, if they shall have the same colours and that is a lot.
  HeavyRead? get asksForAll => _asksForAll;
  HeavyRead? _asksForAll;
  bool _knowsForAll = false;

  /// Whether all of them are read now, which can take a while.
  bool get isReadingAll => isForAll && _knowsForAll && _sumOfAll == null && _trouble == null;
  String? get trouble => _trouble;
  String? _trouble;

  /// All of the plane in few places, and the part that shows.
  Cells? get whole => _whole;
  Cells? _whole, _cells;
  Cells? get cells => _cells;
  final wholeToned = Toned(), cellsToned = Toned();

  final _newest = Newest();

  /// How many points of the screen are one of ours.
  double sharp = 1;

  bool get isEmpty => all == 0;

  static bool _isSame(List<int> one, List<int> other) => one.length == other.length && [for (var i = 0; i < one.length; i++) one[i] == other[i]].every((is_) => is_);

  Future<void> _load() async {
    if (isEmpty) return;
    await _newest.ask((signal) async {
      final of = _of, at = this.at, wasPlane = _plane;
      bool isOld() => signal.isOver || isGone || wasPlane != _plane || !_isSame(at, this.at);
      try {
        if (_sum == null && _asks == null) {
          final said = await thing.ask({'is': 'sum', 'of': of}, knows: _knows, signal: signal);
          if (isOld()) return;
          if (said['asks'] case final Json asks) {
            _asks = HeavyRead(asks);
            _toStart();
          } else {
            _sum = Sum(said);
          }
        }
        if (isForAll && _sumOfAll == null && _asksForAll == null) {
          final said = await thing.ask(const {'is': 'all'}, knows: _knowsForAll, signal: signal);
          if (signal.isOver || isGone) return;
          if (said['asks'] case final Json asks) {
            // Nobody asked for it yet if a scan has it from the start. Then each slice has its own.
            _wantsAll ? _asksForAll = HeavyRead(asks) : isForAll = false;
          } else {
            _sumOfAll = Sum(said);
          }
        }
        if (_whole == null && _sum != null || _wholeAt != null && !_isSame(_wholeAt!, at)) {
          final said = await _window(of, 0, sight.rows, 0, sight.columns, Size.square(_small), signal);
          if (isOld()) return;
          _whole = said;
          _wholeAt = at;
          wholeToned.cells = said;
        }
        if (_part case (:final part, :final most)) {
          final said = await _window(of, part.fromRow, part.toRow, part.fromColumn, part.toColumn, most, signal);
          if (isOld()) return;
          if (said != null) {
            _cells = said;
            cellsToned.cells = said;
          }
        }
        _trouble = null;
      } on Object catch (error) {
        if (signal.isOver || isGone) return;
        _trouble = wordsOf(error);
      }
      tell();
    });
  }

  /// Until somebody says yes to all of it, its first numbers show as they are.
  void _toStart() => sight.look(zoom: 8 / max(1e-9, sight.cellAt(1).shortestSide), middle: Offset.zero);

  List<int>? _wholeAt;
  static const _small = 320.0;

  /// What the stage needs now: a bit more than what shows, and not more places than it has points.
  ({({int fromRow, int toRow, int fromColumn, int toColumn}) part, Size most})? get _part {
    if (sight.room.isEmpty) return null;
    const more = 0.1;
    // So wide is a place at least, in points of the screen.
    final sharp = this.sharp / 1.5;
    final part = sight.seen(more: more), cell = sight.cell;
    return (part: part, most: Size((part.toColumn - part.fromColumn) * cell.width * sharp, (part.toRow - part.fromRow) * cell.height * sharp));
  }

  Future<Cells?> _window(Json of, int fromRow, int toRow, int fromColumn, int toColumn, Size most, Signal? signal) async {
    if (toRow <= fromRow || toColumn <= fromColumn) return null;
    final said = await thing.ask({
      'is': 'window', 'of': of, 'rows': [fromRow, toRow], 'columns': [fromColumn, toColumn], 'most': [most.height.ceil(), most.width.ceil()], 'mean': _showing == 'mean',
    }, knows: _knows, signal: signal);
    return said['asks'] == null ? Cells(said, rows: sight.rows, columns: sight.columns) : null;
  }

  /// Asks for what shows, unless it is there already and is fine enough.
  void _onSight() {
    final cells = _cells;
    if (cells != null && cells.covers(sight.seen())) {
      final wanted = _part!, part = wanted.part;
      bool isFine(int step, int many, double most) => step == 1 || many / step > most / 2;
      if (isFine(cells.stepDown, part.toRow - part.fromRow, wanted.most.height) && isFine(cells.stepAcross, part.toColumn - part.fromColumn, wanted.most.width)) return;
    }
    unawaited(_load());
  }

  /// The stage has another size.
  void lay(Size room, double sharp) {
    if (room == sight.room && sharp == this.sharp) return;
    final isFirst = sight.room.isEmpty;
    sight.room = room;
    this.sharp = sharp;
    if (isFirst && _asks != null) _toStart();
    _onSight();
  }

  void sayYes() {
    _knows = true;
    _asks = null;
    sight.showAll();
    unawaited(_load());
    tell();
  }

  // Colours.

  /// `all` or `middle`: without the 1 of 100 at each end.
  String get reach => _reach;
  String _reach = 'all';
  set reach(String next) {
    _reach = next;
    tell();
  }

  /// One of `picks`.
  String get showing => _showing;
  String _showing = 'far';
  set showing(String next) {
    _showing = next;
    if (next == 'mean') {
      _cells = _whole = null;
      unawaited(_load());
    }
    tell();
  }

  /// Whether all planes of the file have the same colours.
  late bool isForAll;
  bool _wantsAll = false;
  void forAll({required bool isOn}) {
    isForAll = _wantsAll = isOn;
    _asksForAll = null;
    unawaited(_load());
    tell();
  }

  void sayYesForAll() {
    _knowsForAll = true;
    _asksForAll = null;
    unawaited(_load());
    tell();
  }

  /// Whether what is below nothing has another colour. A scan has numbers there that mean nothing.
  late bool isTwoSided = !isScan;
  void twoSided({required bool isOn}) {
    isTwoSided = isOn;
    tell();
  }

  /// What the colours come from.
  Sum? get _shown => isForAll ? _sumOfAll ?? _sum : _sum;
  bool get canBeTwoSided => (_shown?.low ?? 0) < 0 && (_shown?.high ?? 0) > 0;

  /// The middle ones can all be the same number, and then only all of them say something.
  bool get isMiddle => _reach == 'middle' && _shown?.middle != null && _shown!.middle![0] < _shown!.middle![1];

  Shade? shadeIn(Colours colours) {
    final sum = _shown, ends = sum == null ? _cells?.ends : null;
    var (from, to) = (sum?.low ?? ends?.low ?? 0, sum?.high ?? ends?.high ?? 1);
    if (isMiddle) (from, to) = (sum!.middle![0], sum.middle![1]);
    if (type == 'bool') (from, to) = (0, 1);
    final hasMiddle = isTwoSided && from < 0 && to > 0;
    return Shade(from: from, to: to, usual: hasMiddle ? 0 : sum?.mean ?? (from + to) / 2, hasMiddle: hasMiddle, pick: _showing, colours: colours);
  }

  /// The colours of now, for both pictures.
  void toneIn(Colours colours) {
    final shade = shadeIn(colours);
    wholeToned.shade = shade;
    cellsToned.shade = shade;
  }

  // What is picked.

  Pick? chosen;
  final _picking = Newest();

  /// Whether the picked place lies on the plane that shows, and where.
  bool get isChosenHere => chosen != null && others.every((axis) => chosen!.at[axis] == at[axis]);
  Cell? get chosenCell => isChosenHere ? (row: chosen!.at[down], column: chosen!.at[across]) : null;

  void pickCell(int row, int column) {
    final pick = chosen = Pick([...at]..[down] = row.clamp(0, sight.rows - 1)..[across] = column.clamp(0, sight.columns - 1));
    tell();
    unawaited(_picking.ask((signal) => _know(pick, signal)));
  }

  Future<void> _know(Pick pick, Signal signal) async {
    final of = _of, row = pick.at[down], column = pick.at[across];
    bool isOld() => signal.isOver || isGone || !identical(pick, chosen);
    try {
      final said = await thing.ask({'is': 'place', 'at': pick.at}, signal: signal);
      if (isOld()) return;
      pick
        ..value = (said['value'] as num?)?.toDouble()
        ..words = said['words']
        ..odd = said['odd']
        ..isKnown = true;
      tell();
      pick.row = await _window(of, row, row + 1, 0, sight.columns, const Size(240, 1), signal);
      if (isOld()) return;
      pick.column = await _window(of, 0, sight.rows, column, column + 1, const Size(1, 240), signal);
      if (isOld()) return;
    } on Object catch (error) {
      if (isOld()) return;
      _trouble = wordsOf(error);
    }
    tell();
  }

  /// Picks what is under the pointer. If that place stands for many numbers, it is the one whose
  /// colour one saw there.
  void pickUnder(Cell cell) {
    final cells = _cells;
    if (cells == null || cells.isSingle || !cells.has(cell.row, cell.column)) return pickCell(cell.row, cell.column);
    final y = (cell.row - cells.fromRow) ~/ cells.stepDown, x = (cell.column - cells.fromColumn) ~/ cells.stepAcross;
    final fromRow = cells.fromRow + y * cells.stepDown, fromColumn = cells.fromColumn + x * cells.stepAcross;
    unawaited(_picking.ask((signal) => _find(fromRow, min(sight.rows, fromRow + cells.stepDown), fromColumn, min(sight.columns, fromColumn + cells.stepAcross), signal)));
  }

  Future<void> _find(int fromRow, int toRow, int fromColumn, int toColumn, Signal signal) async {
    try {
      // Each time, the place is a small part of the one before.
      while (true) {
        final part = await _window(_of, fromRow, toRow, fromColumn, toColumn, const Size.square(64), signal);
        if (signal.isOver || isGone || part == null) return;
        final best = _best(part);
        fromRow = max(fromRow, part.fromRow + best ~/ part.wide * part.stepDown);
        fromColumn = max(fromColumn, part.fromColumn + best % part.wide * part.stepAcross);
        if (part.isSingle) return pickCell(fromRow, fromColumn);
        toRow = min(toRow, part.fromRow + (best ~/ part.wide + 1) * part.stepDown);
        toColumn = min(toColumn, part.fromColumn + (best % part.wide + 1) * part.stepAcross);
      }
    } on Object catch (error) {
      if (signal.isOver || isGone) return;
      _trouble = wordsOf(error);
      tell();
    }
  }

  int _best(Cells cells) {
    final usual = isTwoSided && canBeTwoSided ? 0.0 : _shown?.mean ?? 0;
    var best = 0, far = double.negativeInfinity;
    for (var place = 0; place < cells.low.length; place++) {
      // Whatever is no number was seen first.
      if (cells.isOdd(place)) return place;
      if (cells.isEmpty(place)) continue;
      final low = cells.low[place], top = cells.top[place];
      final now = switch (_showing) { 'high' => top, 'low' => -low, _ => max((top - usual).abs(), (low - usual).abs()) };
      if (now > far) (best, far) = (place, now);
    }
    return best;
  }

  /// Goes to a cell and picks it, from near enough to read it.
  void goTo(int row, int column) {
    sight.bring(row, column, isNear: true);
    pickCell(row, column);
  }

  /// To the picked place, also if it lies on another plane.
  void toChosen() {
    final chosen = this.chosen;
    if (chosen == null) return;
    if (!isChosenHere) {
      at = [...chosen.at];
      _sum = null;
      unawaited(_load());
    }
    sight.bring(chosen.at[down], chosen.at[across]);
    tell();
  }

  // Words.

  /// What a direction is called. A scan has names for them, and an array only numbers.
  String nameOf(int axis) {
    if (!isScan) return 'Axis $axis';
    final (:from, :to, step: _) = sides[axis];
    if (axis > 2) return axis == 3 ? 'Time' : 'Axis $axis';
    return from == null ? 'Axis $axis' : '${from[0].toUpperCase()}${from.substring(1)} to $to';
  }

  @override
  String get words => '${shape.map(inGroups).join(' x ')} ${type == 'bool' ? 'times true or false' : 'numbers'}, $type';

  @override
  Widget stage(BuildContext context) => PlaneView(this);
  @override
  Widget groups(BuildContext context) => PlaneGroups(this);
  @override
  Widget overview(BuildContext context) => PlaneOverview(this);
  @override
  Widget picked(BuildContext context) => PlanePicked(this);

  @override
  List<Widget> tools(BuildContext context) => [
    if (!(_cells?.isSingle ?? true)) PickList(
      words: 'What each place shows', isLow: true, value: _showing, all: [for (final MapEntry(:key, :value) in picks.entries) Choice(key, words: value)],
      onPick: (next) => showing = next,
    ),
    ListenableBuilder(listenable: sight, builder: (context, _) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
      SignButton(words: 'Smaller (-)', sign: 'm3 8h10', isLow: true, isOff: sight.zoom <= 1, onPress: () => _zoom(1 / 1.5)),
      SignButton(words: 'Larger (+)', sign: Signs.add, isLow: true, isOff: sight.zoom >= sight.mostZoom, onPress: () => _zoom(1.5)),
    ])),
  ];

  void _zoom(double by) => sight.zoomAt(by, sight.room.center(Offset.zero));

  @override
  bool onKey(KeyEvent event) {
    switch (event.character) {
      case '+' || '=': _zoom(1.5);
      case '-': _zoom(1 / 1.5);
      case '0': sight.showAll();
      default: return false;
    }
    return true;
  }

  @override
  void dispose() {
    _newest.dispose();
    _picking.dispose();
    wholeToned.dispose();
    cellsToned.dispose();
    sight.dispose();
    super.dispose();
  }
}
