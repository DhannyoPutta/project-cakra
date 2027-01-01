// Things in space: molecules, clouds of points from a scan, and shapes to print. One turns them,
// goes closer and into them, and picks a point to see what it is and what lies around it.

import 'dart:async';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../look/colours.dart';
import '../../look/theme.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../../parts/button.dart';
import '../../parts/list.dart';
import '../../state.dart' show inGroups;
import '../lens.dart';
import '../span.dart';
import 'drawing.dart';
import 'solid.dart';
import 'space_sides.dart';
import 'space_view.dart';
import 'tones.dart';
import 'turning.dart';

/// A point that somebody picked, and what is known about it.
class Point {
  Point(this.id, this.at, this.model);

  /// Its name for the core, its place from the origin of the file, and in which model it is.
  final int id, model;
  final Place at;

  /// `CA of HIS 57 in A`, or nothing if it has no name.
  String? words;

  /// Where it is as the file says it.
  Place? place;
  List<(String, String)> facts = const [];
  Color? colour;

  /// The nearest ones, and how many there are in all, up to so far away.
  List<Near> near = const [];
  int? nearAll;
  bool get isKnown => place != null;
}

typedef Near = ({int id, double away, String? words, Place place});

/// How atoms show.
enum As { filled, balls, chain }

class SpaceLens extends Lens {
  SpaceLens(this.thing) : turning = Turning(up: switch (thing.about.kind) { 'pdb' || 'xyz' => null, 'obj' => 1, _ => 2 }) {
    turning.addListener(_onTurn);
    unawaited(_load());
  }

  final OneThing thing;
  final Turning turning;

  Sum? get sum => _sum;
  Sum? _sum;
  HeavyRead? get asks => _asks;
  HeavyRead? _asks;
  bool _knows = false;
  String? get trouble => _trouble;
  String? _trouble;

  // What shows.

  /// Some of all of it, and all of what is near, once somebody went there.
  Solid? _whole, _near;
  bool _hasBegun = false;

  /// Whether there is more of it here than further away.
  bool get isNear => _near != null;
  (Place, Place)? _nearBox;
  Solid? get solid => _solid;
  Solid? _solid;
  final _newest = Newest();

  /// So many points or faces are drawn at most.
  static const most = 100000;

  /// So far apart the points of a cloud are about, for how large they are drawn.
  double _apart = 1;

  Json _part(int most, Place low, Place high) => {
    'is': 'part', 'most': most, 'model': model, if (hidden.isNotEmpty) 'hide': {'by': _way, 'groups': hidden.toList()},
    if (isCut || low.x.isFinite) 'within': [[for (var axis = 0; axis < 3; axis++) _endOf(low, axis, true)], [for (var axis = 0; axis < 3; axis++) _endOf(high, axis, false)]],
  };

  double _endOf(Place end, int axis, bool isLow) {
    // No place is further away than this.
    const beyond = 1e30;
    final own = end.on(axis).clamp(-beyond, beyond);
    if (!isCut || axis != cutAxis) return own;
    return isLow ? max(own, _placeAt(cut!.from)) : min(own, _placeAt(cut!.to));
  }

  static const _noLow = (x: double.negativeInfinity, y: double.negativeInfinity, z: double.negativeInfinity), _noHigh = (x: double.infinity, y: double.infinity, z: double.infinity);

  Future<void> _load() => _newest.ask((signal) async {
    Future<Solid?> part(Place low, Place high) async {
      final said = await thing.ask(_part(most, low, high), knows: _knows, signal: signal);
      return signal.isOver || isGone || said['asks'] != null ? null : Solid(said);
    }

    try {
      if (_sum == null) {
        final said = await thing.ask(const {'is': 'sum'}, knows: _knows, signal: signal);
        if (signal.isOver || isGone) return;
        if (said['asks'] case final Json asks) {
          _asks = HeavyRead(asks);
          return tell();
        }
        _begin(Sum(said));
      }
      if (_whole == null) {
        final version = _version, said = await part(_noLow, _noHigh);
        if (said == null || version != _version) return;
        _near = _nearBox = null;
        _whole = said;
        if (!_hasBegun) turning.begin((_sum!.low - _sum!.origin + (_sum!.high - _sum!.origin)) * 0.5, said.points, rim: _rim);
        _hasBegun = true;
        _putTogether();
      }
      if (_wanted case final box?) {
        final version = _version, said = await part(box.$1, box.$2);
        if (said == null || version != _version) return;
        _near = said;
        _nearBox = box;
        _putTogether();
      }
      _trouble = null;
    } on Object catch (error) {
      if (signal.isOver || isGone) return;
      _trouble = wordsOf(error);
    }
    tell();
  });

