// Which line of an open list is next, and where a list opens. It only calculates.

import 'dart:math';

import 'package:flutter/services.dart';

/// Letters that come within this time belong together.
const together = Duration(milliseconds: 700);

/// Where a key goes from line `at`, or nothing if it is no key of a list.
int? nextLine(LogicalKeyboardKey key, int at, int count) {
  final last = count - 1;
  if (key == LogicalKeyboardKey.arrowDown) return min(last, at + 1);
  if (key == LogicalKeyboardKey.arrowUp) return max(0, at - 1);
  if (key == LogicalKeyboardKey.pageDown) return min(last, at + 8);
  if (key == LogicalKeyboardKey.pageUp) return max(0, at - 8);
  if (key == LogicalKeyboardKey.home) return 0;
  if (key == LogicalKeyboardKey.end) return last;
  return null;
}

/// The line that begins with what somebody typed. The same letter again goes to the next one.
int? lineWith(String typed, List<String> words, int at) {
  final isRepeated = typed.runes.every((letter) => letter == typed.runes.first);
  final start = (isRepeated ? String.fromCharCode(typed.runes.first) : typed).toLowerCase();
  // A longer word can still be the line that is chosen.
  final from = isRepeated ? at + 1 : at;
  for (var i = 0; i < words.length; i++) {
    final line = (from + i) % words.length;
    if (words[line].toLowerCase().startsWith(start)) return line;
  }
  return null;
}

/// Between a list and what opened it, and between it and the edge of its room.
const _gap = 4.0, _edge = 8.0;

/// How high something beside `opener` can be, if it is as high as it wants.
double roomBeside(Rect opener, Size room) => max(0, max(room.height - opener.bottom, opener.top) - _gap - _edge);

/// Below what opened it, or above if there is more room. Never over the edge of the room.
({double left, double top, double most}) putBeside(Rect opener, Size own, Size room) {
  final below = room.height - opener.bottom - _gap - _edge, above = opener.top - _gap - _edge;
  final isBelow = own.height <= below || below >= above;
  final most = max(0.0, isBelow ? below : above), height = min(own.height, most);
  return (left: max(_edge, min(opener.left, room.width - own.width - _edge)), top: isBelow ? opener.bottom + _gap : opener.top - _gap - height, most: most);
}
