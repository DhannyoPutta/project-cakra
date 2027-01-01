// What the app asks of the system that it runs on: dialogs, the browser, the clipboard and its
// window. The answers come from `windows/runner/system.cpp`, `linux/runner/system.cc` and
// `macos/Runner/MainFlutterWindow.swift`.
//
// Whoever cancels a dialog gets null, and that is no mistake. What does not work is a `Refusal`.

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' show StringCharacters;

import '../core/door.dart';
import 'address.dart';
import 'larger.dart';
import 'saving.dart';

/// Files that somebody let go above the window, `at` this place in it. Whoever is there asks for the
/// pictures, and only then they are read. Like `choosePictures`, it can throw a `Refusal`.
typedef Drop = ({Offset at, Future<List<Uint8List>> Function() pictures});

abstract interface class System {
  /// Lets the user choose a folder. The dialog begins in `start`.
  Future<String?> chooseFolder(String title, {String? start});

  /// Asks where the file goes, and only then for its bytes. Gives where it is now.
  Future<String?> saveFile(String title, {required String name, required FutureOr<Uint8List> Function() bytes});

  /// Asks where a file goes. The dialog itself asks before it takes the name of one that is there.
  Future<String?> chooseFile(String title, {required String name});

  /// Lets the user choose one file of any kind, and gives where it is. It is not read here.
  Future<String?> chooseData(String title);

  /// Writes it there, all of it or nothing (`saving.dart`).
  Future<void> writeFile(String path, Stream<List<int>> bytes);

  /// Puts a picture on the clipboard, so that other programs can paste it. Never the SVG of a drawing: that is a
  /// file of a stranger, and the other program may do what it says.
  Future<void> copyPicture(Uint8List png);

  /// Lets the user choose one or more pictures, and reads them. The core still looks at what is in
  /// them. Without SVG, because that can have a program in it.
  Future<List<Uint8List>?> choosePictures(String title);

  /// Each time that files of this computer are dragged into the window.
  Stream<Drop> get dropped;

  /// Opens a web page in the browser of the user, if `webAddress` lets it through.
  Future<void> openAddress(String address);

  /// Opens a page there that our core gives once (`openPage` in `clean.dart`).
  Future<void> openOurs(String address);

  /// Shows a folder of this computer in the program of the system for that.
  Future<void> openFolder(String path);

  /// The picture in the clipboard as a PNG, or null. Some programs put one next to a copied text, so
  /// ask for the text first.
  Future<Uint8List?> copiedPicture();

  /// The words that were marked last, here or in another program, which the middle button pastes. Only Linux knows
  /// them, elsewhere it is null.
  Future<String?> marked();

  /// Keeps words for that. Elsewhere it does nothing.
  void keepMarked(String words);

  /// What the window is called, also in the bar with all windows.
  void setTitle(String title);

  /// The theme, for the edge of the window, and what shows before the first picture.
  void setLook({required bool isDark, required Color page});

  /// The window has no bar of the system above it. The app draws its own (`own_frame.dart`), and says here where
  /// somebody can take the window in it, in the points of the app. There the system does all that it does with a
  /// bar of its own: moving, a double click, the menu of the window. Windows shows its ways to place the window
  /// beside `full`, the button for that.
  void setFrame(List<Rect> free, {Rect? full});

  /// Whether the window fills the screen.
  ValueListenable<bool> get isFull;

  /// Makes it fill the screen, or puts it back.
  void toggleFull();
  void minimize();

  /// As if somebody had closed it in any other way. The app can still ask.
  void close();
}

/// The one that the app uses. A test puts its own one here.
System system = NativeSystem();

class NativeSystem implements System {
  NativeSystem({Map<String, String>? environment}) : _said = environment ?? Platform.environment;

  static const _channel = MethodChannel('cakrawala/system');
  final Map<String, String> _said;

  /// For tests of the whole app. Then nothing comes up on the screen: `APP_CHOICE` is what a dialog
  /// gives, and no browser starts.
  late final bool _isAway = (_said['APP_AWAY'] ?? '').isNotEmpty;

  bool get _isLinux => defaultTargetPlatform == TargetPlatform.linux;

  final _dropped = StreamController<Drop>.broadcast();
  final _isFull = ValueNotifier(false);

  /// What the system says by itself.
  late final void _hearing = _channel.setMethodCallHandler((call) async {
    switch ((call.method, call.arguments)) {
      case ('dropped', [final double x, final double y, final List<Object?> paths]) when paths.isNotEmpty:
        _dropped.add((at: Offset(x, y) / larger.value, pictures: () => readPictures(paths.cast())));
      case ('full', [final bool isFull]): _isFull.value = isFull;
    }
  });

  @override
  Stream<Drop> get dropped {
    _hearing;
    return _dropped.stream;
  }

  Future<T?> _ask<T>(String what, List<Object?> about) async {
    try {
      return await _channel.invokeMethod<T>(what, about);
    } on PlatformException catch (error) {
      throw Refusal(error.code, error.message ?? 'The system refused it');
    }
  }

  /// The window looks a little different without it, and nobody has to know.
  void _tell(String what, List<Object?> about) => unawaited(_ask<void>(what, about).onError<Object>((_, _) {}));

  @override
  Future<String?> chooseFolder(String title, {String? start}) async => _isAway ? _said['APP_CHOICE'] : await _ask('folder', [title, start]);

