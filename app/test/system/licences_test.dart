import 'dart:convert';
import 'dart:io';

import 'package:cakrawala_app/system/licences.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../tool/licences.dart';

const _mit = 'MIT License\n\nCopyright (c) 2026 Somebody\n\nPermission is hereby granted, free of charge, to any person obtaining a copy\nof this software';
const _gpl = '                    GNU GENERAL PUBLIC LICENSE\n                       Version 3, 29 June 2007\n\n The GNU General Public License is a free, copyleft license';
final _ofl = File('fonts/Selawik-OFL.txt').readAsStringSync();

/// An app with one package that has this licence.
String made(String? licence, {String from = 'https://pub.dev', Map<String, String> files = const {}, String assets = '', String fonts = ''}) {
  final folder = Directory.systemTemp.createTempSync('licences');
  addTearDown(() => folder.deleteSync(recursive: true));
  void write(String path, String text) => File('${folder.path}/$path')
    ..createSync(recursive: true)
    ..writeAsStringSync(text);
  write('app/pubspec.yaml', 'name: app\nflutter:\n  assets:\n$assets  fonts:\n$fonts');
  write('app/pubspec.lock', 'packages:\n  made_up:\n    dependency: "direct main"\n    description:\n      name: made_up\n      url: "$from"\n    source: hosted\n    version: "1.0.0"\nsdks:\n  dart: ">=3.14.0"\n');
  write('app/.dart_tool/package_config.json', jsonEncode({'packages': [{'name': 'made_up', 'rootUri': '../../made_up'}]}));
  if (licence != null) write('made_up/LICENSE', licence);
  files.forEach((path, text) => write('app/$path', text));
  return '${folder.path}/app';
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('everything in our app may be there', () {
    final (:kinds, :problems) = look(Directory.current.path);
    expect(problems, isEmpty);
    expect(kinds['BSD'], greaterThan(20));
    expect(kinds['OFL'], greaterThan(1));
  });

  test('a package under the GPL may not come in', () {
    expect(look(made(_mit)).problems, isEmpty);
    expect(look(made(_gpl)).problems.single, startsWith('made_up: its licence is not one of those that are allowed ("GNU GENERAL PUBLIC LICENSE")'));
  });

  test('neither may one that is not clear', () {
    for (final licence in [
      '$_mit\n\nIt is also under the terms of the GNU Lesser General Public License', '$_mit with the Commons Clause', 'Mozilla Public License Version 2.0', 'All rights reserved.', '', _ofl,
      // Fine inside of Flutter, but nobody has looked at another one.
      'Boost Software License - Version 1.0 - August 17th, 2003',
    ]) {
      expect(look(made(licence)).problems, hasLength(1), reason: licence);
    }
    expect(look(made(null)).problems, ['made_up: there is no file with its licence']);
    expect(look(made(_mit, from: 'https://example.com')).problems, ['made_up: it does not come from pub.dev']);
  });

  test('code that we copied has its licence, and the app can show it', () {
    const place = 'lib/copied/LICENSE', listed = '    - lib/copied/LICENSE\n';
    expect(look(made(_mit, files: const {place: _mit}, assets: listed)).problems, isEmpty);
    expect(look(made(_mit, files: const {place: _mit})).problems.single, contains('not among the assets'));
    expect(look(made(_mit, files: const {place: _gpl}, assets: listed)).problems.single, startsWith(place));
    expect(look(made(_mit, files: {place: _ofl}, assets: listed)).problems, hasLength(1), reason: 'only for letters');
  });

  test('letters have a licence', () {
    const fonts = '    - family: Some Letters_Bold\n', listed = '    - fonts/SomeLetters-OFL.txt\n';
    expect(look(made(_mit, fonts: fonts)).problems, ['SomeLetters: there is no file with the licence of these letters']);
    expect(look(made(_mit, fonts: fonts, files: {'fonts/SomeLetters-OFL.txt': _ofl}, assets: listed)).problems, isEmpty);
  });

  test('the app has the texts', () async {
    addLicences();
    final all = await licences();
    expect(all.firstWhere((one) => one.of.contains('Selawik')).text, contains('SIL OPEN FONT LICENSE'));
    expect(all.expand((one) => one.of), containsAll(['CascadiaMono', 'KaTeX', 'xterm']));
  });

  test('it also has those of the core, from the file beside it', () async {
    final folder = Directory.systemTemp.createTempSync('licences');
    addTearDown(() => folder.deleteSync(recursive: true));
    final line = '~' * 80, file = File('${folder.path}/LICENCES.txt');
    expect(await ofCore([file]), isEmpty, reason: 'while we work on it, there is none');
    file.writeAsStringSync('$line\nDuckDB, re2\n$line\n\nFirst\n=====\n\nline\n\n$line\nserde 1.0.2\n$line\n\nSecond\n');
    final all = await ofCore([File('${folder.path}/nowhere.txt'), file]);
    expect([for (final one in all) one.of.join('+')], ['DuckDB+re2', 'serde 1.0.2']);
    expect([for (final one in all) one.text], ['First\n=====\n\nline', 'Second']);
  });
}
