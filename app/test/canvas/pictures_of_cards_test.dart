import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:cakrawala_app/canvas/pictures.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../answers.dart';
import '../cafe.dart';

Future<Uint8List> pictureOf(int width, int height) async {
  final recorder = ui.PictureRecorder();
  ui.Canvas(recorder).drawColor(const Color(0xff3584e4), BlendMode.src);
  final image = await recorder.endRecording().toImage(width, height);
  return (await image.toByteData(format: ui.ImageByteFormat.png))!.buffer.asUint8List();
}

/// The café, in which this run made a picture.
List<Step> steps(Object ranAt, {bool isThere = true}) {
  final state = cafeState(), chart = stepOf(state, 'chart');
  (chart.json['standing'] as Map)['ran_at'] = ranAt;
  chart.json['looks'] = [if (isThere) {'result': 'picture', 'picture': 'png'}];
  return state.steps!;
}

/// Until there is another picture, however busy the computer is.
Future<void> change(CardPictures pictures) {
  final done = Completer<void>();
  void onChange() => done.isCompleted ? null : done.complete();
  pictures.addListener(onChange);
  return done.future.whenComplete(() => pictures.removeListener(onChange)).timeout(const Duration(seconds: 20));
}

void main() {
  testWidgets('a picture is fetched once per run, and dropped when nobody shows it', (tester) async {
    await tester.runAsync(() async {
      final file = await pictureOf(3000, 100), server = Answers(onFile: (_, _) => file), pictures = CardPictures();
      expect(pictures.nameOf('chart', 'picture'), null);
      pictures
        ..show(steps(1), server)
        ..show(steps(1), server);
      await change(pictures);
      final name = pictures.nameOf('chart', 'picture'), image = pictures.images[name]!;
      // A huge one is kept smaller.
      expect([server.files, image.width, image.height], [['chart picture'], 1200, 40]);
      pictures.show(steps(2), server);
      expect(pictures.nameOf('chart', 'picture'), name, reason: 'the old one stays until the new one is there');
      await change(pictures);
      expect([server.files.length, pictures.nameOf('chart', 'picture'), pictures.images.length], [2, isNot(name), 1]);
      expect(image.debugDisposed, false);
      tester.binding.scheduleFrame();
      await tester.pump();
      expect(image.debugDisposed, true);
      // An earlier run is asked by itself.
      final past = Answers(onFile: (_, _) => file, past: 3);
      pictures.show(steps(2), past);
      await change(pictures);
      expect(past.files, hasLength(1));
      pictures.show(steps(2, isThere: false), past);
      expect([pictures.images, pictures.nameOf('chart', 'picture')], [isEmpty, null]);
      pictures.dispose();
      tester.binding.scheduleFrame();
      await tester.pump();
    });
  });

  testWidgets('a drawing is shown as large as the largest card needs it', (tester) async {
    await tester.runAsync(() async {
      final file = utf8.encode('<?xml version="1.0"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10"><rect width="40" height="10" fill="red"/></svg>');
      final pictures = CardPictures()..show(steps(1), Answers(onFile: (_, _) => file));
      await change(pictures);
      final image = pictures.images[pictures.nameOf('chart', 'picture')]!;
      expect([image.width, image.height], [1200, 300]);
      expect((await image.toByteData())!.getUint32(0), 0xff0000ff);
      pictures.dispose();
    });
  });

  testWidgets('one that cannot be fetched is asked for again, and one that cannot be read is not', (tester) async {
    await tester.runAsync(() async {
      var isGone = true;
      final server = Answers(onFile: (_, _) => isGone ? throw 'nobody is there' : utf8.encode('<svg/>')), pictures = CardPictures();
      for (final wanted in [1, 2, 2]) {
        pictures.show(steps(1), server);
        await Future<void>.delayed(const Duration(milliseconds: 50));
        expect(server.files, hasLength(wanted));
        isGone = false;
      }
      expect(pictures.images, isEmpty);
      pictures.dispose();
    });
  });
}
