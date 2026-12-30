// A system for tests: it gives what the test puts in, and keeps what the app asked.
//
// `system = FakeSystem(choice: '/a/folder')`, and `system.asked` has `['folder Open a project']`.

import 'dart:async';
import 'dart:typed_data';

import 'package:cakrawala_app/system/system.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

class FakeSystem implements System {
  FakeSystem({this.choice, this.picture, this.problem});

  /// What the user chooses in a dialog. Null cancels it.
  String? choice;
  Uint8List? picture;

  /// Thrown by everything that can go wrong.
  Object? problem;

  final asked = <String>[];
  final saved = <String, Uint8List>{};
  String? title;
  ({bool isDark, Color page})? look;

  void _ask(String what) {
    asked.add(what);
    if (problem case final problem?) throw problem;
  }

  @override
  Future<String?> chooseFolder(String title, {String? start}) async {
    _ask('folder $title');
    return choice;
  }

  @override
  Future<String?> saveFile(String title, {required String name, required FutureOr<Uint8List> Function() bytes}) async {
    _ask('file $name');
    if (choice case final path?) saved[path] = await bytes();
    return choice;
  }

  @override
  Future<void> openAddress(String address) async => _ask('address $address');

  @override
  Future<void> openPage(String path) async => _ask('page $path');

  @override
  Future<Uint8List?> copiedPicture() async {
    _ask('picture');
    return picture;
  }

  @override
  void setTitle(String title) => this.title = title;

  @override
  void setLook({required bool isDark, required Color page}) => look = (isDark: isDark, page: page);
}

/// The app has this one until the test is over.
FakeSystem useFakeSystem({String? choice, Uint8List? picture, Object? problem}) {
  final before = system, fake = FakeSystem(choice: choice, picture: picture, problem: problem);
  system = fake;
  addTearDown(() => system = before);
  return fake;
}
