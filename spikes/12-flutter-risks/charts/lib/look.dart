// The dark theme of the board (`crates/cli/page/src/theme.ts` and `themes/dark.ts`).

import 'dart:ui';

import 'package:flutter/foundation.dart';

const page = Color(0xff282828);
const panel = Color(0xff181818);
const card = Color(0xff212121);
const edge = Color(0xff363636);
const rowEdge = Color(0xff262626);
const well = Color(0xff1a1a1a);
const gridFine = Color(0xff222222);
const gridStrong = Color(0xff303030);
const text = Color(0xffd2d2d2);
const soft = Color(0xffa3a3a3);
const wire = Color(0xff6a6a6a);
const mainBlue = Color(0xff3987e5);
const onMain = Color(0xff0c1420);
const off = Color(0xff333333);
const onOff = Color(0xff8a8a8a);
const hover = Color(0xff2a2a2a);
const codeWord = Color(0xff5b9dec);
const codeText = Color(0xff4fae62);
const codeNumber = Color(0xffb98ae0);
const lineNumber = Color(0xff828282);
const wrong = Color(0xfff07a75);

const tones = <String, Color>{
  'light': Color(0xff4fae62),
  'medium': Color(0xff5b9dec),
  'heavy': Color(0xffe8794c),
  'extreme': Color(0xffe75a54),
  'note': Color(0xffe0b93f),
};

/// The letters that the browser takes for `system-ui` and `ui-monospace`.
final isWindows = defaultTargetPlatform == TargetPlatform.windows;
final words = isWindows ? 'Segoe UI' : 'DejaVu Sans';
final code = isWindows ? 'Cascadia Mono' : 'DejaVu Sans Mono';
const otherCode = ['Consolas', 'DejaVu Sans Mono', 'monospace'];
