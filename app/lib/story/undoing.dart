// What Ctrl-Z needs. Letters that are typed one after the other go back together, and what a
// button did goes back alone.

import 'package:flutter/services.dart' show TextEditingValue, TextSelection;

/// One change: at `from`, `came` stands instead of `gone`.
typedef Change = ({int from, String gone, String came});

/// The one place where two texts differ.
Change differenceOf(String before, String now) {
  final most = before.length < now.length ? before.length : now.length;
  var from = 0, same = 0;
  while (from < most && before.codeUnitAt(from) == now.codeUnitAt(from)) {
    from++;
  }
  while (same < most - from && before.codeUnitAt(before.length - 1 - same) == now.codeUnitAt(now.length - 1 - same)) {
    same++;
  }
  return (from: from, gone: before.substring(from, before.length - same), came: now.substring(from, now.length - same));
}

/// Where a place in the text is after a change.
int placeAfter(int at, Change change) {
  final (:from, :gone, :came) = change;
  return at <= from ? at : at >= from + gone.length ? at + came.length - gone.length : from + came.length;
}

typedef _Done = ({Change change, TextSelection before, TextSelection after, bool isTyped});

/// Whoever stops for longer than this begins something new.
const _pause = Duration(milliseconds: 500);
const _most = 1000;

class Undoing {
  final _back = <_Done>[], _ahead = <_Done>[];
  final _since = Stopwatch();

  void did(TextEditingValue before, TextEditingValue now, {required bool isTyped}) {
    final change = differenceOf(before.text, now.text), last = _back.lastOrNull;
    final goesOn = isTyped && _ahead.isEmpty && last != null && last.isTyped && _since.isRunning && _since.elapsed < _pause ? _together(last.change, change) : null;
    _ahead.clear();
    if (goesOn != null) _back.removeLast();
    _back.add((change: goesOn ?? change, before: goesOn == null ? before.selection : last!.before, after: now.selection, isTyped: isTyped));
    if (_back.length > _most) _back.removeAt(0);
    _since
      ..reset()
      ..start();
  }

  /// If the second one goes on where the first one was.
  static Change? _together(Change one, Change two) {
    final end = one.from + one.came.length, twoEnd = two.from + two.gone.length;
    if (two.from >= one.from && twoEnd <= end) {
      return (from: one.from, gone: one.gone, came: one.came.replaceRange(two.from - one.from, twoEnd - one.from, two.came));
    }
    // Several letters before the cursor, or behind it.
    if (one.came.isEmpty && two.came.isEmpty && (twoEnd == one.from || two.from == one.from)) {
      return (from: two.from, gone: twoEnd == one.from ? '${two.gone}${one.gone}' : '${one.gone}${two.gone}', came: '');
    }
    return null;
  }

  TextEditingValue? undo(String text) {
    if (_back.isEmpty) return null;
    final done = _back.removeLast();
    final (:from, :gone, :came) = done.change;
    _ahead.add(done);
    _since.stop();
    return TextEditingValue(text: text.replaceRange(from, from + came.length, gone), selection: done.before);
  }

  TextEditingValue? redo(String text) {
    if (_ahead.isEmpty) return null;
    final done = _ahead.removeLast();
    final (:from, :gone, :came) = done.change;
    _back.add(done);
    _since.stop();
    return TextEditingValue(text: text.replaceRange(from, from + gone.length, came), selection: done.after);
  }

  /// Somebody else changed the text. What was typed before stood in another one.
  void forget() {
    _back.clear();
    _ahead.clear();
  }
}
