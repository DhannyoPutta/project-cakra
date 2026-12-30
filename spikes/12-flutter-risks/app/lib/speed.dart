// The same movements as `npm run speed`: 180 steps, one every 12 ms, as fast as a mouse. How long each
// frame took is the time between two frames that were ready for the screen.

import 'dart:async';
import 'dart:math';
import 'dart:ui';

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import 'scene.dart';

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

Future<List<String>> speed(Scene scene) async {
  final lines = <String>[];
  Future<void> measure(String what, void Function(int i) step) async => lines.add(await frames(what, () async {
    // Evenly, also if a timer comes late.
    final clock = Stopwatch()..start();
    for (var i = 0; i < _steps; i++) {
      step(i);
      await _nap(max(0, (i + 1) * 12 - clock.elapsedMilliseconds));
    }
  }));
  final send = GestureBinding.instance.handlePointerEvent;
  double wave(int i) => (150 * sin(i / 15)).roundToDouble();
  final box = WidgetsBinding.instance.rootElement!;
  Offset corner = Offset.zero;
  void find(Element element) {
    if (element.widget is BoardView) corner = (element.renderObject! as RenderBox).localToGlobal(Offset.zero);
    element.visitChildren(find);
  }

  find(box);
  await measure('rest', (_) {});
  final held = scene.cards[104];
  final start = corner + scene.view.at + (scene.places[held.name]! + Offset(held.size.width / 2, 6 / scene.view.zoom)) * scene.view.zoom;
  var last = start;
  send(PointerDownEvent(pointer: 1, position: start));
  await measure('drag', (i) {
    final at = start + Offset(wave(i), i / 2);
    send(PointerMoveEvent(pointer: 1, position: at, delta: at - last));
    last = at;
  });
  send(PointerUpEvent(pointer: 1, position: last));
  final middle = corner + const Offset(700, 400);
  void turn(double x, double y) => send(PointerScrollEvent(kind: PointerDeviceKind.trackpad, position: middle, scrollDelta: Offset(x, y)));
  void zoom(double y) => send(PointerScaleEvent(kind: PointerDeviceKind.trackpad, position: middle, scale: exp(-y / 100)));
  await measure('move', (i) => turn((wave(i) / 10).roundToDouble(), 7.0 - (i % 15)));
  await measure('zoom', (i) => zoom(i % 60 < 30 ? -4 : 4));
  while (scene.view.zoom < 0.55) {
    zoom(-4);
  }
  await _nap(500);
  await measure('half', (i) => zoom(i % 60 < 30 ? 1 : -1));
  return lines;
}
