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

void main() {
  testWidgets('a picture is fetched once per run, and dropped when nobody shows it', (tester) async {
    await tester.runAsync(() async {
      final file = await pictureOf(3000, 100), server = Answers(onFile: (_, _) => file), pictures = CardPictures();
      Future<void> later() => Future.delayed(const Duration(milliseconds: 100));
      expect(pictures.nameOf('chart', 'picture'), null);
      pictures
        ..show(steps(1), server)
        ..show(steps(1), server);
      await later();
      final name = pictures.nameOf('chart', 'picture'), image = pictures.images[name]!;
      // A huge one is kept smaller.
      expect([server.files, image.width, image.height], [['chart picture'], 1200, 40]);
      pictures.show(steps(2), server);
      expect(pictures.nameOf('chart', 'picture'), name, reason: 'the old one stays until the new one is there');
      await later();
      expect([server.files.length, pictures.nameOf('chart', 'picture'), pictures.images.length], [2, isNot(name), 1]);
      expect(image.debugDisposed, false);
      tester.binding.scheduleFrame();
      await tester.pump();
      expect(image.debugDisposed, true);
      // An earlier run is asked by itself.
      final past = Answers(onFile: (_, _) => file, past: 3);
      pictures.show(steps(2), past);
      await later();
      expect(past.files, hasLength(1));
      pictures.show(steps(2, isThere: false), past);
      expect([pictures.images, pictures.nameOf('chart', 'picture')], [isEmpty, null]);
      pictures.dispose();
      tester.binding.scheduleFrame();
      await tester.pump();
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
