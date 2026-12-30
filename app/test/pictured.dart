// The whole app, which also saves a picture of itself. Windows does not always hand out the picture of
// a window that is beyond the screen. `APP_PICTURES` is a folder: for each `name.now` in it, there is
// soon a `name.png`, as large as on the screen.
//
//   flutter build windows --release -t test/pictured.dart

import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:cakrawala_app/main.dart' as app;
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

void main(List<String> words) {
  app.main(words);
  final folder = Platform.environment['APP_PICTURES'];
  if (folder == null) return;
  final since = Stopwatch()..start(), told = File('$folder/frames.txt')..writeAsStringSync('');
  var frames = 0;
  WidgetsBinding.instance.addTimingsCallback((all) {
    if ((frames += all.length) < 40) told.writeAsStringSync('$frames ${since.elapsedMilliseconds}\n', mode: FileMode.append);
  });
  unawaited(_watch(Directory(folder)));
}

Future<void> _watch(Directory folder) async {
  while (true) {
    await Future<void>.delayed(const Duration(milliseconds: 50));
    for (final asked in folder.listSync().where((one) => one.path.endsWith('.now'))) {
      try {
        final view = RendererBinding.instance.renderViews.single, ratio = view.flutterView.devicePixelRatio;
        // ignore: invalid_use_of_protected_member
        final image = await (view.layer! as OffsetLayer).toImage(Offset.zero & view.flutterView.physicalSize, pixelRatio: 1);
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        File(asked.path.replaceFirst('.now', '.part')).writeAsBytesSync(bytes!.buffer.asUint8List());
        File(asked.path.replaceFirst('.now', '.part')).renameSync(asked.path.replaceFirst('.now', '.png'));
        File(asked.path.replaceFirst('.now', '.txt')).writeAsStringSync('$ratio');
        asked.deleteSync();
      } on FileSystemException {
        // Whoever asked took it away.
      }
    }
  }
}
