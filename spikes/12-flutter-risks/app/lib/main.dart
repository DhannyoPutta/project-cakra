// `board_trial FOLDER [--terminal]` opens a project. `--cards` shows 200 made-up cards, and `--speed`
// measures how evenly they move. APP_SAYS names a file for what a test wants to know.

import 'dart:async';
import 'dart:convert';
import 'dart:developer' show Timeline;
import 'dart:io';
import 'dart:ui';

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'app.dart';
import 'canvas_only.dart';
import 'parts.dart' show Shell, ShellView;
import 'scene.dart';
import 'server.dart';
import 'speed.dart';

final _clock = Stopwatch();

void say(String words) {
  final file = Platform.environment['APP_SAYS'];
  if (file != null) File(file).writeAsStringSync('$words\n', mode: FileMode.append, flush: true);
}

Future<void> main(List<String> words) async {
  _clock.start();
  WidgetsFlutterBinding.ensureInitialized();
  FlutterError.onError = (details) => say('error: ${details.exceptionAsString()}\n${details.stack.toString().split('\n').take(6).join('\n')}');
  PlatformDispatcher.instance.onError = (error, stack) {
    say('error: $error\n${stack.toString().split('\n').take(6).join('\n')}');
    return true;
  };
  final isSpeed = words.contains('--speed');
  if (isSpeed || words.contains('--cards')) {
    Scene.without = {for (final word in words) if (word.startsWith('--no-')) word.substring(5)};
    final scene = Cards.of(jsonDecode(await rootBundle.loadString('assets/cards200.json')));
    _show(Cards(scene));
    if (!isSpeed) return;
    await Future<void>.delayed(const Duration(milliseconds: 1500));
    say('screen ${PlatformDispatcher.instance.displays.map((one) => '${one.size.width} x ${one.size.height} at ${one.refreshRate} Hz')}, window ${PlatformDispatcher.instance.views.first.physicalSize.width} x ${PlatformDispatcher.instance.views.first.physicalSize.height}, without ${Scene.without}');
    (await speed(scene)).forEach(say);
    exit(0);
  }
  if (Platform.environment['APP_KEYS'] != null) _watchKeys();
  if (Platform.environment['APP_SCREEN'] case final file?) {
    Timer.periodic(const Duration(milliseconds: 700), (_) => File(file).writeAsStringSync(Shell.last?.terminal.buffer.getText() ?? ''));
  }
  // Clicks of a test, where no mouse is to be used: a line with x and y for each.
  if (Platform.environment['APP_CLICKS'] case final file?) {
    var done = 0;
    Timer.periodic(const Duration(milliseconds: 50), (_) {
      final lines = File(file).existsSync() ? File(file).readAsLinesSync() : const <String>[];
      for (; done < lines.length; done++) {
        final [x, y] = lines[done].split(' ').map(double.parse).toList();
        GestureBinding.instance
          ..handlePointerEvent(PointerDownEvent(pointer: 900 + done, position: Offset(x, y)))
          ..handlePointerEvent(PointerUpEvent(pointer: 900 + done, position: Offset(x, y)));
      }
    });
  }
  if (Platform.environment['APP_PICTURE'] case final file?) {
    Timer.periodic(const Duration(seconds: 1), (_) async {
      final image = await (_whole.currentContext!.findRenderObject()! as RenderRepaintBoundary).toImage();
      File(file).writeAsBytesSync((await image.toByteData(format: ImageByteFormat.png))!.buffer.asUint8List());
      image.dispose();
    });
  }
  ShellView.onlyKeys = Platform.environment['APP_ONLY_KEYS'] != null;
  final (board, address) = await serve(words);
  say('server after ${_clock.elapsedMilliseconds} ms');
  AppLifecycleListener(onExitRequested: () async {
    board.kill(ProcessSignal.sigint);
    await board.exitCode.timeout(const Duration(seconds: 5), onTimeout: () => board.kill() ? 0 : 0);
    return AppExitResponse.exit;
  });
  _show(Board(Server(address), onReady: () => say('cards after ${_clock.elapsedMilliseconds} ms')));
}

/// How long it takes from a key until the frame with it is ready for the screen.
void _watchKeys() {
  final keys = <int>[], times = <double>[];
  HardwareKeyboard.instance.addHandler((event) {
    if (event is KeyDownEvent && event.character != null) keys.add(Timeline.now);
    return false;
  });
  WidgetsBinding.instance.addTimingsCallback((frames) {
    for (final frame in frames) {
      while (keys.isNotEmpty && keys.first <= frame.timestampInMicroseconds(FramePhase.buildStart)) {
        times.add((frame.timestampInMicroseconds(FramePhase.rasterFinish) - keys.removeAt(0)) / 1000);
      }
    }
    if (times.length < 100) return;
    times.sort();
    String at(double part) => times[(part * (times.length - 1)).floor()].toStringAsFixed(1);
    say('${times.length} keys: half ${at(0.5)} ms, 95 of 100 ${at(0.95)} ms, slowest ${at(1)} ms');
    times.clear();
  });
}

final _whole = GlobalKey();

void _show(Widget what) => runApp(
  WidgetsApp(
    color: const Color(0xff282828), title: 'Cakrawala', debugShowCheckedModeBanner: false,
    pageRouteBuilder: <T>(settings, builder) => PageRouteBuilder<T>(settings: settings, pageBuilder: (context, _, _) => builder(context)),
    home: RepaintBoundary(key: _whole, child: what),
  ),
);
