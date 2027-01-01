// Every font, size, shape and icon of the app. The colours are in `colours.dart` and `themes/`.
// The widgets take them from here and write none of their own.

import 'package:flutter/painting.dart';

/// Sizes of letters, in logical pixels.
abstract final class Fonts {
  /// Ships with the app, so that all systems show the same.
  static const text = 'Selawik', code = 'Cascadia Mono';

  /// For signs that those do not have, such as Chinese or an emoji.
  static const others = ['Segoe UI', 'Noto Sans', 'Cascadia Mono', 'Segoe UI Emoji', 'Noto Sans CJK SC', 'Noto Color Emoji', 'DejaVu Sans'];
  static const otherCode = ['Consolas', 'Menlo', 'DejaVu Sans Mono', ...others];

  static const size = 14.0, name = 13.5, point = 12.5, small = 12.5;

  /// What explains, and what is on buttons.
  static const calm = 13.0;
  static const look = 16.0, title = 15.0;

  /// The largest one in a story.
  static const heading = 17.0;
  static const tag = 12.5;

  /// From one line to the next, for calm and for small words.
  static const line = 20.0, lineSmall = 18.0;

  /// The same as a share of the size, for all other words.
  static const height = 1.45;
  static const strong = FontWeight.w600, medium = FontWeight.w500, plain = FontWeight.w400;
}

/// The room between things. There are no others.
abstract final class Gaps {
  static const xs = 4.0, s = 8.0, m = 12.0, l = 16.0, xl = 24.0, xxl = 32.0;
}

/// How high things are that stand in a row.
abstract final class Heights {
  /// Buttons and fields, and the same in tight rows.
  static const row = 30.0, low = 24.0;

  /// One line of a list or menu.
  static const item = 28.0;

  /// A name with its tabs.
  static const bar = 38.0;
}

abstract final class Shapes {
  static const round = 6.0, roundPanel = 8.0, roundWell = 3.0;

  /// The bars of a chart, and a line that fills up.
  static const roundBar = 2.0, roundTrack = 4.0;
  static const line = 1.0, lineChosen = 2.0, lineWire = 2.0;

  /// One that was clicked, and a coloured one at the chosen card, which does not get the colour of
  /// what is chosen.
  static const lineWirePicked = 3.5, lineWireOwn = 3.0;

  /// How strong the others are while a card is chosen.
  static const calmWire = 0.2;

  /// Around a word on a wire.
  static const lineRim = 5.0;
  static const lineSign = 1.3;

  /// In the line of a value on a card. As thin as a sign of 16 that is 11 wide.
  static const lineSignSmall = 0.89;
  static const focus = 2.0;
  static const dash = [5.0, 4.0];

  /// A line that marks one place in a chart, such as the middle.
  static const lineRule = 1.3;
  static const dashRule = [4.0, 3.0];

  /// The same for a thick line.
  static const dashLong = [7.0, 4.0];

  /// How far the main one of the colours for amounts is on the way from the weakest to the strongest.
  static const amountMain = 0.6;

  /// From the box of a box plot to the last number near it.
  static const lineWhisker = 1.5;

  /// The line of weights, and the mark of a step on it.
  static const lineScale = 2.0, mark = 9.0, lineMark = 2.0;

  /// In the small picture of a part, which is 90 wide.
  static const linePicture = 1.4;
  static const lineSeries = 1.8, point = 5.0;

  /// In a very small chart.
  static const pointSmall = 3.8;
  static const roundButton = 6.0, roundTag = 3.0;

  /// One line of a list or menu, within its panel.
  static const roundItem = 4.0;
  static const roundSwitch = 9.0;

  /// On the left of a message, in the colour that says what kind it is.
  static const lineMessage = 3.0;
}

/// In the middle of a wire, pointing where the data goes.
const arrow = (length: 6.0, width: 10.0);

/// How large the few words on a card are while the board is far away, on the board itself. A name
/// that is too long gets smaller first, and is cut only if it does not fit as `least` either.
const simple = (name: 38.0, title: 32.0, word: 28.0, least: 24.0);

/// Drawn in a square of 14, only with relative letters, because a card puts the start in front.
/// `solid` is filled, `line` is cut out of it.
const icons = {
  'table': (solid: 'm1.5 2h11v10h-11z', line: 'm1.5 6h11m-7 0v6'),
  'value': (solid: 'm2.6 7a4.4 4.4 0 1 0 8.8 0a4.4 4.4 0 1 0-8.8 0z', line: ''),
  'file': (solid: 'm2.6 1.3h5.7l3.1 3.1v8.3h-8.8z', line: ''),
};