  @override
  Future<String?> saveFile(String title, {required String name, required FutureOr<Uint8List> Function() bytes}) async {
    final path = await chooseFile(title, name: name);
    if (path == null) return null;
    await writeFile(path, Stream.value(await bytes()));
    return path;
  }

  @override
  Future<String?> chooseFile(String title, {required String name}) async => _isAway ? _said['APP_CHOICE'] : await _ask<String>('file', [title, fileName(name)]);

  @override
  Future<String?> chooseData(String title) async => _isAway ? _said['APP_CHOICE'] : await _ask('data', [title]);

  @override
  Future<void> writeFile(String path, Stream<List<int>> bytes) => writeWhole(path, bytes);

  @override
  Future<void> copyPicture(Uint8List png) => _ask('copy', [png]);

  @override
  Future<List<Uint8List>?> choosePictures(String title) async {
    final paths = _isAway ? _said['APP_CHOICE']?.split('\n') : await _ask<List<Object?>>('pictures', [title, pictureEndings]);
    return paths == null ? null : await readPictures(paths.cast());
  }

  Future<void> _browse(String address) async => _isAway ? null : await _ask<void>('browser', [address]);

  @override
  Future<void> openAddress(String address) async =>
      await _browse(webAddress(address) ?? (throw const Refusal('bad_address', 'Only addresses that begin with https:// or http:// can be opened')));

  @override
  Future<void> openOurs(String address) async => await _browse(ourAddress(address) ?? (throw const Refusal('bad_address', 'This is no page of Cakrawala')));

  @override
  Future<void> openFolder(String path) async {
    final folder = Directory(path);
    // A program with the name of the folder must not start instead.
    if (!folder.isAbsolute || !folder.existsSync()) throw const Refusal('no_folder', 'This folder is not there');
    if (_isAway) return;
    final (program, words) = Platform.isWindows ? ('${_said['SystemRoot'] ?? r'C:\Windows'}\\explorer.exe', [folder.path])
        : (Platform.isMacOS ? '/usr/bin/open' : 'xdg-open', [folder.path]);
    try {
      await Process.start(program, words, mode: ProcessStartMode.detached);
    } on ProcessException {
      throw Refusal('no_program', 'Nothing here shows folders. It is ${folder.path}');
    }
  }

  @override
  Future<Uint8List?> copiedPicture() => _ask('picture', const []);

  @override
  Future<String?> marked() async => _isLinux ? await _ask('marked', const []) : null;

  @override
  void keepMarked(String words) => _isLinux ? _tell('mark', [words]) : null;

  @override
  void setTitle(String title) => _tell('title', [title]);

  @override
  void setLook({required bool isDark, required Color page}) => _tell('look', [isDark, page.toARGB32() & 0xffffff]);

  @override
  void setFrame(List<Rect> free, {Rect? full}) {
    _hearing;
    List<double> four(Rect one) => [for (final side in [one.left, one.top, one.right, one.bottom]) side * larger.value];
    _tell('frame', [[for (final one in free) ...four(one)], if (full == null) null else four(full)]);
  }

  @override
  ValueListenable<bool> get isFull => _isFull;

  @override
  void toggleFull() => _tell('toggle', const []);

  @override
  void minimize() => _tell('minimize', const []);

  @override
  void close() => _tell('close', const []);
}

/// Those that a story can have (`images.rs`).
const pictureEndings = ['png', 'jpg', 'jpeg', 'gif', 'webp'];

/// In megabytes. The core takes no larger one. The second is for all together, because they are in
/// the memory at the same time.
const _largest = 20, _most = 200;

/// All of them, or a `Refusal` that says which one does not fit.
Future<List<Uint8List>> readPictures(List<String> paths) async {
  final files = [for (final path in paths) File(path)];
  var size = 0;
  try {
    for (final file in files) {
      final name = file.uri.pathSegments.lastWhere((part) => part.isNotEmpty, orElse: () => ''), about = await file.stat();
      if (about.type != FileSystemEntityType.file || !pictureEndings.contains(name.split('.').last.toLowerCase())) {
        throw Refusal('no_picture', '$name is no picture. It can be a PNG, JPEG, GIF or WebP file');
      }
      if (about.size > _largest * 1024 * 1024) throw Refusal('too_large', '$name has more than $_largest MB');
      if ((size += about.size) > _most * 1024 * 1024) throw const Refusal('too_large', 'These are more than $_most MB together. Take fewer at once');
    }
    return [for (final file in files) await file.readAsBytes()];
  } on FileSystemException catch (error) {
    throw Refusal('not_read', 'The picture could not be read: ${error.osError?.message ?? error.message}');
  }
}

/// A name that every system can write.
String fileName(String name) {
  final clean = name.replaceAll(RegExp(r'[<>:"/\\|?*\x00-\x1f\x7f\u202a-\u202e\u2066-\u2069]'), '-').replaceAll(RegExp(r'^[ .]+|[ .]+$'), '');
  final ending = RegExp(r'\.[A-Za-z0-9]{1,8}$').stringMatch(clean) ?? '';
  final first = clean.substring(0, clean.length - ending.length).characters.take(100).string;
  // Windows has devices of these names.
  final isDevice = RegExp(r'^(con|prn|aux|nul|com\d|lpt\d)(\.|$)', caseSensitive: false).hasMatch('$first$ending');
  return first.isEmpty ? 'file$ending' : '${isDevice ? '-' : ''}$first$ending';
}
