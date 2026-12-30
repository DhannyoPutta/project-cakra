// `board_trial FOLDER [--terminal]` opens a project. `--cards` shows 200 made-up cards, and `--speed`
// measures how evenly they move. APP_SAYS names a file for what a test wants to know.

import 'dart:convert';
import 'dart:io';
import 'dart:ui';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'app.dart';
import 'canvas_only.dart';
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
    final scene = Cards.of(jsonDecode(await rootBundle.loadString('assets/cards200.json')));
    _show(Cards(scene));
    if (!isSpeed) return;
    await Future<void>.delayed(const Duration(milliseconds: 1500));
    say('screen ${PlatformDispatcher.instance.displays.map((one) => '${one.size} at ${one.refreshRate} Hz')}, window ${PlatformDispatcher.instance.views.first.physicalSize}');
    (await speed(scene)).forEach(say);
    exit(0);
  }
  final (board, address) = await serve(words);
  say('server after ${_clock.elapsedMilliseconds} ms');
  AppLifecycleListener(onExitRequested: () async {
    board.kill(ProcessSignal.sigint);
    await board.exitCode.timeout(const Duration(seconds: 5), onTimeout: () => board.kill() ? 0 : 0);
    return AppExitResponse.exit;
  });
  _show(Board(Server(address), onReady: () => say('cards after ${_clock.elapsedMilliseconds} ms')));
}

void _show(Widget what) => runApp(
  WidgetsApp(
    color: const Color(0xff282828), title: 'Cakrawala', debugShowCheckedModeBanner: false,
    pageRouteBuilder: <T>(settings, builder) => PageRouteBuilder<T>(settings: settings, pageBuilder: (context, _, _) => builder(context)),
    home: what,
  ),
);
