class CellData {
  int foreground = 0;
  int background = 0;
  int flags = 0;
  int content = 0;
}

abstract final class CellAttr {
  static const bold = 1 << 0;
  static const faint = 1 << 1;
  static const italic = 1 << 2;
  static const underline = 1 << 3;
  static const inverse = 1 << 5;
  static const invisible = 1 << 6;
  static const strikethrough = 1 << 7;
}

abstract final class CellColor {
  static const valueMask = 0xFFFFFF;
  static const typeShift = 25;
  static const typeMask = 3 << typeShift;
  static const normal = 0 << typeShift;
  static const palette = 2 << typeShift;
  static const rgb = 3 << typeShift;
}

abstract final class CellContent {
  static const codepointMask = 0x1fffff;
  static const widthShift = 22;
}

/// Letters with a mark put on them, such as an e and its accent. Each has a number behind the last one of Unicode, so that it fits into a cell.
abstract final class Joined {
  static const _first = 0x110000;
  static final _texts = <String>[];
  static final _numbers = <String, int>{};

  /// The number for [code] with [mark] on it.
  static int of(int code, int mark) {
    final before = textOf(code);
    // Nobody reads more marks than that, and there are only so many numbers.
    if (before.length > 12 || _texts.length >= 0x80000) return code;
    final text = before + String.fromCharCode(mark);
    return _numbers[text] ??= _first + (_texts..add(text)).length - 1;
  }

  static String textOf(int code) => code < _first ? String.fromCharCode(code) : _texts[code - _first];
}
