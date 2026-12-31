// The app with a hand: it starts the core and does what a file tells it, so that the parts that touch
// the system can be tried for real. `flutter build linux -t test/drive.dart`, then
//
//   APP_DO=do.txt APP_SAYS=says.txt cakrawala-app FOLDER
//
// Each line in `do.txt` is one of the calls below. What came of it is the next line in `says.txt`.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/launch.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/frame.dart';
import 'package:cakrawala_app/system/licences.dart';
import 'package:cakrawala_app/system/system.dart';
import 'package:flutter/widgets.dart';

final _does = File(Platform.environment['APP_DO']!), _says = File(Platform.environment['APP_SAYS']!);
final _theme = ValueNotifier('computer');

void _say(Object? what) => _says.writeAsStringSync('$what\n', mode: FileMode.append, flush: true);

Future<Object?> _do(Core? core, String line) async {
  final [what, ...rest] = line.split(' ');
  final about = rest.join(' ');
  switch (what) {
    case 'folder': return system.chooseFolder(about);
    case 'save': return system.saveFile('Save as', name: about, bytes: () => File(Platform.resolvedExecutable).readAsBytes().then((all) => all.sublist(0, 1000)));
    case 'address': await system.openAddress(about);
    case 'picture': return (await system.copiedPicture())?.take(8).toList();
    case 'copy': await system.copyPicture(File(about).readAsBytesSync(), drawing: utf8.encode('<svg xmlns="http://www.w3.org/2000/svg"/>'));
    case 'mark': system.keepMarked(about);
    case 'marked': return system.marked();
    case 'pictures': return (await system.choosePictures(about))?.map((one) => one.length).toList();
    case 'title': system.setTitle(about);
    case 'theme': _theme.value = about;
    case 'licences': return (await licences()).length;
    case 'run': return _run(core!.door);
    case 'shell':
      final Json shell = await core!.door.post('/api/at/1/terminal', const {'columns': 80, 'rows': 24}) as Json;
      return core.door.post('/api/at/1/terminal/keys', {'shell': shell['shell'], 'text': '$about\r'});
    case 'stop': await core!.stop();
  }
  return 'yes';
}

/// Says yes to everything that is asked before.
Future<Object?> _run(Door door) async {
  final state = await door.get('/api/at/1/state') as Json;
  if (state['question'] case {'id': final Object id}) await door.post('/api/at/1/allow', {'id': id});
  final run = await door.post('/api/at/1/run', const {});
  return run is Json && run['asks'] != null ? door.post('/api/at/1/run', {'heavy': (run['asks'] as Json)['id']}) : run;
}

Future<void> _listen(List<String> words) async {
  Core? core;
  try {
    if (words.isNotEmpty) core = await Core.start(folder: words.first, hasTerminal: true);
    _say('ready');
  } on Object catch (error) {
    _say(error);
  }
  var done = 0;
  while (true) {
    await Future<void>.delayed(const Duration(milliseconds: 50));
    if (!_does.existsSync()) continue;
    final lines = _does.readAsLinesSync();
    while (done < lines.length) {
      try {
        _say('${lines[done]} -> ${await _do(core, lines[done])}');
      } on Object catch (error) {
        _say('${lines[done]} !! $error');
      }
      done++;
    }
  }
}

void main(List<String> words) {
  addLicences();
  runApp(ValueListenableBuilder(valueListenable: _theme, builder: (_, theme, _) => App(looks: readLooks({'theme': theme}), child: const Center(child: Text('The app with a hand')))));
  system.dropped.listen((drop) async {
    try {
      _say('dropped at ${drop.at.dx} ${drop.at.dy}: ${(await drop.pictures()).map((one) => one.length).toList()}');
    } on Object catch (error) {
      _say('dropped at ${drop.at.dx} ${drop.at.dy} !! $error');
    }
  });
  unawaited(_listen(words));
}