/// On buttons, as lines in a square of 16.
abstract final class Signs {
  /// Starts something. A little to the right, where a triangle looks as if it were in the middle.
  static const play = 'm5 3.4v9.2l7.2-4.6z';
  static const toLeft = 'm3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm3 0v11';
  static const toTop = 'm3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm-1.5 4h13';
  /// Three dots.
  static const more = 'm2.8 8a.7 .7 0 1 0 1.4 0a.7 .7 0 1 0-1.4 0zm4.5 0a.7 .7 0 1 0 1.4 0a.7 .7 0 1 0-1.4 0zm4.5 0a.7 .7 0 1 0 1.4 0a.7 .7 0 1 0-1.4 0z';
  static const toRight = 'm3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm7 0v11';
  static const toBottom = 'm3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm-1.5 7h13';
  static const close = 'm4.5 4.5l7 7m0-7l-7 7';
  static const add = 'm8 3v10m-5-5h10';
  static const folder = 'M2.5 4.5q0-1 1-1h3l1.5 1.8h4.5q1 0 1 1v5.2q0 1-1 1h-9q-1 0-1-1z';
  /// A table, for data of any kind.
  static const data = 'M3 3.5h10v9h-10zM3 6.5h10M7 6.5v6';
  /// For the window.
  static const minimize = 'm3.5 8.5h9';
  static const maximize = 'm4.5 3.5h7q1 0 1 1v7q0 1-1 1h-7q-1 0-1-1v-7q0-1 1-1z';
  /// Two of them, because it goes back to its place among others.
  static const unmaximize = 'm4.5 5.5h5q1 0 1 1v5q0 1-1 1h-5q-1 0-1-1v-5q0-1 1-1zm1.5-2h5.5q1 0 1 1v5.5';
  static const closeWindow = 'm4 4l8 8m0-8l-8 8';
  /// Light and dark, for how the board looks.
  static const looks = 'm2 8a6 6 0 1 0 12 0a6 6 0 1 0-12 0zm6-6v12m2-11.6v11.2m2-9.7v8.2';
  /// A gear.
  static const settings = 'M3.3 8a4.7 4.7 0 1 0 9.4 0a4.7 4.7 0 1 0-9.4 0zM6.2 8a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0-3.6 0zM12.70 8.00L14.40 8.00M11.32 11.32L12.53 12.53M8.00 12.70L8.00 14.40M4.68 11.32L3.47 12.53M3.30 8.00L1.60 8.00M4.68 4.68L3.47 3.47M8.00 3.30L8.00 1.60M11.32 4.68L12.53 3.47';
  /// For what is kept for good.
  static const star = 'm8 1.8l1.9 3.9l4.3 .6l-3.1 3l.7 4.3l-3.8 -2l-3.8 2l.7 -4.3l-3.1 -3l4.3 -.6z';
  /// To fold an area, or to open it: where it stands in the window.
  static const _frame = 'm3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5z';
  static const sides = {
    'left': (line: _frame, solid: 'm3.6 4.6h2.6v6.8h-2.6z'), 'right': (line: _frame, solid: 'm9.8 4.6h2.6v6.8h-2.6z'),
    'top': (line: _frame, solid: 'm3.6 4.6h8.8v2.6h-8.8z'), 'bottom': (line: _frame, solid: 'm3.6 8.8h8.8v2.6h-8.8z'),
  };
  static const hide = 'm3.5 6l4.5 4.5l4.5-4.5';
  static const show = 'm3.5 10l4.5-4.5l4.5 4.5';
  /// What opens with a click.
  static const forward = 'm6 3.5l4.5 4.5l-4.5 4.5';
  static const back = 'm10 3.5l-4.5 4.5l4.5 4.5';
  /// Beside a number.
  static const less = 'm12 2.5v11l-9-5.5z';
  static const greater = 'm4 2.5v11l9-5.5z';
  /// Two arrows that pull a corner open.
  static const closer = 'M9.5 2.5h4v4m0-4l-5 5M6.5 13.5h-4v-4m0 4l5-5';
  /// Two arrows away from a line, and towards it: higher and lower waves.
  static const taller = 'M8 7v-5m-2.5 2.5l2.5-2.5l2.5 2.5M8 9v5m-2.5-2.5l2.5 2.5l2.5-2.5';
  static const flatter = 'M8 1.5v4.5m-2.5-2.5l2.5 2.5l2.5-2.5M8 14.5v-4.5m-2.5 2.5l2.5-2.5l2.5 2.5M3 8h10';
  static const search = 'm2.5 7a4.5 4.5 0 1 0 9 0a4.5 4.5 0 1 0-9 0zm8 3.5l3.5 3.5';
  static const tick = 'm3 8.5l3.4 3.4l6.6-7.6';
  /// Some of several are ticked.
  static const some = 'm3.5 8h9';
  /// Two sheets, and an arrow into a tray.
  static const copy = 'M6.5 5.5h6q1 0 1 1v6q0 1-1 1h-6q-1 0-1-1v-6q0-1 1-1zM3.5 10.5q-1 0-1-1v-6q0-1 1-1h6q1 0 1 1';
  static const download = 'M8 2.5v7.5m-3-3l3 3l3-3M2.8 11.5v1.2q0 1 1 1h8.4q1 0 1-1v-1.2';
  /// Beside the name of a column.
  static const filter = 'm2 3h12l-4.7 5.6v4.6l-2.6-1.4v-3.2z';
}
