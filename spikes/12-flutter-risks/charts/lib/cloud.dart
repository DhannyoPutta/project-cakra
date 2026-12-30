// A chart with very many points that one can move and zoom. Names the point under the pointer.

import 'dart:io';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart';

import 'chart.dart';
import 'draw.dart';
import 'look.dart' as look;
import 'words.dart';

const wide = 1440.0, high = 900.0, _below = 24.0, _side = 56.0;
const _right = wide - _side, _bottom = high - _below;

/// How near the pointer has to be, in pixels.
const reach = 14.0;

class Points {
  Points(this.names, this.xs, this.ys) {
    left = xs.reduce(min);
    low = ys.reduce(min);
    perX = (xs.reduce(max) - left) / (_right - 40);
    perY = (ys.reduce(max) - low) / (_bottom - 40);
    flat = Float32List(2 * length);
    for (var i = 0; i < length; i++) {
      flat[2 * i] = 20 + (xs[i] - left) / perX;
      flat[2 * i + 1] = _bottom - 20 - (ys[i] - low) / perY;
    }
    _sort();
  }

  /// A file with a name and two numbers in each line.
  factory Points.of(File file) {
    final rows = file.readAsLinesSync().skip(1).map((line) => line.split(',')).toList();
    double at(List<String> row, int i) => double.parse(row[i]);
    return Points([for (final row in rows) row[0]], Float64List.fromList([for (final row in rows) at(row, 1)]), Float64List.fromList([for (final row in rows) at(row, 2)]));
  }

  final List<String> names;
  final Float64List xs, ys;
  int get length => names.length;

  /// Their places in pixels before anybody zooms, and what one pixel is worth there.
  late final Float32List flat;
  late final double left, low, perX, perY;

  static const _cell = 8.0;
  static final _across = (wide / _cell).ceil(), _up = (high / _cell).ceil();
  late final _starts = Uint32List(_across * _up + 1), _sorted = Uint32List(length);
  int _column(double x) => (x / _cell).floor().clamp(0, _across - 1);
  int _row(double y) => (y / _cell).floor().clamp(0, _up - 1);

  /// Which points are in each small square, so that only a few have to be looked at.
  void _sort() {
    int cellOf(int i) => _row(flat[2 * i + 1]) * _across + _column(flat[2 * i]);
    for (var i = 0; i < length; i++) {
      _starts[cellOf(i) + 1]++;
    }
    for (var i = 0; i < _across * _up; i++) {
      _starts[i + 1] += _starts[i];
    }
    final next = Uint32List.fromList(_starts);
    for (var i = 0; i < length; i++) {
      _sorted[next[cellOf(i)]++] = i;
    }
  }

  /// The nearest one that is at most so far away.
  int? near(double x, double y, double far) {
    int? best;
    var least = far * far;
    for (var row = _row(y - far); row <= _row(y + far); row++) {
      for (var cell = row * _across + _column(x - far); cell <= row * _across + _column(x + far); cell++) {
        for (var i = _starts[cell]; i < _starts[cell + 1]; i++) {
          final one = _sorted[i], dx = flat[2 * one] - x, dy = flat[2 * one + 1] - y, now = dx * dx + dy * dy;
          if (now < least || (now == least && (best == null || one < best))) (best, least) = (one, now);
        }
      }
    }
    return best;
  }
}

class Cloud extends ChangeNotifier {
  Cloud(this.points);
  final Points points;
  double zoom = 1;
  Offset at = Offset.zero;
  int? chosen;
  Offset? pointer;

  void _look() => chosen = pointer == null ? null : points.near((pointer!.dx - at.dx) / zoom, (pointer!.dy - at.dy) / zoom, reach / zoom);
  void move(Offset by) {
    at += by;
    _look();
    notifyListeners();
  }

  void show(double zoom, Offset at) {
    this.zoom = zoom;
    this.at = at;
    _look();
    notifyListeners();
  }

  void closer(double times, Offset around) {
    final next = (zoom * times).clamp(0.5, 200.0);
    at = around - (around - at) * (next / zoom);
    zoom = next;
    _look();
    notifyListeners();
  }

  void point(Offset? place) {
    pointer = place;
    final before = chosen;
    _look();
    if (chosen != before) notifyListeners();
  }

  Offset placeOf(int i) => at + Offset(points.flat[2 * i], points.flat[2 * i + 1]) * zoom;
}

