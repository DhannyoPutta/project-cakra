import 'package:flutter/services.dart';

const _esc = '\x1b';

final _arrows = {LogicalKeyboardKey.arrowUp: 'A', LogicalKeyboardKey.arrowDown: 'B', LogicalKeyboardKey.arrowRight: 'C', LogicalKeyboardKey.arrowLeft: 'D', LogicalKeyboardKey.home: 'H', LogicalKeyboardKey.end: 'F'};
final _firstKeys = {LogicalKeyboardKey.f1: 'P', LogicalKeyboardKey.f2: 'Q', LogicalKeyboardKey.f3: 'R', LogicalKeyboardKey.f4: 'S'};
final _numbered = {
  LogicalKeyboardKey.delete: 3, LogicalKeyboardKey.f5: 15, LogicalKeyboardKey.f6: 17, LogicalKeyboardKey.f7: 18, LogicalKeyboardKey.f8: 19,
  LogicalKeyboardKey.f9: 20, LogicalKeyboardKey.f10: 21, LogicalKeyboardKey.f11: 23, LogicalKeyboardKey.f12: 24,
};

/// Keys of the number pad without numbers on them.
final _sameAs = {
  LogicalKeyboardKey.numpadEnter: LogicalKeyboardKey.enter, LogicalKeyboardKey.numpad8: LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.numpad2: LogicalKeyboardKey.arrowDown,
  LogicalKeyboardKey.numpad4: LogicalKeyboardKey.arrowLeft, LogicalKeyboardKey.numpad6: LogicalKeyboardKey.arrowRight, LogicalKeyboardKey.numpad7: LogicalKeyboardKey.home,
  LogicalKeyboardKey.numpad1: LogicalKeyboardKey.end, LogicalKeyboardKey.numpad9: LogicalKeyboardKey.pageUp, LogicalKeyboardKey.numpad3: LogicalKeyboardKey.pageDown,
  LogicalKeyboardKey.numpad0: LogicalKeyboardKey.insert, LogicalKeyboardKey.numpadDecimal: LogicalKeyboardKey.delete,
};

/// What a program gets for a key that is no plain letter, or null. The same as from xterm.js. [character] is what the key would write.
String? sequenceOf(LogicalKeyboardKey key, String? character, {bool shift = false, bool alt = false, bool ctrl = false, bool meta = false, required bool isApplication, required bool isMac}) {
  final modifiers = (shift ? 1 : 0) | (alt ? 2 : 0) | (ctrl ? 4 : 0) | (meta ? 8 : 0), code = modifiers + 1;
  if (character == null || character.isEmpty || key == LogicalKeyboardKey.numpadEnter) key = _sameAs[key] ?? key;
  if (_arrows[key] case final letter?) {
    final isArrow = 'ABCD'.contains(letter);
    if (meta && isArrow) return null;
    return modifiers != 0 ? '$_esc[1;$code$letter' : isApplication ? '${_esc}O$letter' : '$_esc[$letter';
  }
  if (_firstKeys[key] case final letter?) return modifiers != 0 ? '$_esc[1;$code$letter' : '${_esc}O$letter';
  if (_numbered[key] case final number?) return modifiers != 0 ? '$_esc[$number;$code~' : '$_esc[$number~';
  switch (key) {
    case LogicalKeyboardKey.backspace:
      return '${alt ? _esc : ''}${ctrl ? '\b' : '\x7f'}';
    case LogicalKeyboardKey.tab:
      return shift ? '$_esc[Z' : '\t';
    case LogicalKeyboardKey.enter:
      return alt ? '$_esc\r' : '\r';
    case LogicalKeyboardKey.escape:
      return alt ? '$_esc$_esc' : _esc;
    case LogicalKeyboardKey.insert:
      return shift || ctrl ? null : '$_esc[2~';
    case LogicalKeyboardKey.pageUp || LogicalKeyboardKey.pageDown:
      final number = key == LogicalKeyboardKey.pageUp ? 5 : 6;
      return shift ? null : ctrl ? '$_esc[$number;$code~' : '$_esc[$number~';
  }
  final id = key.keyId;
  if (id >= 0x7F) return null;
  // AltGr writes letters and comes as both of them.
  final isAltGr = alt && ctrl && character != null && character.isNotEmpty && character.codeUnitAt(0) >= 0x20;
  if (isAltGr) return null;
  if (ctrl && !alt && !meta) {
    if (character == '_' || shift && key == LogicalKeyboardKey.minus) return '\x1f';
    if (shift && (character == '@' || key == LogicalKeyboardKey.digit2)) return '\x00';
    if (shift) return null;
    return switch (id) {
      >= 0x61 && <= 0x7A => String.fromCharCode(id - 0x60),
      0x20 => '\x00',
      >= 0x33 && <= 0x37 => String.fromCharCode(id - 0x33 + 27),
      0x38 => '\x7f',
      0x5B || 0x5C || 0x5D => String.fromCharCode(id - 0x40),
      _ => null,
    };
  }
  if (alt && !isMac && !meta) {
    if (id >= 0x61 && id <= 0x7A) {
      return '$_esc${ctrl ? String.fromCharCode(id - 0x60) : shift ? String.fromCharCode(id - 0x20) : String.fromCharCode(id)}';
    }
    if (id == 0x20) return '$_esc${ctrl ? '\x00' : ' '}';
    if (!ctrl && id > 0x20) return '$_esc${character != null && character.isNotEmpty ? character : key.keyLabel}';
  }
  return null;
}
