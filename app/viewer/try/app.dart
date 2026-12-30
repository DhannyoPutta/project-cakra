// Tries the place of a page in the real window: `flutter build windows -t viewer/try/app.dart`, and then
// `cakrawala-app.exe FOLDER` with `APP_AWAY`. It writes what happened to FOLDER/said.txt, and waits for
// the file FOLDER/NAME before each step, so that `window.ps1` can look in between.

import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:cakrawala_app/frame.dart';
import 'package:cakrawala_app/parts/above.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/viewer/shown_page.dart';
import 'package:cakrawala_app/viewer/viewer.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

late final String folder;
final watch = Stopwatch()..start();
void say(String line) => File('$folder/said.txt').writeAsStringSync('${watch.elapsedMilliseconds} $line\n', mode: FileMode.append, flush: true);

class Heard implements Viewer {
  Heard(this.real);
  final Viewer real;
  @override
  Stream<String> get said => real.said.map((line) {
    say('said $line');
    return line;
  });
  @override
  void place(Placed placed) {
    say('place $placed');
    real.place(placed);
  }
  @override
  void show(bool isShown) => real.show(isShown);
  @override
  void focus(String to) {
    say('focus $to');
    real.focus(to);
  }
  @override
  void close() => real.close();
}

Future<void> main(List<String> words) async {
  WidgetsFlutterBinding.ensureInitialized();
  folder = words.first;
  await clearOldPages();
  say('cleared');
  runApp(const App(child: Try()));
}

class Try extends StatefulWidget {
  const Try({super.key});
  @override
  State<Try> createState() => _TryState();
}

class _TryState extends State<Try> {
  final scroll = ScrollController(), above = ValueNotifier(false), before = FocusNode(), after = FocusNode();
  final page = File('$folder/page.html').readAsBytesSync();
  bool isThere = true;

  @override
  void initState() {
    super.initState();
    unawaited(_go());
  }

  Future<void> _step(String name) async {
    while (!File('$folder/$name').existsSync()) {
      await Future<void>.delayed(const Duration(milliseconds: 20));
    }
    say('STEP $name');
  }

  String get _who => before.hasPrimaryFocus ? 'before' : after.hasPrimaryFocus ? 'after' : 'neither';

  Future<void> _go() async {
    await _step('scroll');
    scroll.jumpTo(200);
    await _step('hide');
    above.value = true;
    await _step('back');
    above.value = false;
    scroll.jumpTo(0);
    before.requestFocus();
    await _step('into');
    before.nextFocus();
    await _step('tabbed');
    say('focus is at $_who');
    after.previousFocus();
    await _step('escaped');
    say('focus is at $_who');
    before.requestFocus();
    await _step('pressed');
    await _step('click');
    before.requestFocus();
    await _step('gone');
    setState(() => isThere = false);
    await _step('again');
    setState(() => isThere = true);
    await _step('end');
    exit(0);
  }

  @override
  Widget build(BuildContext context) => Stack(children: [
    _under(),
    ValueListenableBuilder(valueListenable: above, builder: (_, isOver, _) => isOver ? const Positioned(left: 100, top: 200, child: Over(child: SizedBox(width: 80, height: 80))) : const SizedBox()),
  ]);

  Widget _under() => Column(children: [
    Button('before', focus: before, onPress: () {}),
    Expanded(child: SingleChildScrollView(
      controller: scroll,
      child: Column(children: [
        const SizedBox(height: 60),
        SizedBox(height: 500, child: isThere ? ShownPage(page, name: 'report', 
          // ignore: invalid_use_of_visible_for_testing_member
          open: (Uint8List page) => Heard(openViewer(page)!)) : null),
        const SizedBox(height: 900),
      ]),
    )),
    Button('after', focus: after, onPress: () {}),
  ]);
}