  /// Counts up when something else has to be shown, so that an answer to an older question is no
  /// answer any more.
  int _version = 0;
  void _again() {
    _version++;
    _whole = null;
    unawaited(_load());
    tell();
  }

  void _begin(Sum sum) {
    _sum = sum;
    // One colour for everything says nothing, as for a protein without any other part.
    final by = sum.by.where((one) => one.groups.length > 1).firstOrNull ?? sum.by.firstOrNull;
    _tonesBy = sum.hasColours ? 'colours' : by != null ? by.name : sum.isAtoms || sum.faces > 0 ? 'one' : 'height';
    _as = sum.points > 600 ? As.filled : As.balls;
    cutAxis = turning.up ?? 2;
  }

  void _putTogether() {
    _solid = _near == null ? _whole : _whole!.and(_near!, _nearBox!.$1, _nearBox!.$2);
    final some = _near ?? _whole!, size = _near == null ? turning.far : (_nearBox!.$2 - _nearBox!.$1).long / 2;
    _apart = size / sqrt(max(1, some.ids.length)) * 1.3;
    _drawing = null;
  }

  /// The box that has to be asked for, if somebody went so close that one sees that points are
  /// missing, and it is not there yet.
  (Place, Place)? get _wanted {
    final whole = _whole;
    if (whole == null || whole.shown >= whole.all || turning.zoom < 1.5 || turning.room.isEmpty) return null;
    Place all(double one) => (x: one, y: one, z: one);
    final reach = turning.reach, low = turning.middle - all(reach), high = turning.middle + all(reach);
    if (_nearBox case (final from, final to)) {
      final isIn = [for (var axis = 0; axis < 3; axis++) from.on(axis) <= low.on(axis) && to.on(axis) >= high.on(axis)].every((isIn) => isIn);
      // It is fine enough if it is all that is there, or not much larger than what shows.
      if (isIn && (_near!.shown >= _near!.all || to.x - from.x < 4 * reach)) return null;
    }
    // A bit more, so that the next small move needs nothing new.
    return (turning.middle - all(reach * 1.5), turning.middle + all(reach * 1.5));
  }

  void _onTurn() => _wanted == null ? null : unawaited(_load());

  /// An atom reaches so far around its middle.
  double get _rim => sum!.isAtoms ? 1.4 : 0;

  /// The stage has another size.
  void lay(Size room) {
    turning.room = room;
    if (_whole case final whole?) turning.fit(whole.points, rim: _rim);
  }

  void sayYes() {
    _knows = true;
    _asks = null;
    unawaited(_load());
    tell();
  }

  // Groups.

  /// Which ones of the way that the colours have do not show.
  Set<int> hidden = const {};

  /// The way to group that the colours have. Nothing is hidden by any other.
  int get _way => max(0, sum!.by.indexWhere((one) => one.name == tonesBy));
  Grouping? get grouping => sum!.by.where((one) => one.name == tonesBy).firstOrNull;

  void hide(int group, {required bool isHidden}) {
    hidden = isHidden ? {...hidden, group} : ({...hidden}..remove(group));
    _again();
  }

  void showAllGroups() {
    hidden = const {};
    _again();
  }

  /// Hides all but one of them.
  void showOnly(int group) {
    hidden = {for (var one = 0; one < grouping!.groups.length; one++) if (one != group) one};
    _again();
  }

  // Colours.

  /// What the colours say: one of the names of `Sum.by`, `colours` of the file, `measure`, `height`
  /// or only `one` colour.
  String get tonesBy => _tonesBy;
  String _tonesBy = 'one';
  set tonesBy(String next) {
    if (next == _tonesBy) return;
    final hadHidden = hidden.isNotEmpty;
    _tonesBy = next;
    _drawing = null;
    hidden = const {};
    hadHidden ? _again() : tell();
  }

  bool get hasMeasures => sum!.chains.isNotEmpty;
  late final double mostMeasure = max(1, sum!.chains.expand((one) => one.measures).fold(0, max));

  As get showsAs => _as;
  As _as = As.filled;
  set showsAs(As next) {
    _as = next;
    _drawing = null;
    tell();
  }

  /// The atoms as they are in the last answer, with the colours of this look.
  Drawing? drawingIn(Colours colours) {
    final solid = this.solid;
    if (solid == null) return null;
    if (_drawing != null && identical(colours, _drawnIn)) return _drawing;
    _drawnIn = colours;
    return _drawing = _draw(solid, Tones(this, solid, colours));
  }

  Drawing? _drawing;
  Colours? _drawnIn;

