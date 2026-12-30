// What the app asks of the system that it runs on: dialogs, the browser, the clipboard and its
// window. The answers come from `windows/runner/system.cpp`, `linux/runner/system.cc` and
// `macos/Runner/MainFlutterWindow.swift`.
//
// Whoever cancels a dialog gets null, and that is no mistake. What does not work is a `Refusal`.

import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' show StringCharacters;

import '../core/door.dart';
import 'address.dart';

abstract interface class System {
  /// Lets the user choose a folder. The dialog begins in `start`.
  Future<String?> chooseFolder(String title, {String? start});

  /// Asks where the file goes, and only then for its bytes. Gives where it is now.
  Future<String?> saveFile(String title, {required String name, required FutureOr<Uint8List> Function() bytes});

  /// Opens a web page in the browser of the user, if `webAddress` lets it through.
  Future<void> openAddress(String address);

  /// Opens an `.html` file of this computer there.
  Future<void> openPage(String path);

  /// The picture in the clipboard as a PNG, or null. Some programs put one next to a copied text, so
  /// ask for the text first.
  Future<Uint8List?> copiedPicture();

  /// What the window is called, also in the bar with all windows.
  void setTitle(String title);

  /// The theme, for the bar above the window, and what shows before the first picture.
  void setLook({required bool isDark, required Color page});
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
    final path = _isAway ? _said['APP_CHOICE'] : await _ask<String>('file', [title, fileName(name)]);
    if (path == null) return null;
    final all = await bytes();
    try {
      await File(path).writeAsBytes(all, flush: true);
    } on FileSystemException catch (error) {
      throw Refusal('not_saved', 'It could not be saved: ${error.osError?.message ?? error.message}');
    }
    return path;
  }

  Future<void> _browse(String address) async => _isAway ? null : await _ask<void>('browser', [address]);

  @override
  Future<void> openAddress(String address) async =>
      await _browse(webAddress(address) ?? (throw const Refusal('bad_address', 'Only addresses that begin with https:// can be opened')));

  @override
  Future<void> openPage(String path) async => await _browse(await pageAddress(path));

  @override
  Future<Uint8List?> copiedPicture() => _ask('picture', const []);

  @override
  void setTitle(String title) => _tell('title', [title]);

  @override
  void setLook({required bool isDark, required Color page}) => _tell('look', [isDark, page.toARGB32() & 0xffffff]);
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
