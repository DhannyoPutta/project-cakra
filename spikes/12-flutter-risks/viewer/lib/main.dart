// closed_viewer PAGE...          shows the pages, one after the other
// With VIEWER_TEST set to a folder it writes what happened, and ends by itself.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show AppExitType;

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'viewer.dart';

final _test = Platform.environment['VIEWER_TEST'];
void say(String line) => _test == null ? null : File('$_test/said.txt').writeAsStringSync('$line\n', mode: FileMode.append);

void main(List<String> words) {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(Directionality(textDirection: TextDirection.ltr, child: Window(words)));
}

class Window extends StatefulWidget {
  const Window(this.files, {super.key});
  final List<String> files;
  @override
  State<Window> createState() => _WindowState();
}

class _WindowState extends State<Window> {
  late String page = File(widget.files.first).readAsStringSync();
  var loaded = Completer<void>();
  var inset = 24.0;
  var isShown = _test == null;

  @override
  void initState() {
    super.initState();
    if (_test != null) unawaited(_go().catchError((problem) => say('PROBLEM $problem')).whenComplete(() => ServicesBinding.instance.exitApplication(AppExitType.required)));
  }

  void said(String what) {
    say(what);
    if (what.startsWith('loaded') && !loaded.isCompleted) loaded.complete();
  }

  Future<dynamic> ask(String code) async => (jsonDecode(await tool('Runtime.evaluate', jsonEncode({'expression': code, 'returnByValue': true, 'awaitPromise': true}))) as Map)['result']['value'];
  Future<void> mouse(String type, num x, num y, [int buttons = 0]) =>
      tool('Input.dispatchMouseEvent', jsonEncode({'type': type, 'x': x, 'y': y, 'buttons': buttons, 'button': buttons == 0 && type == 'mouseMoved' ? 'none' : 'left', 'clickCount': 1}));
  Future<void> picture(String name) async {
    final said = jsonDecode(await tool('Page.captureScreenshot', '{"format":"png"}').timeout(const Duration(seconds: 6)));
    File('$_test/$name.png').writeAsBytesSync(base64Decode(said['data']));
  }

  Future<void> wait(int ms) => Future.delayed(Duration(milliseconds: ms));

  Future<void> _go() async {
    await wait(1500);
    setState(() => isShown = true);
    for (final (at, file) in widget.files.indexed) {
      if (at > 0) {
        loaded = Completer();
        setState(() => page = File(file).readAsStringSync());
      }
      say('PAGE ${file.split(RegExp(r'[\\/]')).last}');
      await loaded.future.timeout(const Duration(seconds: 15), onTimeout: () => say('never loaded'));
      if (file.contains('plot')) {
        await _plot();
      } else {
        // A real click, because some doors only open after one.
        await wait(700);
        await mouse('mousePressed', 60, 20, 1);
        await mouse('mouseReleased', 60, 20);
        await wait(file.contains('all') ? 5000 : 1500);
        say('tells ${await ask('window.told ? JSON.stringify(told) : location.href')}');
      }
    }
  }

  Future<void> _plot() async {
    await tool('Emulation.setFocusEmulationEnabled', '{"enabled":true}');
    await wait(1200);
    final spot = jsonDecode(await ask('''(() => { const g = document.querySelector('.js-plotly-plot'), a = g._fullLayout, b = g.getBoundingClientRect();
      return JSON.stringify({x: b.x + a._size.l + a.xaxis.d2p(3), y: b.y + a._size.t + a.yaxis.d2p(9), r: a.xaxis.range, w: [innerWidth, innerHeight]}); })()'''));
    say('before $spot');
    say('seen ${await ask('new Promise((d) => { const t = performance.now(); let n = 0; const go = () => ++n < 20 ? requestAnimationFrame(go) : d(document.visibilityState + " 20 frames in " + Math.round(performance.now() - t)); go(); setTimeout(() => d(document.visibilityState + " frames " + n), 2000); })')}');
    await picture('plot1');
    await mouse('mouseMoved', spot['x'] - 30, spot['y'] + 40);
    await mouse('mouseMoved', spot['x'], spot['y']);
    await wait(400);
    say('pointed ${await ask("[...document.querySelectorAll('.hovertext text')].map((one) => one.textContent).join(' | ')")}');
    await picture('plot2');
    final num x = spot['x'], y = spot['y'];
    await mouse('mousePressed', x - 60, y - 40, 1);
    for (var i = 1; i <= 10; i++) {
      await mouse('mouseMoved', x - 60 + 12 * i, y - 40 + 12 * i, 1);
      await wait(20);
    }
    await mouse('mouseReleased', x + 60, y + 80);
    await wait(700);
    say('zoomed ${await ask("JSON.stringify(document.querySelector('.js-plotly-plot')._fullLayout.xaxis.range)")}');
    await picture('plot3');
    setState(() => inset = 160);
    await wait(500);
    say('smaller ${await ask('JSON.stringify([innerWidth, innerHeight])')}');
    final folder = await _folders();
    setState(() => isShown = false);
    await wait(2500);
    say('folders of the viewer: $folder with it, ${await _folders()} after it');
    loaded = Completer();
    setState(() => isShown = true);
    await loaded.future.timeout(const Duration(seconds: 15), onTimeout: () => say('never loaded'));
    say('shown again');
  }

  Future<int> _folders() async => Directory.systemTemp.listSync().where((one) => one.path.contains('closed-viewer-')).length;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: const Color(0xff282828),
    child: Stack(children: [
      const Positioned(left: 24, top: 8, child: Text('Drawn by Flutter', style: TextStyle(fontSize: 14, color: Color(0xffe0e0e0)))),
      Positioned.fill(left: inset, top: 40, right: inset, bottom: 24, child: isShown ? ClosedViewer(page, said: said) : const SizedBox()),
      const Positioned(left: 60, top: 200, child: ColoredBox(color: Color(0xffe8743b), child: Padding(padding: EdgeInsets.all(12), child: Text('A Flutter box over the page', style: TextStyle(fontSize: 14, color: Color(0xff000000)))))),
    ]),
  );
}
