// From where one looks at a thing in space: how it is turned, what is in the middle, and how near
// one is. Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

import 'package:flutter/foundation.dart';

import 'solid.dart';

/// Where a point shows, how near it is, and how large one unit is there.
typedef Seen = ({Offset at, double depth, double scale});

class Turning extends ChangeNotifier {
  Turning({this.up});

  /// The direction that stays up while one turns it, if it has one: 1 is y, and 2 is z. A molecule
  /// has none.
  final int? up;

  /// The ball around all of it.
  Place centre = (x: 0, y: 0, z: 0);
  double far = 1;

  /// How long it is along x, y and z.
  Place _size = (x: 0, y: 0, z: 0);

  /// Three rows: what goes to the right, what goes up, and what comes towards the eye.
  final turn = Float64List(9);
  Place _middle = (x: 0, y: 0, z: 0);
  double _zoom = 1;

  /// So much larger it can be at the start, because few things are as round as a ball.
  double _fit = 1;
  Size _room = Size.zero;

  /// What is in the middle of the stage, in all three directions.
  Place get middle => _middle;
  double get zoom => _zoom;
  Size get room => _room;
  set room(Size next) {
    if (next == _room) return;
    _room = next;
    notifyListeners();
  }

  static const leastZoom = 0.4, mostZoom = 5000.0;

  /// So many points of the screen is one unit long, as far away as the middle is.
  double get scale => _room.shortestSide * 0.46 / far * _fit * _zoom;

  /// From the eye to the middle. Whoever goes closer goes into it.
  double get away => 3.2 * far / _zoom;

  /// What is nearer to the eye than this does not show.
  double get nearest => away * 0.75;

  /// How deep what one looks at is, in front of the middle and behind it.
  double get deep => _zoom <= 1 ? far : max(far / _zoom * 1.4, far * 0.05);

  /// How much of its colour something keeps that is so near: all of it in front, and nothing at the
  /// back of what one looks at. Something thin has no back.
  double strong(double near) {
    final (:x, :y, :z) = centre - _middle;
    final front = turn[6] * x + turn[7] * y + turn[8] * z + (turn[6].abs() * _size.x + turn[7].abs() * _size.y + turn[8].abs() * _size.z) / 2;
    return (1 - (min(front, deep) - near) / (2 * deep)).clamp(0.0, 1.0);
  }

  /// Whether one sees it as it was at the start.
  bool get isStart => _zoom == 1 && _middle == centre;

  /// `points` has three numbers for each.
  void begin(Place centre, Float32List points, {double rim = 0}) {
    this.centre = centre;
    var most = 0.0;
    final low = Float64List(3)..fillRange(0, 3, double.infinity), high = Float64List(3)..fillRange(0, 3, double.negativeInfinity);
    for (var i = 0; i + 2 < points.length; i += 3) {
      for (var axis = 0; axis < 3; axis++) {
        low[axis] = min(low[axis], points[i + axis]);
        high[axis] = max(high[axis], points[i + axis]);
      }
      final x = points[i] - centre.x, y = points[i + 1] - centre.y, z = points[i + 2] - centre.z;
      most = max(most, x * x + y * y + z * z);
    }
    far = most > 0 ? sqrt(most) : 1;
    _size = points.length < 3 ? (x: 0, y: 0, z: 0) : (x: high[0] - low[0], y: high[1] - low[1], z: high[2] - low[2]);
    toStart();
    fit(points, rim: rim);
  }

  /// Makes all of it as large as the stage is, as one sees it at the start. `rim` is how far
  /// something goes around each point.
  void fit(Float32List points, {double rim = 0}) {
    if (_room.isEmpty || !isStart) return;
    _fit = 1;
    final middle = _room.center(Offset.zero), step = 3 * (1 + points.length ~/ 30000);
    var wide = 0.0, high = 0.0;
    for (var i = 0; i + 2 < points.length; i += step) {
      final seen = see((x: points[i], y: points[i + 1], z: points[i + 2]));
      if (seen == null) continue;
      wide = max(wide, (seen.at.dx - middle.dx).abs() + rim * seen.scale);
      high = max(high, (seen.at.dy - middle.dy).abs() + rim * seen.scale);
    }
    _fit = min(_room.width * 0.47 / max(1, wide), _room.height * 0.46 / max(1, high)).clamp(0.5, 1.8);
    notifyListeners();
  }

  void toStart() {
    _wide();
    _middle = centre;
    _zoom = 1;
    notifyListeners();
  }

  /// Looks along the shortest side, with the longest one across, so that one sees the most of it.
  void _wide() {
    final order = [0, 1, 2]..sort((one, other) => switch (_size.on(other).compareTo(_size.on(one))) { 0 => one - other, final less => less });
    final [longest, middle, shortest] = order;
    final up = this.up;
    if (up == null) {
      turn.fillRange(0, 9, 0);
      turn[longest] = turn[3 + middle] = 1;
      // Towards the eye or away from it, so that nothing is as in a mirror.
      turn[6 + shortest] = (middle - longest) % 3 == 1 ? 1 : -1;
      return;
    }
    // What is up stays up, and the longer one of the other two goes across.
    final [across, along] = order.where((axis) => axis != up).toList();
    from(across == 0 ? 'Front' : 'Side', isQuiet: true);
    // Then a bit around the corner, so that one sees how deep it is. Something flat shows from above.
    _turn(0.4, 0);
    _turn(0, _size.on(up) < _size.on(along) / 2 ? 0.95 : 0.45);
  }

