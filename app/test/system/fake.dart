// A system for tests: it gives what the test puts in, and keeps what the app asked.
//
// `system = FakeSystem(choice: '/a/folder')`, and `system.asked` has `['folder Open a project']`.

import 'dart:async';
import 'dart:typed_data';

import 'package:cakrawala_app/system/system.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

class FakeSystem implements System {
  FakeSystem({this.choice, this.picture, this.pictures, this.problem});

  /// What the user chooses in a dialog. Null cancels it.
  String? choice;
  Uint8List? picture;

  /// What the user chooses as pictures. Null cancels it.
  List<Uint8List>? pictures;

  /// `drops.add((at: …, pictures: () async => […]))` is what somebody drags into the window.
  final drops = StreamController<Drop>.broadcast(sync: true);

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
  Future<String?> chooseFile(String title, {required String name}) async {
    _ask('file $name');
    return choice;
  }

  @override
  Future<String?> chooseData(String title) async {
    _ask('data $title');
    return choice;
  }

  @override
  Future<void> writeFile(String path, Stream<List<int>> bytes) async {
    final all = BytesBuilder();
    await bytes.forEach(all.add);
    saved[path] = all.takeBytes();
  }

  /// What was copied last.
  Uint8List? copied;

  @override
  Future<void> copyPicture(Uint8List png) async {
    _ask('copy');
    copied = png;
  }

  @override
  Future<List<Uint8List>?> choosePictures(String title) async {
    _ask('pictures $title');
    return pictures;
  }

  @override
  Stream<Drop> get dropped => drops.stream;

  @override
  Future<void> openOurs(String address) async => _ask('ours $address');

  @override
  Future<void> openAddress(String address) async => _ask('address $address');

  @override
  Future<void> openFolder(String path) async => _ask('show $path');

  @override
  Future<Uint8List?> copiedPicture() async {
    _ask('picture');
    return picture;
  }

  /// The words that were marked last, here or in another program.
  String? isMarked;

  @override
  Future<String?> marked() async => isMarked;

  @override
  void keepMarked(String words) => isMarked = words;

  @override
  void setTitle(String title) => this.title = title;

  @override
  void setLook({required bool isDark, required Color page}) => look = (isDark: isDark, page: page);

  /// Where somebody can take the window.
  List<Rect> free = const [];
  Rect? full;

  @override
  void setFrame(List<Rect> free, {Rect? full}) {
    this.free = free;
    this.full = full;
  }

  @override
  final ValueNotifier<bool> isFull = ValueNotifier(false);

  @override
  void toggleFull() => asked.add('full');

  @override
  void minimize() => asked.add('minimize');

  @override
  void close() => asked.add('close');
}

/// The app has this one until the test is over.
FakeSystem useFakeSystem({String? choice, Uint8List? picture, List<Uint8List>? pictures, Object? problem}) {
  final before = system, fake = FakeSystem(choice: choice, picture: picture, pictures: pictures, problem: problem);
  system = fake;
  addTearDown(() => system = before);
  return fake;
}
