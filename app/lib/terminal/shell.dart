// What the app and the shell of a project say to each other. Knows nothing of widgets.

import 'dart:typed_data';

import 'package:flutter/services.dart' show PhysicalKeyboardKey;

import '../core/door.dart';

/// A piece of what a shell says: its bytes from before `from` up to there.
extension type Said(Json json) {
  int get shell => json['shell'];

  /// How many bytes of the shell were heard with this piece.
  int get from => json['from'];

  /// Each byte as one character, because a piece can end inside of a letter.
  String get text => json['text'];

  /// Whether what was there before has to go.
  bool get isStart => json['is_start'];

  /// Whether a window heard it before, or it is old. Then nobody answers what programs ask.
  bool get isPast => json['is_past'];

  /// Whether the shell has ended, and this was the last of it.
  bool get isOver => json['is_over'];

  /// Where to go on after this piece.
  Json get spot => {'shell': shell, 'from': from};
}

final _letter = RegExp(r'^[a-z]$', caseSensitive: false);

/// What Ctrl-C and Ctrl-V mean: `copy`, `paste` or nothing. Where they do that everywhere, as on Windows
/// and Linux, they do it in most terminals too. On a Mac they belong to the program. `label` is the
/// letter that the key gives, and `key` is where it is.
String? handOf(String label, PhysicalKeyboardKey key, {required bool hasControl, bool hasShift = false, bool hasAlt = false, bool hasMeta = false, required bool isMac}) {
  if (isMac || !hasControl || hasShift || hasAlt || hasMeta) return null;
  // Where the letters are is different in some countries, and some have others altogether.
  final letter = _letter.hasMatch(label) ? label.toLowerCase() : key == PhysicalKeyboardKey.keyC ? 'c' : key == PhysicalKeyboardKey.keyV ? 'v' : '';
  return letter == 'c' ? 'copy' : letter == 'v' ? 'paste' : null;
}

final _answer = RegExp(r'^\x1b(?:[P\]]|\[[?>=]?[\d;]*(?:[Rcn]|\$y)|\[\?\d+u)');

/// Whether this is what a terminal says when a program asks it something, and not a key. Both
/// come the same way.
bool isAnswer(String text) => _answer.hasMatch(text);

Uint8List bytesOf(String text) => Uint8List.fromList(text.codeUnits);

/// The core takes no longer questions than 64 kB, and a letter can need 4 bytes.
const mostTyped = 12000;

/// Sends what is typed in the right order. While one part is on its way, the rest waits.
class Typist {
  Typist(this._send, this._fail);
  final Future<void> Function(String text) _send;
  final void Function(Object error) _fail;
  String _waiting = '';
  bool _isSending = false;

  Future<void> type(String text) async {
    _waiting += text;
    if (_isSending) return;
    _isSending = true;
    try {
      while (_waiting.isNotEmpty) {
        final part = _waiting.substring(0, _endOf(_waiting));
        _waiting = _waiting.substring(part.length);
        await _send(part);
      }
    } on Object catch (error) {
      // What comes after a gap could be another command than the one that was meant.
      _waiting = '';
      _fail(error);
    } finally {
      _isSending = false;
    }
  }
}

/// Not between the two halves of a sign such as 😀.
int _endOf(String text) {
  if (text.length <= mostTyped) return text.length;
  final last = text.codeUnitAt(mostTyped - 1);
  return last >= 0xd800 && last < 0xdc00 ? mostTyped - 1 : mostTyped;
}
