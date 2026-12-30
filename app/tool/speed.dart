// How smoothly a chart with very many points moves, against an empty window beside it in time.
//
//   flutter build linux --release -t tool/speed.dart, then: cakrawala-app OUT POINTS [chart]
//
// OUT is a file for the numbers. Each kind of movement is measured together with an empty window. With
// `chart`, the chart comes first each time, and otherwise the window does, so that a computer that
// gets slower shows in both.

import 'dart:async';
import 'dart:io';
import 'dart:math';
import 'dart:ui';

import 'package:cakrawala_app/frame.dart';
import 'package:cakrawala_app/parts/chart/answering.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/figure_view.dart';
import 'package:cakrawala_app/parts/chart/tip.dart';
import 'package:cakrawala_app/views/view_card.dart' show CardGround;
import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

/// As many steps, and as fast, as a mouse says where it is.
const _steps = 180, _step = 12;

Figure _figureOf(int many) => Figure(<String, dynamic>{
  'is': 'chart', 'about': '$many points', 'now': <dynamic>[], 'left_out': <dynamic>[], 'bars': 'beside', 'answers': 'nearest',
  'up': <String, dynamic>{'from': null, 'is': 'number', 'is_whole': false, 'name': null, 'to': null},
  'across': <String, dynamic>{'from': null, 'is': 'number', 'is_whole': false, 'name': 'minutes', 'to': null}, 'series': [<String, dynamic>{'name': 'cups', 'colour': 'blue'}],
  'marks': [<String, dynamic>{'is': 'dots', 'series': 0, 'points': [for (var i = 0; i < many; i++) [(i * 7919 % 99991) / 100, (i * 104729 % 99989) / 100]]}],
});

/// Where the chart is and how large, as on the canvas.
final _view = ValueNotifier((at: Offset.zero, zoom: 1.0));

class _Moving extends FlowDelegate {
  _Moving() : super(repaint: _view);

  @override
  BoxConstraints getConstraintsForChild(int i, BoxConstraints constraints) => const BoxConstraints.tightFor(width: 620);

  @override
  void paintChildren(FlowPaintingContext context) {
    final (:at, :zoom) = _view.value;
    context.paintChild(0, transform: Matrix4.translationValues(300 + at.dx, 150 + at.dy, 0)..scaleByDouble(zoom, zoom, 1, 1));
  }

  @override
  bool shouldRepaint(_Moving old) => false;
}

Future<void> _nap(int time) => Future.delayed(Duration(milliseconds: time));

typedef _Times = ({int many, double half, double late, double most, double build, double raster, double longest});

/// Every frame of the screen is drawn while `step` goes on. A time is that between two frames that were ready.
Future<_Times> _measure(void Function(int i) step) async {
  final all = <FrameTiming>[];
  void hear(List<FrameTiming> some) => all.addAll(some);
  SchedulerBinding.instance.addTimingsCallback(hear);
  final ticker = Ticker((_) {})..start(), clock = Stopwatch()..start();
  for (var i = 0; i < _steps; i++) {
    step(i);
    await _nap(max(0, (i + 1) * _step - clock.elapsedMilliseconds));
  }
  ticker.stop();
  final last = PlatformDispatcher.instance.frameData.frameNumber;
  // They come in batches, at most once in a second.
  await _nap(1100);
  SchedulerBinding.instance.removeTimingsCallback(hear);
  ticker.dispose();
  all.removeWhere((one) => one.frameNumber > last);
  final ready = [for (final one in all) one.timestampInMicroseconds(FramePhase.rasterFinish)];
  double at(Iterable<num> times, double part) {
    final some = times.toList()..sort();
    return some[(part * (some.length - 1)).floor()] / 1000;
  }

  final between = [for (var i = 1; i < ready.length; i++) ready[i] - ready[i - 1]];
  final builds = all.map((one) => one.buildDuration.inMicroseconds), rasters = all.map((one) => one.rasterDuration.inMicroseconds);
  return (many: all.length, half: at(between, 0.5), late: at(between, 0.95), most: at(between, 1), build: at(builds, 0.95), raster: at(rasters, 0.95), longest: at(builds, 1));
}

