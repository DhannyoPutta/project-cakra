// Shows a widget in a test with the real letters of the app, and saves pictures of it.
//
// `SEE=/some/folder flutter test …` writes the pictures there. Without it, none is written.

import 'dart:io';
import 'dart:ui' as ui;

import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/frame.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

bool _hasLetters = false;

Future<void> letters() async {
  if (_hasLetters) return;
  _hasLetters = true;
  final equations = [for (final file in Directory('fonts').listSync()) if (RegExp(r'KaTeX_[\w-]+(?=\.ttf)').firstMatch(file.path)?[0] case final name?) name];
  final families = {'Selawik': ['selawk', 'selawksb', 'selawkb'], 'Cascadia Mono': ['CascadiaMono-Regular', 'CascadiaMono-SemiBold'], for (final name in equations) name: [name]};
  for (final MapEntry(:key, :value) in families.entries) {
    final loader = FontLoader(key);
    for (final file in value) {
      loader.addFont(File('fonts/$file.ttf').readAsBytes().then((bytes) => bytes.buffer.asByteData()));
    }
    await loader.load();
  }
}

/// Puts `widget` into a window of this size, dark or light.
Future<void> show(WidgetTester tester, Widget widget, {Size size = const Size(1440, 900), String theme = 'dark'}) async {
  await tester.runAsync(letters);
  tester.view
    ..physicalSize = size
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(RepaintBoundary(child: App(looks: readLooks({'theme': theme}), child: widget)));
  await tester.pump();
}

/// Saves what shows now as `NAME.png`, if `SEE` names a folder.
Future<void> see(WidgetTester tester, String name) async {
  final folder = Platform.environment['SEE'];
  if (folder == null) return;
  final boundary = tester.renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first);
  await tester.runAsync(() async {
    final image = await boundary.toImage();
    final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
    Directory(folder).createSync(recursive: true);
    File('$folder/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
  });
}
