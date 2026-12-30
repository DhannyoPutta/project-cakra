// The real app with a hand, to try pages in it: `flutter build windows -t viewer/try/whole.dart`, and then
// `cakrawala-app.exe FOLDER` with `APP_AWAY`, `APP_DO` and `APP_SAYS`. Each line in the first file is one of
// the calls below, and what came of it is the next line in the second one. Nothing here uses the mouse.

import 'dart:async';
import 'dart:io';

import 'package:cakrawala_app/main.dart' as app;
import 'package:cakrawala_app/parts/above.dart' show seenOf;
import 'package:cakrawala_app/viewer/shown_page.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart';

final _does = File(Platform.environment['APP_DO']!), _says = File(Platform.environment['APP_SAYS']!);
void _say(Object? what) => _says.writeAsStringSync('$what\n', mode: FileMode.append, flush: true);

/// Everything with words that can be seen now, the words on it and those for a screen reader.
List<(String words, Rect at)> _seen() {
  final all = <(String, Rect)>[];
  void look(Element element) {
    final words = switch (element.widget) {
      RichText(:final text) => text.toPlainText(),
      Semantics(:final properties) => properties.label,
      ShownPage() => 'ShownPage',
      _ => null,
    };
    final box = words == null ? null : element.findRenderObject();
    if (box is RenderBox && box.attached && box.hasSize && !box.size.isEmpty) {
      final at = seenOf(box);
      if (!at.isEmpty) all.add((words!, at));
    }
    element.visitChildren(look);
  }

  WidgetsBinding.instance.rootElement!.visitChildren(look);
  return all;
}

var _pointer = 100;
Offset _at = Offset.zero;

Future<Object?> _do(String line) async {
  final [what, ...rest] = line.split(' ');
  final about = rest.join(' '), view = WidgetsBinding.instance.platformDispatcher.views.first, hear = GestureBinding.instance.handlePointerEvent;
  switch (what) {
    case 'seen': return _seen().map((one) => '${one.$1.replaceAll('\n', ' ')} @${one.$2.center.dx.round()},${one.$2.center.dy.round()}').join(' | ');
    case 'where': return _seen().where((one) => one.$1 == about).map((one) => one.$2).toList();
    case 'tap':
      final found = _seen().where((one) => one.$1 == about).firstOrNull;
      if (found == null) return 'NOT THERE';
      final at = found.$2.center, one = _pointer++;
      hear(PointerDownEvent(viewId: view.viewId, pointer: one, position: at));
      await Future<void>.delayed(const Duration(milliseconds: 40));
      hear(PointerUpEvent(viewId: view.viewId, pointer: one, position: at));
      final points = at * view.devicePixelRatio;
      return 'at ${points.dx.round()} ${points.dy.round()}';
    // The wheel over something with these words.
    case 'wheel':
      final by = double.parse(rest.first), over = _seen().where((one) => one.$1 == rest.skip(1).join(' ')).firstOrNull;
      if (over == null) return 'NOT THERE';
      _at = over.$2.center;
      hear(PointerScrollEvent(viewId: view.viewId, position: _at, scrollDelta: Offset(0, by)));
  }
  return 'yes';
}

void main(List<String> words) {
  app.main(words);
  var done = 0;
  Timer.periodic(const Duration(milliseconds: 50), (timer) async {
    if (!_does.existsSync()) return;
    final lines = _does.readAsLinesSync();
    while (done < lines.length) {
      final line = lines[done++];
      try {
        _say('$line -> ${await _do(line)}');
      } on Object catch (error) {
        _say('$line !! $error');
      }
    }
  });
}