  /// Of each face that is drawn, which one it was cut from.
  List<int>? _cutFrom;

  Drawing _draw(Solid solid, Tones tones) {
    // A colour that stands for a number has to stay as it is.
    final keep = const ['colours', 'height', 'measure'].contains(_tonesBy) ? 205 : 110;
    final discs = Discs(), points = solid.points, many = solid.ids.length;
    void dot(int point, double wide, {bool isBall = false}) =>
      discs.add(points[3 * point], points[3 * point + 1], points[3 * point + 2], wide, tones.ofPoint(point), of: point, kind: isBall ? Kind.ball : Kind.plain);
    if (solid.hasFaces) {
      final all = solid.faces.length ~/ 3, own = Int32List.fromList([for (var face = 0; face < all; face++) tones.ofFace(face)]);
      for (final point in solid.loose) {
        dot(point, 0);
      }
      _cutFrom = null;
      // With many faces, each of them is small already.
      if (all > 30000) return Drawing(discs: discs, points: points, faces: solid.faces, tones: own, least: 1.5, keep: max(keep, 150));
      final cut = cutFaces(points, solid.faces, turning.far / 10);
      _cutFrom = cut.from;
      return Drawing(discs: discs, points: cut.points, faces: cut.faces, tones: Int32List.fromList([for (final face in cut.from) own[face]]), least: 1.5, keep: max(keep, 150));
    }
    if (!sum!.isAtoms) {
      for (var point = 0; point < many; point++) {
        dot(point, _apart);
      }
      return Drawing(discs: discs, least: 1.1, most: 4, keep: keep);
    }
    final places = {if (_as == As.chain) for (final (point, id) in solid.ids.indexed) id: point};
    if (_as == As.chain && _drawChains(solid, discs, tones, places)) {
      // What belongs to no chain, such as a ligand, shows as it is.
      final isChain = tones.isOfChain;
      for (var point = 0; point < many; point++) {
        if (!isChain(point)) dot(point, tones.wide(point) * 0.45, isBall: true);
      }
      return Drawing(discs: discs, keep: keep);
    }
    final isFilled = _as == As.filled;
    for (var point = 0; point < many; point++) {
      dot(point, tones.wide(point) * (isFilled ? 0.8 : 0.26), isBall: true);
    }
    if (!isFilled) {
      // With very many, nobody sees the single parts of a line any more.
      final parts = (_parts / max(1, solid.bonds.length)).ceil().clamp(2, 60);
      for (var i = 0; i + 1 < solid.bonds.length; i += 2) {
        final from = solid.bonds[i], to = solid.bonds[i + 1];
        discs.line(solid.placeOf(from), solid.placeOf(to), 0.13, tones.ofPoint(from), tones.ofPoint(to), after: tones.wide(from) * 0.24, before: tones.wide(to) * 0.24, most: parts);
      }
    }
    return Drawing(discs: discs, keep: keep);
  }

  /// So many discs are in all lines together, about.
  static const _parts = 60000;

  /// A smooth line through the middle of each part of a chain. Gives whether there is one.
  bool _drawChains(Solid solid, Discs discs, Tones tones, Map<int, int> places) {
    // The chains are told for the first model. In the others, the same atoms come in the same order.
    final from = sum!.models > 1 ? model * (sum!.points ~/ sum!.models) : 0;
    final most = (_parts / 2 / max(1, sum!.chains.fold(0, (all, one) => all + one.first.length))).ceil().clamp(3, 40);
    for (final chain in sum!.chains) {
      final line = [for (final first in chain.first) places[from + first]];
      Place? at(int i) => i < 0 || i >= line.length || line[i] == null ? null : solid.placeOf(line[i]!);
      // Further apart than this, some parts between them are missing.
      const apart = 8.5;
      bool isNext(Place? one, Place? other) => one != null && other != null && (one - other).long < apart;
      for (var i = 0; i < line.length; i++) {
        final here = at(i), next = at(i + 1);
        if (here == null) continue;
        final tone = tones.ofPoint(line[i]!), wide = tones.isWide(line[i]!) ? 0.95 : 0.45;
        discs.bead(here, wide, tone, of: line[i]!);
        if (!isNext(here, next)) continue;
        final before = isNext(at(i - 1), here) ? at(i - 1)! : here, after = isNext(next, at(i + 2)) ? at(i + 2)! : next!;
        final nextTone = tones.ofPoint(line[i + 1]!), nextWide = tones.isWide(line[i + 1]!) ? 0.95 : 0.45;
        final steps = ((next! - here).long / 0.25).ceil().clamp(1, most);
        for (var step = 1; step < steps; step++) {
          final t = step / steps, t2 = t * t, t3 = t2 * t;
          final place = (here * 2 + (next - before) * t + (before * 2 - here * 5 + next * 4 - after) * t2 + (here * 3 - before - next * 3 + after) * t3) * 0.5;
          discs.bead(place, wide + (nextWide - wide) * t, t < 0.5 ? tone : nextTone);
        }
      }
    }
    return discs.many > 0;
  }