Future<void> main(List<String> words) async {
  WidgetsFlutterBinding.ensureInitialized();
  final [out, many, ...rest] = words;
  final chartFirst = rest.contains('chart'), lines = <String>[], problems = <String>[];
  FlutterError.onError = (details) => problems.add('${details.exception}');
  final chart = App(child: Flow(delegate: _Moving(), children: [CardGround(child: FigureView(figure: _figureOf(int.parse(many)), title: 'Cloud'))]));
  final send = GestureBinding.instance.handlePointerEvent;

  /// The whole chart in the window now, and whether a box beside the pointer says something.
  Element? found<T>() {
    Element? one;
    void look(Element element) => element.widget is T ? one = element : element.visitChildren(look);
    WidgetsBinding.instance.rootElement?.visitChildren(look);
    return one;
  }

  Rect place() {
    final box = found<Answering>()!.renderObject! as RenderBox;
    return box.localToGlobal(Offset.zero) & box.size;
  }

  var named = 0;
  final ways = <String, void Function(int i) Function()>{
    'rest': () => (_) {},
    'move': () => (i) => _view.value = (at: Offset((150 * sin(i / 15)).roundToDouble(), i / 2), zoom: 1),
    'zoom': () => (i) => _view.value = (at: Offset.zero, zoom: exp(0.65 * sin(i / 15))),
    'point': () {
      final box = place();
      return (i) {
        if (found<Tip>() != null) named++;
        send(PointerHoverEvent(position: Offset(box.left + box.width * (0.45 + 0.4 * sin(i / 15)), box.top + box.height * (0.2 + 0.5 * i / _steps))));
      };
    },
    // A drag chooses a part, and two presses show all of it again.
    'closer': () {
      final box = place(), from = Offset(box.left + 0.2 * box.width, box.center.dy);
      var last = from;
      return (i) {
        final turn = i % 60, at = from + Offset(6.0 * min(turn, 40), 0);
        if (turn == 0) send(PointerDownEvent(kind: PointerDeviceKind.mouse, pointer: i + 1, position: last = from));
        if (turn > 0 && turn < 40) send(PointerMoveEvent(kind: PointerDeviceKind.mouse, pointer: i - turn + 1, position: at, delta: at - last));
        if (turn == 40) send(PointerUpEvent(kind: PointerDeviceKind.mouse, pointer: i - turn + 1, position: last));
        if (turn == 50 || turn == 54) send(PointerDownEvent(kind: PointerDeviceKind.mouse, pointer: 1000 + i, position: from));
        if (turn == 51 || turn == 55) send(PointerUpEvent(kind: PointerDeviceKind.mouse, pointer: 1000 + i - 1, position: from));
        last = at;
      };
    },
  };
  String said(String what, _Times now) => '${what.padRight(7)} ${'${now.many}'.padLeft(4)} frames, half ${now.half.toStringAsFixed(1)}, '
      '95 of 100 ${now.late.toStringAsFixed(1)}, slowest ${now.most.toStringAsFixed(1)}; own work 95 of 100 ${now.build.toStringAsFixed(1)}, '
      'slowest ${now.longest.toStringAsFixed(1)}; painting 95 of 100 ${now.raster.toStringAsFixed(1)}';
  Future<void> show(Widget what) async {
    _view.value = (at: Offset.zero, zoom: 1);
    runApp(what);
    await _nap(800);
  }

  await _nap(1500);
  for (final MapEntry(key: name, value: way) in ways.entries) {
    late _Times empty, full;
    Future<void> window() async {
      await show(const SizedBox());
      empty = await _measure((_) {});
    }

    Future<void> own() async {
      await show(chart);
      full = await _measure(way());
    }

    for (final one in chartFirst ? [own, window] : [window, own]) {
      await one();
    }
    lines.addAll([said('empty', empty), said(name, full), '        later by ${(full.late - empty.late).toStringAsFixed(1)}']);
  }
  File(out).writeAsStringSync('${[
    '$many points, ${chartFirst ? 'the chart' : 'the empty window'} first', ...lines, 'a box beside the pointer at $named of $_steps steps',
    if (problems.isNotEmpty) 'PROBLEMS: ${problems.toSet().join('\n')}',
  ].join('\n')}\n');
  exit(0);
}
