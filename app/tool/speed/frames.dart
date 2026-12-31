// When things happen, and what the frames say about it (`FrameTiming`).

import 'dart:async';
import 'dart:math' show max;
import 'dart:ui';

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'system.dart';

double hundredth(double value) => (value * 100).round() / 100;

/// In the middle, 95 of 100, and the worst, which is that one of all, counted from 1.
Json said(List<double> all) {
  if (all.isEmpty) return const {'count': 0};
  final sorted = [...all]..sort();
  double at(double part) => hundredth(sorted[(part * (sorted.length - 1)).ceil()]);
  return {'count': all.length, 'median': at(0.5), 'of95': at(0.95), 'worst': at(1), 'worst_is': all.indexOf(sorted.last) + 1};
}

/// The frames after the first number, up to the last one.
typedef Range = (int after, int last);

/// A letter came at this time, the app took so long for it before any frame, and this frame was the first one after it.
/// No frame means that nothing was drawn.
typedef Shown = ({int came, int took, int? frame});

/// The app as always, but it knows when its frames begin, and nobody outside types into it.
class Speed extends WidgetsFlutterBinding {
  static final it = Speed._();
  Speed._();

  final _clock = Stopwatch()..start();
  int get now => _clock.elapsedMicroseconds;

  /// What the engine said about each frame, and when it began on our clock.
  final timings = <int, FrameTiming>{};
  final _began = <int, int>{};
  int frame = 0, _beginning = 0;

  /// For the proof: each frame is built so much later, in microseconds.
  int delay = 0;

  late final System system;

  @override
  void initInstances() {
    super.initInstances();
    addTimingsCallback((all) => timings.addAll({for (final one in all) one.frameNumber: one}));
  }

  @override
  BinaryMessenger createBinaryMessenger() => system = System(super.createBinaryMessenger());

  /// The window is where nobody sees it, so it never gets the keyboard. The app has to believe that it has.
  @override
  void handleAppLifecycleStateChanged(AppLifecycleState state) => super.handleAppLifecycleStateChanged(AppLifecycleState.resumed);

  @override
  // ignore: must_call_super
  void handleViewFocusChanged(ViewFocusEvent event) {}

  @override
  void handleBeginFrame(Duration? rawTimeStamp) {
    _beginning = now;
    super.handleBeginFrame(rawTimeStamp);
  }

  @override
  void handleDrawFrame() {
    // Before that, it is still the number of the last one.
    frame = platformDispatcher.frameData.frameNumber;
    _began[frame] = _beginning;
    final until = now + delay;
    while (now < until) {}
    super.handleDrawFrame();
  }

  /// The engine has a clock of its own. A frame begins there a moment before we hear of it.
  late final List<int> _aparts = [for (final MapEntry(:key, :value) in timings.entries) if (_began[key] case final began?) began - value.timestampInMicroseconds(FramePhase.buildStart)]..sort();
  late final int _apart = _aparts.first;

  /// So exactly both clocks could be compared, for 95 of 100 frames.
  double get isExactTo => (_aparts[(0.95 * (_aparts.length - 1)).round()] - _apart) / 1000;

  /// No letter can be there before its own frame was drawn. If one is, the measuring is wrong.
  int impossible(List<Shown> all) => [
    for (final (:came, :frame, took: _) in all) if (timings[frame] case final one? when _ended(one) - came < one.buildDuration.inMicroseconds + one.rasterDuration.inMicroseconds) came,
  ].length;

  int _ended(FrameTiming one) => one.timestampInMicroseconds(FramePhase.rasterFinish) + _apart;

  /// From the letter to the end of the frame that shows it. Those that were never drawn are missing. `own` is the part
  /// that is our work in Dart: hearing of the letter, and building the frame.
  Json latency(List<Shown> all) {
    final there = each(all);
    return {...said([for (final one in there) one.all]), 'not_drawn': all.length - there.length, 'own': said([for (final one in there) one.took + one.build]), 'own_before_frame': said([for (final one in there) one.took])};
  }

  /// How long after each of these the frame was there, and how long Dart worked for it.
  List<({double all, double took, double build, double raster})> each(List<Shown> letters) => [
    for (final (:came, :took, :frame) in letters)
      if (timings[frame] case final one?)
        (all: (_ended(one) - came) / 1000, took: took / 1000, build: one.buildDuration.inMicroseconds / 1000, raster: one.rasterDuration.inMicroseconds / 1000),
  ];

  /// `build` is all that Dart does for a frame, `raster` is the drawing, `between` is from the end of one to the end of the next.
  Json frames(List<Range> ranges) {
    final build = <double>[], raster = <double>[], between = <double>[];
    var still = 0;
    for (final (after, last) in ranges) {
      FrameTiming? before;
      for (var i = after + 1; i <= last; i++) {
        final one = timings[i];
        if (one == null) {
          // The engine leaves out numbers when drawing is late. The others began, and had nothing new to draw.
          if (_began.containsKey(i)) still += 1;
          continue;
        }
        build.add(one.buildDuration.inMicroseconds / 1000);
        raster.add(one.rasterDuration.inMicroseconds / 1000);
        if (before != null) between.add((_ended(one) - _ended(before)) / 1000);
        before = one;
      }
    }
    return {'build': said(build), 'raster': said(raster), 'between': said(between), if (still > 0) 'nothing_new': still};
  }

  /// How long one frame stands on the screen, or nothing if the system does not say.
  double get _interval => 1000 / platformDispatcher.views.first.display.refreshRate;

  double? _of95(Range range) => (frames([range])['between'] as Json)['of95'];

  /// Whether an empty window ran as it should: 95 of 100 frames came at most 2 ms after their time. If not, somebody else was busy.
  bool isQuiet(Range empty) => switch (_of95(empty)) { final of95? => _interval.isFinite && of95 <= _interval + 2, _ => false };

  /// How much later than in the slower one of both empty windows the frames came, for 95 of 100 (mark 8).
  double? laterThanEmpty(Range before, Range part, Range after) => switch ((_of95(before), _of95(part), _of95(after))) {
    (final before?, final part?, final after?) => hundredth(part - max(before, after)),
    _ => null,
  };

  /// Draws every frame of the screen for so long, and does something at the start of each.
  Future<Range> play(Duration time, [void Function(Duration at)? step]) async {
    final done = Completer<void>(), after = frame;
    late final Ticker ticker;
    ticker = Ticker((at) {
      if (at > time) return done.isCompleted ? null : done.complete();
      step?.call(at);
    })..start();
    await done.future;
    ticker.dispose();
    return (after, frame);
  }

  /// Until the engine has told all, which it does once in a second.
  Future<void> hearAll() async {
    final last = frame;
    for (var i = 0; i < 40 && !timings.containsKey(last); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 100));
      scheduleForcedFrame();
    }
  }
}

Future<void> nap(int milliseconds) => Future.delayed(Duration(milliseconds: milliseconds));