  // Several models, such as moments of a movement.

  int get model => _model;
  int _model = 0;
  set model(int next) {
    if (next == _model) return;
    _model = next;
    _again();
  }

  // Only what lies between two places.

  late int cutAxis;

  /// Counted in the 120 steps of `Sum.heights`. Nothing is cut away while it has all of them.
  Span? cut;
  static const steps = 120.0;
  bool get isCut => cut != null && !cut!.isAll;

  /// A step as a place, counted from the origin.
  double _placeAt(double step) {
    final sum = this.sum!, low = (sum.low - sum.origin).on(cutAxis), long = sum.size.on(cutAxis);
    // At the ends, nothing may be lost because of how numbers are rounded.
    return low + long * step / steps + (step <= 0 ? -1 : step >= steps ? 1 : 0) * (long * 1e-4 + 1e-9);
  }

  /// The same as the file counts it.
  double heightAt(double step) => sum!.low.on(cutAxis) + sum!.size.on(cutAxis) * step / steps;

  Span get span => cut ??= Span(steps, least: 1)..addListener(_again);

  void cutAlong(int axis) {
    final wasCut = isCut;
    cutAxis = axis;
    cut?.dispose();
    cut = null;
    wasCut ? _again() : tell();
  }

  // What is picked.

  Point? chosen, second;
  final _picking = Newest();

  /// So far away a neighbour may be.
  double get near => _nearBy ??= sum!.isAtoms ? 4 : sum!.size.long / 50;
  double? _nearBy;
  set near(double next) {
    _nearBy = next;
    if (chosen != null) _know(chosen!);
    tell();
  }

  /// From one picked point to the other.
  double? get between => chosen == null || second == null ? null : (chosen!.at - second!.at).long;

  /// Whether the picked one is there to be seen, as far as somebody can know.
  bool isShown(Point point) => point.model == model && !isHidden(point) && turning.shows(point.at);

  bool isHidden(Point point) {
    if (isCut) {
      final own = point.at.on(cutAxis);
      if (own < _placeAt(cut!.from) || own > _placeAt(cut!.to)) return true;
    }
    final solid = this.solid;
    return hidden.isNotEmpty && solid != null && solid.shown == solid.all && !solid.ids.contains(point.id);
  }

  void pick(int id, Place at, {bool isSecond = false}) {
    final point = Point(id, at, model);
    if (isSecond && chosen != null && chosen!.id != id) {
      second = point;
    } else {
      chosen = point;
      second = null;
    }
    tell();
    _know(point);
  }

  void pickNothing() {
    chosen = second = null;
    tell();
  }

  void _know(Point point) => unawaited(_picking.ask((signal) async {
    // Both can have been picked quickly after each other.
    for (final one in {?chosen, point}) {
      if (one.isKnown && one != point) continue;
      try {
        final said = await thing.ask({'is': 'one', 'at': one.id, 'near': near}, knows: _knows, signal: signal);
        if (signal.isOver || isGone) return;
        one
          ..words = said['words']
          ..place = placeIn(said['place'])
          ..facts = [for (final fact in (said['facts'] as List).cast<List<dynamic>>()) (fact[0] as String, fact[1] as String)]
          ..near = [for (final near in (said['near'] as List).cast<Json>()) (id: near['at'], away: (near['away'] as num).toDouble(), words: near['words'], place: placeIn(near['place']))]
          ..nearAll = said['near_all'];
        if (said['colour'] case final List<dynamic> colour) one.colour = Color.fromARGB(255, colour[0] as int, colour[1] as int, colour[2] as int);
      } on Object catch (error) {
        if (signal.isOver || isGone) return;
        _trouble = wordsOf(error);
      }
      tell();
    }
  }));

