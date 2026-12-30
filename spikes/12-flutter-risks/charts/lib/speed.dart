// The same movements as `npm run speed`: 180 steps, one every 12 ms, as fast as a mouse. How long each
// frame took is the time between two frames that were ready for the screen.

import 'dart:async';
import 'dart:math';
import 'dart:ui';

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';

import 'cloud.dart';


const _steps = 180;


Future<void> _nap(int time) => Future.delayed(Duration(milliseconds: time));

String said(List<double> frames) {
  if (frames.isEmpty) return 'no frames';
  frames.sort();
  String at(double part) => frames[(part * (frames.length - 1)).floor()].toStringAsFixed(1);
  final good = 100 * frames.where((time) => time < 20).length / frames.length;
  return '${'${frames.length}'.padLeft(4)} frames, half ${at(0.5)} ms, 95 of 100 ${at(0.95)} ms, slowest ${at(1)} ms, ${good.toStringAsFixed(1)}% under 20 ms';
}

/// While `act` goes on, every frame of the screen is drawn, as in a browser with an animation.
Future<String> frames(String what, Future<void> Function() act) async {
  final all = <FrameTiming>[];
  void hear(List<FrameTiming> some) => all.addAll(some);
  SchedulerBinding.instance.addTimingsCallback(hear);
  final ticker = Ticker((_) {})..start();
  await act();
  ticker.stop();
  final last = PlatformDispatcher.instance.frameData.frameNumber;
  // They come in batches, at most once in a second.
  await _nap(1100);
  SchedulerBinding.instance.removeTimingsCallback(hear);
  ticker.dispose();
  // One more comes when the zoom rests, which nobody waited for.
  all.removeWhere((one) => one.frameNumber > last);
  List<double> between(int Function(FrameTiming) when) => [for (var i = 1; i < all.length; i++) (when(all[i]) - when(all[i - 1])) / 1000];
  final ready = between((one) => one.timestampInMicroseconds(FramePhase.rasterFinish)).where((time) => time < 900).toList();
  final build = [for (final one in all) one.buildDuration.inMicroseconds / 1000], raster = [for (final one in all) one.rasterDuration.inMicroseconds / 1000];
  build.sort();
  raster.sort();
  String high(List<double> some) => some.isEmpty ? '-' : some[(0.95 * (some.length - 1)).floor()].toStringAsFixed(1);
  return '${what.padRight(9)} ${said(ready)} (own work, 95 of 100: ${high(build)} + ${high(raster)} ms)';
}

Future<String> _measure(String what, void Function(int i) step) => frames(what, () async {
  // Evenly, also if a timer comes late.
  final clock = Stopwatch()..start();
  for (var i = 0; i < _steps; i++) {
    step(i);
    await _nap(max(0, (i + 1) * 12 - clock.elapsedMilliseconds));
  }
});

/// A window with nothing in it.
Future<String> nothing() => _measure('empty', (_) {});

Future<List<String>> speed(Cloud cloud) async {
  final send = GestureBinding.instance.handlePointerEvent;
  const middle = Offset(700, 400);
  double wave(int i) => (150 * sin(i / 15)).roundToDouble();
  final lines = [await _measure('rest', (_) {})];
  send(const PointerDownEvent(pointer: 1, position: middle));
  var last = middle;
  lines.add(await _measure('move', (i) {
    final at = middle + Offset(wave(i), i / 2);
    send(PointerMoveEvent(pointer: 1, position: at, delta: at - last));
    last = at;
  }));
  send(PointerUpEvent(pointer: 1, position: last));
  void zoom(double y) => send(PointerScaleEvent(kind: PointerDeviceKind.trackpad, position: middle, scale: exp(-y / 100)));
  lines.add(await _measure('zoom', (i) => zoom(i % 60 < 30 ? -4 : 4)));
  lines.add(await _measure('point', (i) => send(PointerHoverEvent(position: middle + Offset(3 * wave(i), i.toDouble())))));
  for (var i = 0; i < 40; i++) {
    zoom(-4);
  }
  lines.add(await _measure('near', (i) => send(PointerScrollEvent(position: middle, scrollDelta: Offset(0, i % 60 < 30 ? -12 : 12)))));
  return lines;
}
