// How smoothly one moves through each kind of data (`lib/closer/`), in the whole app with its real core:
//
//   flutter build linux --release -t tool/speed/looking.dart     the core has to lie beside it, as for the app
//   cakrawala-app PROJECT OUT.json [STEP…]                        all steps, or only these
//
// It looks closer at one step after the other, says yes to reading all of it, scrolls, and drags, and ends. For each it writes how long it took until
// something showed, and how long a frame took to build and to draw, in milliseconds.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show FrameTiming;

import 'package:cakrawala_app/board.dart' show Board;
import 'package:cakrawala_app/closer/around.dart' show MayRead;
import 'package:cakrawala_app/closer/closer.dart' show lookable;
import 'package:cakrawala_app/closer/space/space_lens.dart' show SpaceLens;
import 'package:cakrawala_app/closer/stage.dart' show Stage;
import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/desk.dart';
import 'package:cakrawala_app/main.dart' show Main;
import 'package:cakrawala_app/system/licences.dart' show addLicences;
import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart';

import 'frames.dart' show hundredth, said;

final _timings = <FrameTiming>[];

Element? _find(bool Function(Element one) isIt) {
  Element? found;
  void look(Element one) {
    if (found != null) return;
    isIt(one) ? found = one : one.visitChildren(look);
  }

  WidgetsBinding.instance.rootElement?.visitChildren(look);
  return found;
}

Desk? _desk() {
  final board = _find((one) => one.widget is Board) as StatefulElement?;
  // The board keeps it for itself otherwise.
  // ignore: avoid_dynamic_calls
  return board == null ? null : (board.state as dynamic).desk as Desk;
}

Future<void> _until(bool Function() isSo) async {
  final clock = Stopwatch()..start();
  while (!isSo() && clock.elapsed < const Duration(seconds: 20)) {
    await Future<void>.delayed(const Duration(milliseconds: 20));
  }
}

Json _of(List<FrameTiming> all) => {
  'build': said([for (final one in all) hundredth(one.buildDuration.inMicroseconds / 1000)]),
  'draw': said([for (final one in all) hundredth(one.rasterDuration.inMicroseconds / 1000)]),
};

Future<Json> _during(Future<void> Function(Offset middle) move) async {
  final box = _find((one) => one.widget is Stage)!.findRenderObject()! as RenderBox;
  final middle = box.localToGlobal(box.size.center(const Offset(0, 40)));
  await Future<void>.delayed(const Duration(milliseconds: 1100));
  _timings.clear();
  await move(middle);
  // The engine says it about once in a second.
  await Future<void>.delayed(const Duration(milliseconds: 1100));
  return _of([..._timings]);
}

Future<void> _scroll(Offset middle) async {
  for (var i = 0; i < 100; i++) {
    GestureBinding.instance.handlePointerEvent(PointerScrollEvent(position: middle, scrollDelta: Offset(0, i < 70 ? 80 : -120)));
    await Future<void>.delayed(const Duration(milliseconds: 16));
  }
}

Future<void> _drag(Offset middle) async {
  final on = GestureBinding.instance;
  on.handlePointerEvent(PointerAddedEvent(position: middle, kind: PointerDeviceKind.mouse));
  on.handlePointerEvent(PointerDownEvent(pointer: 7, position: middle, kind: PointerDeviceKind.mouse, buttons: kPrimaryButton));
  var at = middle;
  for (var i = 0; i < 60; i++) {
    final by = Offset(i < 30 ? 6 : -6, i % 20 < 10 ? 3 : -3);
    at += by;
    on.handlePointerEvent(PointerMoveEvent(pointer: 7, position: at, delta: by, kind: PointerDeviceKind.mouse, buttons: kPrimaryButton));
    await Future<void>.delayed(const Duration(milliseconds: 16));
  }
  on.handlePointerEvent(PointerUpEvent(pointer: 7, position: at, kind: PointerDeviceKind.mouse));
  on.handlePointerEvent(PointerRemovedEvent(position: at, kind: PointerDeviceKind.mouse));
}

Future<void> main(List<String> words) async {
  WidgetsFlutterBinding.ensureInitialized().addTimingsCallback(_timings.addAll);
  addLicences();
  final found = <String, Json>{}, problems = <String>[];
  FlutterError.onError = (error) => problems.add('${error.exception}');
  runApp(Main(folder: words.first));
  await _until(() => _desk()?.cards.steps.isNotEmpty ?? false);
  final desk = _desk();
  if (desk == null) problems.add('no board, but: ${(_find((one) => one.widget is Text)?.widget as Text?)?.data}');
  for (final step in [...?desk?.cards.steps]) {
    if ((words.length > 2 && !words.skip(2).contains(step.name)) || lookable(step) == null) continue;
    final clock = Stopwatch()..start();
    desk!.lookCloser(step.name);
    await _until(() => desk.closer.lens != null || desk.closer.trouble != null);
    final showed = clock.elapsedMilliseconds;
    if (desk.closer.trouble case final trouble?) problems.add('${step.name}: $trouble');
    // Something in space comes in parts, and the first picture of it can be without its chains.
    final space = switch (desk.closer.lens) { final SpaceLens one => one, _ => null };
    if (space != null) await _until(() => space.solid != null && space.showsRibbons == space.isRibbon);
    final ready = clock.elapsedMilliseconds;
    // All of a large file is wanted, and the questions about that can come one after the other.
    for (var i = 0; i < 20; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 200));
      (_find((one) => one.widget is MayRead)?.widget as MayRead?)?.onYes();
    }
    found[step.name] = {
      'showed_after': showed, 'ready_after': ready, if (space != null && space.showsRibbons) 'parts_of_chains': space.partsShown,
      // Before the scrolling too, because something in space is another size after it.
      if (space != null) 'turned': await _during(_drag),
      'scrolled': await _during(_scroll), 'dragged': await _during(_drag),
    };
  }
  File(words[1]).writeAsStringSync(const JsonEncoder.withIndent(' ').convert({'problems': problems, 'steps': found}));
  exit(0);
}
