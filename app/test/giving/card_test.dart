// A card with a chart is copied and saved as it shows, without the signs that do it.

import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:cakrawala_app/giving/giving.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:cakrawala_app/views/acts.dart';
import 'package:cakrawala_app/views/view_card.dart' show TitleLine;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../panel/screen.dart' show press;
import '../see.dart';
import '../system/fake.dart';
import 'giving_test.dart' show use;

void main() {
  late Toasts toasts;
  late Giving giving;
  void begin() {
    giving = Giving(toasts = Toasts());
    addTearDown(toasts.dispose);
    addTearDown(giving.dispose);
  }

  Future<void> put(WidgetTester tester, {String theme = 'dark', bool isLarge = true, VoidCallback? onDelete, bool isThere = true}) => show(tester, CanGive(giving: giving, child: Align(
    alignment: Alignment.topLeft,
    child: SizedBox(width: 200, child: Acts(
      name: 'the card Cups', about: 'x', onDelete: onDelete, saves: 'Cups per day', what: isLarge ? 'cups' : null,
      builder: (context, card, more, below) => RepaintBoundary(
        key: isThere ? card.around : null, child: SizedBox(height: 100, child: Column(children: [TitleLine('Cups', more: more)])),
      ),
    )),
  )), theme: theme);

  Future<ui.Image> read(WidgetTester tester, List<int> png) async =>
      (await tester.runAsync(() async => (await (await ui.instantiateImageCodec(Uint8List.fromList(png))).getNextFrame()).image))!;

  /// All colours that are in it.
  Future<Set<int>> colours(WidgetTester tester, ui.Image image) async => (await tester.runAsync(() async => {...(await image.toByteData())!.buffer.asUint32List()}))!;

  for (final theme in ['dark', 'light']) {
    testWidgets('in the $theme theme, a chart is copied twice as large, on its own ground', (tester) async {
      begin();
      final system = useFakeSystem(choice: '/c.png');
      await put(tester, theme: theme);
      await use(tester, 'Copy the chart, the card Cups');
      final image = await read(tester, system.copied!.png);
      expect((image.width, image.height), (400, 200));
      expect(toasts.said, 'Copied the picture.');
      final first = (await tester.runAsync(() async => (await image.toByteData())!.buffer.asUint8List(0, 4)))!, card = themes[theme]!.colours.card;
      expect(Color.fromARGB(first[3], first[0], first[1], first[2]), isSameColorAs(card));
      // The right half has only the signs, and they are not in it.
      final recorder = ui.PictureRecorder();
      ui.Canvas(recorder).drawImage(image, const Offset(-200, 0), Paint());
      final half = await tester.runAsync(() => recorder.endRecording().toImage(200, 200));
      expect(await colours(tester, half!), hasLength(1));
      await use(tester, 'Download the chart, the card Cups');
      expect(system.asked.last, 'file cups-per-day.png');
      expect((await read(tester, system.saved['/c.png']!)).width, 600);
      expect(toasts.said, 'Saved as c.png.');
    });
  }

  testWidgets('a small card on the canvas has only its dots, and one that nobody can change only the signs', (tester) async {
    begin();
    useFakeSystem();
    await put(tester, isLarge: false, onDelete: () {});
    expect([press('Copy the chart, the card Cups').evaluate().length, press('More about the card Cups').evaluate().length], [0, 1]);
    await put(tester);
    expect([press('Copy the chart, the card Cups').evaluate().length, press('More about the card Cups').evaluate().length], [1, 0]);
    await put(tester, onDelete: () {});
    expect([press('Copy the chart, the card Cups').evaluate().length, press('More about the card Cups').evaluate().length], [1, 1]);
  });

  testWidgets('without a picture of it, a sentence says so', (tester) async {
    begin();
    final system = useFakeSystem(choice: '/c.png');
    await put(tester, isThere: false);
    await use(tester, 'Copy the chart, the card Cups');
    expect(toasts.said, 'There is no picture of it now.');
    await use(tester, 'Download the chart, the card Cups');
    expect(system.saved, isEmpty);
    expect(toasts.said, 'There is no picture of it now.');
  });
}