  static const sides = ['Front', 'Side', 'Above'];

  /// Looks from there.
  void from(String side, {bool isQuiet = false}) {
    // To the right, up, and towards the eye.
    final flat = switch (side) {
      'Side' => const [0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0],
      'Above' => const [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
      _ => const [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0],
    };
    for (var row = 0; row < 3; row++) {
      final x = flat[3 * row], y = flat[3 * row + 1], z = flat[3 * row + 2];
      // That was for z, which is up in a room and for a printer. Otherwise, y is up, and z comes
      // towards the eye.
      final own = up == 2 ? [x, y, z] : [x, z, -y];
      turn.setAll(3 * row, own);
    }
    if (!isQuiet) notifyListeners();
  }

  /// As if somebody rolled it with a hand: so far to the right and down, in points of the screen.
  void roll(Offset by) {
    final round = 2.6 / max(1, _room.shortestSide);
    _turn(by.dx * round, by.dy * round);
    notifyListeners();
  }

  void _turn(double right, double down) {
    if (up case final up? when right != 0) {
      // Around the direction that is up, before all else.
      final c = cos(right), s = sin(right);
      final (one, other) = up == 2 ? (0, 1) : (2, 0);
      for (var row = 0; row < 3; row++) {
        final a = turn[3 * row + one], b = turn[3 * row + other];
        turn[3 * row + one] = a * c + b * s;
        turn[3 * row + other] = b * c - a * s;
      }
    } else if (right != 0) {
      _mix(0, 2, right);
    }
    if (down == 0) return;
    final old = Float64List.fromList(turn);
    _mix(2, 1, down);
    // Nobody wants to see a room from below with its floor at the top.
    if (up case final up? when turn[3 + up] < 0) turn.setAll(0, old);
    _straighten();
  }

  /// Turns two of the rows into each other.
  void _mix(int one, int other, double by) {
    final c = cos(by), s = sin(by);
    for (var i = 0; i < 3; i++) {
      final a = turn[3 * one + i], b = turn[3 * other + i];
      turn[3 * one + i] = a * c + b * s;
      turn[3 * other + i] = b * c - a * s;
    }
  }

  /// After many small turns, the rows would not be exactly one long any more.
  void _straighten() {
    Place row(int at) => (x: turn[3 * at], y: turn[3 * at + 1], z: turn[3 * at + 2]);
    void put(int at, Place one) => turn.setAll(3 * at, [one.x, one.y, one.z]);
    final right = row(0) * (1 / row(0).long);
    var up = row(1) - right * (row(1).x * right.x + row(1).y * right.y + row(1).z * right.z);
    up = up * (1 / up.long);
    put(0, right);
    put(1, up);
    put(2, (x: right.y * up.z - right.z * up.y, y: right.z * up.x - right.x * up.z, z: right.x * up.y - right.y * up.x));
  }

  /// A step to the right, up and towards the eye, in units of the file.
  Place _step(double right, double up, double near) => (
    x: turn[0] * right + turn[3] * up + turn[6] * near, y: turn[1] * right + turn[4] * up + turn[7] * near, z: turn[2] * right + turn[5] * up + turn[8] * near);

  /// What is in the middle follows the pointer.
  void move(Offset by) {
    _go(_middle + _step(-by.dx / scale, by.dy / scale, 0));
    notifyListeners();
  }

  void _go(Place to) {
    // Not further away than it is large, so that nobody gets lost.
    final away = to - centre, long = away.long;
    _middle = long > far ? centre + away * (far / long) : to;
  }

  /// Closer if `by` is above 1. What is under the pointer stays there. `depth` is how near that is.
  void zoomAt(double by, Offset at, {double depth = 0}) {
    final next = (_zoom * by).clamp(leastZoom, mostZoom), real = next / _zoom;
    if (real == 1) return;
    final own = at - _room.center(Offset.zero), here = scale * away / (away - depth);
    final to = _middle + _step(own.dx / here, -own.dy / here, depth);
    _zoom = next;
    _go(to + (_middle - to) * (1 / real));
    notifyListeners();
  }

  /// Brings a point into the middle, and close enough that so much around it fills the stage.
  void bring(Place to, {double? around}) {
    _middle = to;
    if (around != null && around > 0) _zoom = max(_zoom, (far / around).clamp(leastZoom, mostZoom));
    notifyListeners();
  }

  /// Nothing if it is behind the eye.
  Seen? see(Place one) {
    final (:x, :y, :z) = one - _middle;
    final near = turn[6] * x + turn[7] * y + turn[8] * z;
    if (near > nearest) return null;
    final scale = this.scale * away / (away - near), middle = _room.center(Offset.zero);
    return (at: middle + Offset((turn[0] * x + turn[1] * y + turn[2] * z) * scale, -(turn[3] * x + turn[4] * y + turn[5] * z) * scale), depth: near, scale: scale);
  }

  bool shows(Place one) => switch (see(one)) { final seen? => (Offset.zero & _room).contains(seen.at), null => false };

  /// Half of the sides of a box that has all in it that shows near the middle.
  double get reach => _room.isEmpty ? far : Offset(_room.width, _room.height).distance / 2 / scale * 1.3;
}