class CloudView extends StatelessWidget {
  const CloudView(this.cloud, {super.key});
  final Cloud cloud;
  @override
  Widget build(BuildContext context) => SizedBox(
    width: wide, height: high,
    child: Listener(
      onPointerSignal: (event) => switch (event) {
        PointerScaleEvent(:final scale, :final localPosition) => cloud.closer(scale, localPosition),
        PointerScrollEvent(:final scrollDelta, :final localPosition) => cloud.closer(exp(-scrollDelta.dy / 300), localPosition),
        _ => null,
      },
      onPointerMove: (event) => cloud.move(event.delta),
      onPointerHover: (event) => cloud.point(event.localPosition),
      child: ListenableBuilder(listenable: cloud, builder: (context, _) => Stack(clipBehavior: Clip.none, children: [
        const Positioned.fill(child: ColoredBox(color: look.card)),
        Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _Dots(cloud)))),
        Positioned.fill(child: CustomPaint(painter: _Axes(cloud))),
        if (cloud.chosen case final i?) Positioned(
          left: cloud.placeOf(i).dx < wide - 300 ? cloud.placeOf(i).dx + 14 : null, right: cloud.placeOf(i).dx < wide - 300 ? null : wide - cloud.placeOf(i).dx + 14,
          top: max(0, cloud.placeOf(i).dy - 70),
          child: Tip(tell(i)),
        ),
      ])),
    ),
  );

  Told tell(int i) => (head: cloud.points.names[i], rows: [(name: 'minutes', words: numberWords(cloud.points.xs[i]), colour: null), (name: 'cups', words: numberWords(cloud.points.ys[i]), colour: null)]);
}

List<({double y, double tick})> _ups(Cloud cloud) {
  final Cloud(:zoom, :at, :points) = cloud;
  double yAt(double y) => points.low + (_bottom - 20 - (y - at.dy) / zoom) * points.perY;
  return [for (final tick in ticksIn(yAt(_bottom), yAt(0), 6)) (y: at.dy + zoom * (_bottom - 20 - (tick - points.low) / points.perY), tick: tick)];
}

class _Dots extends CustomPainter {
  _Dots(this.cloud) : zoom = cloud.zoom, at = cloud.at;
  final Cloud cloud;
  final double zoom;
  final Offset at;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.clipRect(const Rect.fromLTRB(0, 0, _right, _bottom));
    // The lines lie behind the dots, as on the page.
    final grid = Paint()..color = look.gridStrong;
    for (final (:y, tick: _) in _ups(cloud)) {
      canvas.drawLine(Offset(0, y), Offset(_right, y), grid);
    }
    canvas.translate(at.dx, at.dy);
    canvas.scale(zoom);
    canvas.drawRawPoints(ui.PointMode.points, cloud.points.flat, Paint()..color = look.mainBlue.withValues(alpha: 0.3)..strokeWidth = 3.6 / zoom..strokeCap = StrokeCap.round);
  }

  @override
  bool shouldRepaint(_Dots old) => old.zoom != zoom || old.at != at;
}

class _Axes extends CustomPainter {
  _Axes(this.cloud);
  final Cloud cloud;
  static final _known = <String, TextPainter>{};

  @override
  void paint(Canvas canvas, Size size) {
    final Cloud(:zoom, :at, :points) = cloud;
    double xAt(double x) => points.left + ((x - at.dx) / zoom - 20) * points.perX;
    if (_known.length > 500) _known.clear();
    TextPainter painted(String words) => _known[words] ??= TextPainter(text: TextSpan(text: words, style: tag), textDirection: TextDirection.ltr)..layout();
    final ups = _ups(cloud), acrosses = ticksIn(xAt(0), xAt(_right), 8);
    final up = tickWords([for (final one in ups) one.tick]), across = tickWords(acrosses);
    for (final (i, (:y, tick: _)) in ups.indexed) {
      final words = painted(up[i]);
      words.paint(canvas, Offset(wide - 4 - words.width, y - 8));
    }
    for (final (i, tick) in acrosses.indexed) {
      final x = at.dx + zoom * (20 + (tick - points.left) / points.perX), words = painted(across[i]);
      words.paint(canvas, Offset((x - words.width / 2).clamp(0, _right - words.width), _bottom + 4));
    }
    if (cloud.chosen case final i?) {
      canvas.drawCircle(cloud.placeOf(i), 6, Paint()..color = look.card);
      canvas.drawCircle(cloud.placeOf(i), 5, Paint()..color = const Color(0xffe8794c));
    }
  }

  @override
  bool shouldRepaint(_Axes old) => true;
}