  /// Picks the disc or the corner under the pointer. Beside all of them, nothing changes.
  void pickUnder(Offset pointer, {bool isSecond = false}) {
    final drawing = _drawing, solid = this.solid;
    if (drawing == null || solid == null) return;
    final face = drawing.faceAt(turning, pointer), disc = drawing.discAt(turning, pointer);
    int? point = disc == null ? null : drawing.of[disc];
    if (face != null) {
      // Large faces were cut, so the real corner can be further away than any on the screen.
      double? least;
      final own = _cutFrom?[face.face] ?? face.face;
      for (var corner = 0; corner < 3; corner++) {
        final one = solid.faces[3 * own + corner];
        final seen = turning.see(solid.placeOf(one));
        if (seen == null) continue;
        final away = (seen.at - pointer).distance;
        if (least == null || away < least) (least, point) = (away, one);
      }
    }
    if (point != null) pick(solid.ids[point], solid.placeOf(point), isSecond: isSecond);
  }

  /// How near to the eye what one sees there is, so that the wheel goes to it.
  double depthAt(Offset pointer) {
    final drawing = _drawing;
    if (drawing == null) return 0;
    if (drawing.faceAt(turning, pointer) case final face?) return face.depth;
    final disc = drawing.discAt(turning, pointer, beside: 40);
    if (disc == null) return 0;
    return turning.see((x: drawing.at[3 * disc], y: drawing.at[3 * disc + 1], z: drawing.at[3 * disc + 2]))?.depth ?? 0;
  }

  /// Goes to a point and picks it.
  void goTo(int id, Place at) {
    pick(id, at);
    show(chosen!);
  }

  void show(Point point) {
    if (point.model != model) model = point.model;
    if (isHidden(point)) {
      hidden = const {};
      cut?.dispose();
      cut = null;
      _again();
    }
    turning.bring(point.at, around: sum!.isAtoms ? 14 : turning.far / 6);
  }

  /// A place of the file, counted from the origin.
  Place from(Place place) => place - sum!.origin;

  /// Goes to a part of a chain, and picks its middle.
  Future<void> goToPart(Chain chain, int part) async {
    final id = chain.first[part], solid = this.solid, here = solid?.ids.indexOf(id) ?? -1;
    if (model != 0) model = 0;
    if (here >= 0) return pick(id, solid!.placeOf(here));
    // It is hidden, or one of the many that are left out.
    try {
      final said = await thing.ask({'is': 'one', 'at': id, 'near': 0}, knows: _knows);
      if (!isGone) pick(id, from(placeIn(said['place'])));
    } on Object catch (error) {
      if (isGone) return;
      _trouble = wordsOf(error);
      tell();
    }
  }

  // Words.

  @override
  String get words {
    final sum = this.sum;
    if (sum == null) return thing.about.words;
    return [
      if (sum.models > 1) '${inGroups(sum.models)} models', if (sum.faces > 0) '${inGroups(sum.faces)} faces' else '${inGroups(sum.points)} ${sum.isAtoms ? 'atoms' : 'points'}${sum.models > 1 ? ' in all' : ''}',
      thing.about.kind.toUpperCase(),
    ].join(', ');
  }

  @override
  Widget stage(BuildContext context) => SpaceView(this);
  @override
  Widget groups(BuildContext context) => SpaceGroups(this);
  @override
  Widget overview(BuildContext context) => SpaceOverview(this);
  @override
  Widget picked(BuildContext context) => SpacePicked(this);

  @override
  List<Widget> tools(BuildContext context) => [
    if (sum != null && sum!.isAtoms) PickList(
      words: 'How the atoms show', isLow: true, value: _as.name, all: [
        const Choice('filled', words: 'Atoms in full size'), const Choice('balls', words: 'Small atoms and bonds'), if (sum!.chains.isNotEmpty) const Choice('chain', words: 'The line of each chain'),
      ],
      onPick: (next) => showsAs = As.values.byName(next),
    ),
    ListenableBuilder(listenable: turning, builder: (context, _) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
      SignButton(words: 'Further away (-)', sign: 'm3 8h10', isLow: true, isOff: turning.zoom <= Turning.leastZoom, onPress: () => _zoom(1 / 1.3)),
      SignButton(words: 'Closer (+)', sign: Signs.add, isLow: true, isOff: turning.zoom >= Turning.mostZoom, onPress: () => _zoom(1.3)),
      Button('Start', isLow: true, hint: 'All of it, as it was at the start (R)', onPress: turning.toStart),
    ])),
  ];

  void _zoom(double by) => turning.zoomAt(by, turning.room.center(Offset.zero));

  @override
  bool onKey(KeyEvent event) {
    switch (event.character) {
      case '+' || '=': _zoom(1.3);
      case '-': _zoom(1 / 1.3);
      case '0' || 'r' || 'R': turning.toStart();
      default: return false;
    }
    return true;
  }

  @override
  void dispose() {
    _newest.dispose();
    _picking.dispose();
    cut?.dispose();
    turning.dispose();
    super.dispose();
  }
}
