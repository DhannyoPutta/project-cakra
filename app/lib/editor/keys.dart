import 'package:flutter/services.dart';

typedef Command = ({String name, bool isExtending});

const _shift = 1, _alt = 2, _ctrl = 4, _meta = 8;

Map<(LogicalKeyboardKey, int), String> _commandsFor({required bool isMac}) {
  final mod = isMac ? _meta : _ctrl, word = isMac ? _alt : _ctrl;
  return {
    (LogicalKeyboardKey.arrowLeft, 0): 'left', (LogicalKeyboardKey.arrowRight, 0): 'right', (LogicalKeyboardKey.arrowUp, 0): 'up', (LogicalKeyboardKey.arrowDown, 0): 'down',
    (LogicalKeyboardKey.arrowLeft, word): 'word left', (LogicalKeyboardKey.arrowRight, word): 'word right',
    (LogicalKeyboardKey.pageUp, 0): 'page up', (LogicalKeyboardKey.pageDown, 0): 'page down', (LogicalKeyboardKey.home, 0): 'line start', (LogicalKeyboardKey.end, 0): 'line end',
    (LogicalKeyboardKey.home, mod): 'start', (LogicalKeyboardKey.end, mod): 'end',
    (LogicalKeyboardKey.keyA, mod): 'all', (LogicalKeyboardKey.keyL, isMac ? _ctrl : _alt): 'line',
    (LogicalKeyboardKey.backspace, 0): 'delete left', (LogicalKeyboardKey.backspace, _shift): 'delete left', (LogicalKeyboardKey.delete, 0): 'delete right',
    (LogicalKeyboardKey.backspace, word): 'delete word left', (LogicalKeyboardKey.delete, word): 'delete word right', (LogicalKeyboardKey.keyK, mod | _shift): 'delete lines',
    (LogicalKeyboardKey.enter, 0): 'new line', (LogicalKeyboardKey.enter, _shift): 'new line', (LogicalKeyboardKey.numpadEnter, 0): 'new line', (LogicalKeyboardKey.enter, mod): 'blank line',
    (LogicalKeyboardKey.tab, 0): 'indent', (LogicalKeyboardKey.tab, _shift): 'outdent', (LogicalKeyboardKey.bracketRight, mod): 'indent', (LogicalKeyboardKey.bracketLeft, mod): 'outdent',
    (LogicalKeyboardKey.slash, mod): 'comment', (LogicalKeyboardKey.backslash, mod | _shift): 'bracket',
    (LogicalKeyboardKey.arrowUp, _alt): 'lines up', (LogicalKeyboardKey.arrowDown, _alt): 'lines down',
    (LogicalKeyboardKey.arrowUp, _alt | _shift): 'copy lines up', (LogicalKeyboardKey.arrowDown, _alt | _shift): 'copy lines down',
    (LogicalKeyboardKey.keyZ, mod): 'undo', (LogicalKeyboardKey.keyZ, mod | _shift): 'redo', if (!isMac) (LogicalKeyboardKey.keyY, mod): 'redo',
    (LogicalKeyboardKey.keyC, mod): 'copy', (LogicalKeyboardKey.keyX, mod): 'cut', (LogicalKeyboardKey.keyV, mod): 'paste', (LogicalKeyboardKey.keyV, mod | _shift): 'paste',
    if (!isMac) ...{(LogicalKeyboardKey.insert, _ctrl): 'copy', (LogicalKeyboardKey.delete, _shift): 'cut', (LogicalKeyboardKey.insert, _shift): 'paste'},
    if (isMac) ...{
      (LogicalKeyboardKey.arrowLeft, _meta): 'line start', (LogicalKeyboardKey.arrowRight, _meta): 'line end', (LogicalKeyboardKey.arrowUp, _meta): 'start', (LogicalKeyboardKey.arrowDown, _meta): 'end',
      (LogicalKeyboardKey.backspace, _meta): 'delete to start', (LogicalKeyboardKey.delete, _meta): 'delete to end',
      // What all fields of a Mac know.
      (LogicalKeyboardKey.keyA, _ctrl): 'line start', (LogicalKeyboardKey.keyE, _ctrl): 'line end', (LogicalKeyboardKey.keyB, _ctrl): 'left', (LogicalKeyboardKey.keyF, _ctrl): 'right',
      (LogicalKeyboardKey.keyP, _ctrl): 'up', (LogicalKeyboardKey.keyN, _ctrl): 'down', (LogicalKeyboardKey.keyD, _ctrl): 'delete right', (LogicalKeyboardKey.keyH, _ctrl): 'delete left',
      (LogicalKeyboardKey.keyK, _ctrl): 'delete to end', (LogicalKeyboardKey.keyO, _ctrl): 'split line', (LogicalKeyboardKey.keyT, _ctrl): 'swap letters', (LogicalKeyboardKey.keyV, _ctrl): 'page down',
    },
    (LogicalKeyboardKey.keyS, mod): 'save', (LogicalKeyboardKey.escape, 0): 'escape',
  };
}

final _onMac = _commandsFor(isMac: true), _elsewhere = _commandsFor(isMac: false);

/// With Shift, these choose what they go over.
final _going = {'left', 'right', 'up', 'down', 'word left', 'word right', 'page up', 'page down', 'line start', 'line end', 'start', 'end'};

Command? commandOf(LogicalKeyboardKey key, HardwareKeyboard keys, {required bool isMac}) {
  final held = (keys.isShiftPressed ? _shift : 0) | (keys.isAltPressed ? _alt : 0) | (keys.isControlPressed ? _ctrl : 0) | (keys.isMetaPressed ? _meta : 0);
  final all = isMac ? _onMac : _elsewhere;
  if (all[(key, held)] case final name?) return (name: name, isExtending: false);
  final name = held & _shift == 0 ? null : all[(key, held & ~_shift)];
  return name != null && _going.contains(name) ? (name: name, isExtending: true) : null;
}
