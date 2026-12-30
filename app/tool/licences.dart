// Looks at the licence of everything that comes into the app, as `cargo deny` does for the core:
// the packages of `pubspec.lock`, Flutter itself with all that is inside its engine, the letters, and
// the code that we copied. `dart run tool/licences.dart [FOLDER]`, after `flutter pub get`.

import 'dart:convert';
import 'dart:io';

/// What each allowed licence says and no other one does (D64).
final _allowed = {
  // First, because it has the words of the MIT licence in it.
  'OFL': RegExp('sil open font license'),
  'MIT': RegExp('permission is hereby granted, free of charge, to any person obtaining|licensed under the mit license'),
  'BSD': RegExp('redistributions? of source code must retain|redistribution and use in source and binary forms|governed by a bs?d-style license'),
  'Apache-2.0': RegExp('apache license,? version 2.0|spdx-license-identifier: apache-2.0'),
  'Zlib': RegExp('altered source versions must be plainly marked'),
  'ISC': RegExp('permission to use, copy, modify,? and( or)? distribute this software for any purpose with or without fee'),
  'Unicode': RegExp('unicode data files|unicode, inc. license|unicode license v3|terms of use: http: www.unicode.org copyright.html'),
};

/// Only parts of Flutter's engine have these. They are like the others: they ask to keep the text, or
/// to name the makers, and nothing for our own code.
final _inFlutter = {
  'MIT, old': RegExp(
    'permission is hereby granted, without written agreement and without license or royalty fees'
    '|permission to use, copy, modify,( and)? distribute(, and sell)? this software (and its documentation )?for any purpose (and |is hereby granted )?without fee',
  ),
  'IJG': RegExp("independent jpeg group's (free jpeg )?software|covered by three compatible bsd-style open source licenses"),
  'Boost': RegExp('boost software license - version 1.0'),
  'NVIDIA': RegExp('nvidia corporation.{1,20}supplies this software to you in consideration of your agreement'),
  'CC0': RegExp('creative commons zero declaration'),
  'public domain': RegExp('the source code for sqlite is in the public domain'),
};

/// A part of the engine that only names its makers. The licence of that part is in another place.
final _isOnlyNames = RegExp(r'^(?!.*(licen[cs]e|permission|permitted|terms|conditions))');

/// They want something for our own code too.
final _never = RegExp(
  r'gnu (lesser |library |affero )?general public|\b[al]?gpl(v?\d|\b)|mozilla public|\bmpl\b|server side public|business source license|commons clause'
  r'|eclipse public|common development and distribution|european union public|creative commons attribution|non-?commercial',
);

/// The tools of LLVM say with which one of those they get along.
final _isAdded = RegExp(r'if you combine or link compiled forms of this software with software that is licensed under the gplv2.*?conditions of the gplv2');

String _plain(String text) => text.replaceAll(RegExp(r'[*#/;"\s]+'), ' ').toLowerCase();

/// The licence of a text, or null if it is none that may come in.
String? licenceOf(String text, {bool isFlutter = false, bool isFont = false}) {
  final plain = _plain(text);
  final kind = [..._allowed.entries, if (isFlutter) ..._inFlutter.entries].where((one) => one.value.hasMatch(plain)).map((one) => one.key).firstOrNull;
  if (kind == null || (kind == 'OFL' && !isFont)) return null;
  return _never.hasMatch(plain.replaceAll(_isAdded, '')) ? null : kind;
}

typedef Found = ({Map<String, int> kinds, List<String> problems});

/// Everything in the app at `folder`.
Found look(String folder) {
  final kinds = <String, int>{}, problems = <String>[];
  void see(String name, String text, {bool isFlutter = false, bool isFont = false}) {
    final kind = licenceOf(text, isFlutter: isFlutter, isFont: isFont);
    if (kind != null) kinds[kind] = (kinds[kind] ?? 0) + 1;
    final start = text.trim().split('\n').first.trim();
    if (kind == null) problems.add('$name: its licence is not one of those that are allowed ("${start.length > 90 ? '${start.substring(0, 90)}…' : start}")');
  }

  String? read(String path) => File(path).existsSync() ? File(path).readAsStringSync() : null;

  final about = File('$folder/.dart_tool/package_config.json');
  final places = {
    for (final one in (jsonDecode(about.readAsStringSync()) as Map<String, dynamic>)['packages'] as List)
      if (one case {'name': final String name, 'rootUri': final String root}) name: about.parent.uri.resolve(root.endsWith('/') ? root : '$root/').toFilePath(),
  };
  final locked = RegExp(r'^  (\w+):\n((?: {4}.*\n?)+)', multiLine: true).allMatches(File('$folder/pubspec.lock').readAsStringSync().replaceAll('\r', ''));
  if (locked.isEmpty) problems.add('pubspec.lock names no package');
  for (final package in locked) {
    final name = package[1]!, said = package[2]!;
    final isFlutter = said.contains('source: sdk');
    if (!isFlutter && !(said.contains('source: hosted') && said.contains('url: "https://pub.dev"'))) problems.add('$name: it does not come from pub.dev');
    final place = places[name];
    // Flutter's packages lie inside of it, and there is one licence for them.
    final text = place == null ? null : read('${place}LICENSE') ?? (isFlutter ? read('${place}../../LICENSE') : null);
    if (text == null) {
      problems.add('$name: there is no file with its licence');
    } else if (name == 'sky_engine') {
      // The engine is made of many, each with its names, an empty line and its text.
      for (final part in text.split('\n${'-' * 80}\n')) {
        final names = part.split('\n\n').first, words = part.substring(names.length);
        if (!_isOnlyNames.hasMatch(_plain(words))) see('Flutter (${names.trim().split('\n').join(', ')})', words, isFlutter: true);
      }
    } else {
      see(name, text, isFlutter: isFlutter);
    }
  }

  // It is only shown in the app if it is one of its assets.
  final listed = File('$folder/pubspec.yaml').readAsStringSync();
  final own = [
    for (final place in ['lib', 'fonts'])
      if (Directory('$folder/$place').existsSync()) ...Directory('$folder/$place').listSync(recursive: true).whereType<File>(),
  ];
  for (final file in own) {
    final path = file.path.substring(folder.length + 1).replaceAll(r'\', '/');
    if (!RegExp(r'/LICENSE$|-(OFL|LICENSE)\.txt$').hasMatch(path)) continue;
    see(path, file.readAsStringSync(), isFont: path.startsWith('fonts/'));
    if (!RegExp('^    - ${RegExp.escape(path)}\\s*\$', multiLine: true).hasMatch(listed)) problems.add('$path: it is not among the assets in pubspec.yaml, so the app can not show it');
  }
  // The letters of `KaTeX_Main` belong to `KaTeX`.
  for (final family in RegExp(r'^    - family: ([^_\n]+)', multiLine: true).allMatches(listed).map((one) => one[1]!.trim().replaceAll(' ', '')).toSet()) {
    if (!['OFL', 'LICENSE'].any((kind) => File('$folder/fonts/$family-$kind.txt').existsSync())) problems.add('$family: there is no file with the licence of these letters');
  }
  return (kinds: kinds, problems: problems);
}

void main(List<String> words) {
  final (:kinds, :problems) = look(Directory(words.firstOrNull ?? '.').absolute.path.replaceAll(RegExp(r'[/\\]\.?$'), ''));
  for (final problem in problems) {
    stderr.writeln(problem);
  }
  if (problems.isNotEmpty) exit(1);
  stdout.writeln('all licences are allowed: ${[for (final MapEntry(:key, :value) in kinds.entries) '$value $key'].join(', ')}');
}
