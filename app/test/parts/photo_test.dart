// A tiny file that says it is huge fills no memory, wherever a picture shows.

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:cakrawala_app/parts/photo.dart';
import 'package:cakrawala_app/pictures/svg.dart';
import 'package:cakrawala_app/views/view_card.dart' show OwnPicture;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../png.dart';
import '../see.dart';

void main() {
  /// Until it was read, which the time of the test does not wait for.
  Future<void> read(WidgetTester tester) async {
    for (var i = 0; i < 5; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 30)));
      await tester.pump();
    }
  }

  testWidgets('a picture shows in its own size, and another one takes its place without a gap', (tester) async {
    Future<void> give(Uint8List bytes) => show(tester, Align(alignment: Alignment.topLeft, child: Photo(bytes, words: 'a picture')));
    await give(png(30, 20));
    await read(tester);
    expect(tester.getSize(find.byType(RawImage)), const Size(30, 20));
    expect(find.bySemanticsLabel('a picture'), findsOne);
    await give(png(40, 20));
    expect(tester.widget<RawImage>(find.byType(RawImage)).image?.width, 30, reason: 'the old one stays until the new one is read');
    await read(tester);
    expect(tester.getSize(find.byType(RawImage)), const Size(40, 20));
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('one that is too large says so, and so does a broken one, $theme', (tester) async {
      final own = png(20000, 20000, isEmpty: true);
      expect(own.length, lessThan(100));
      await show(tester, Column(children: [OwnPicture(own, words: 'huge'), OwnPicture(Uint8List.fromList([1, 2, 3]), words: 'broken')]), theme: theme);
      await read(tester);
      expect(find.text('This picture is too large to show here: 20,000 x 20,000.'), findsOne);
      expect(find.text('This picture is broken.'), findsOne);
      expect(tester.takeException(), null);
      await see(tester, 'photo $theme');
    });
  }

  testWidgets('the limit is about all points, and larger ones are kept smaller', (tester) async {
    await tester.runAsync(() async {
      Future<Object> why(int width, int height) =>
          readPhoto(png(width, height, isEmpty: true), longest: 4096).then<Object>((_) => 'it was read', onError: (Object error) => error);
      expect(await why(1000000, 61), isA<TooLarge>());
      expect(await why(10000, 6001), isA<TooLarge>());
      // That one is read, and then there is nothing in it.
      expect(await why(10000, 6000), isNot(isA<TooLarge>()));
      for (final (width, height, wide, high) in [(100, 50, 100, 50), (4096, 10, 4096, 10), (8192, 100, 4096, 50), (10, 8192, 5, 4096), (20000, 1, 4096, 1)]) {
        final (:image, :size) = await readPhoto(png(width, height), longest: 4096);
        expect([image.width, image.height, size], [wide, high, Size(width.toDouble(), height.toDouble())]);
        image.dispose();
      }
    });
  });

  testWidgets('all pictures of a drawing share one limit', (tester) async {
    await tester.runAsync(() async {
      String image(Uint8List bytes) => '<image width="10" height="10" xlink:href="data:image/png;base64,${base64.encode(bytes)}"/>';
      Future<List<String>> missing(List<Uint8List> all) async {
        final (:drawing, :wrong) = await readSvg(utf8.encode(
          '<svg xmlns="http://www.w3.org/2000/svg" '
          'xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="20"><rect width="9" height="9"/>${all.map(image).join()}</svg>',
        ));
        expect(wrong, null);
        drawing!.dispose();
        return drawing.missing;
      }

      expect(await missing([png(20, 20), png(30, 30)]), isEmpty);
      expect(await missing([png(8000, 8000, isEmpty: true)]), ['a picture that is too large']);
      // Each of them would be small enough.
      expect(await missing([png(6000, 6000, isEmpty: true), png(6000, 6001, isEmpty: true)]), contains('a picture that is too large'));
      expect(await missing([png(6000, 6000, isEmpty: true)]), isNot(contains('a picture that is too large')));
    });
  });

  test('nothing else in the app decodes a picture', () {
    List<String> having(RegExp words) => [for (final file in Directory('lib').listSync(recursive: true).whereType<File>()) if (words.hasMatch(file.readAsStringSync())) file.path]..sort();
    expect(having(RegExp(r'Image\.(memory|file|network|asset)|MemoryImage|FileImage|NetworkImage|instantiate\w*Codec|decodeImageFrom(?!Pixels)')), ['lib/parts/photo.dart', 'lib/pictures/svg.dart']);
    // Dots that the app coloured itself, in a size that it asked for. No file can say how large they are.
    expect(having(RegExp('decodeImageFromPixels')), ['lib/closer/strip/paints.dart']);
  });

  test('the words name both sides', () {
    expect('${const TooLarge(1234567, 89)}', 'This picture is too large to show here: 1,234,567 x 89.');
  });
}
