// The names of the colours of a theme. `themes/` says what each of them is there. The widgets take
// them from here and write none of their own, so that a skin can change all of them.

import 'package:flutter/painting.dart';

class Colours {
  const Colours({
    required this.page,
    required this.panel,
    required this.card,
    required this.edge,
    required this.rowEdge,
    required this.story,
    required this.well,
    required this.gridFine,
    required this.gridStrong,
    required this.text,
    required this.soft,
    required this.wire,
    required this.wireBlue,
    required this.wireTeal,
    required this.wirePurple,
    required this.wirePink,
    required this.wireOrange,
    required this.main,
    required this.target,
    required this.onMain,
    required this.mainHover,
    required this.picked,
    required this.off,
    required this.onOff,
    required this.fieldOff,
    required this.boxEdge,
    required this.knob,
    required this.hint,
    required this.hover,
    required this.tabHover,
    required this.shadow,
    required this.light,
    required this.medium,
    required this.heavy,
    required this.extreme,
    required this.note,
    required this.linkHover,
    required this.wrong,
    required this.command,
    required this.option,
    required this.codeWord,
    required this.codeText,
    required this.codeNumber,
    required this.lineNumber,
    required this.differs,
    required this.lineGone,
    required this.lineNew,
    required this.paper,
    required this.seriesBlue,
    required this.seriesOrange,
    required this.seriesTeal,
    required this.seriesPurple,
    required this.seriesGrey,
    required this.seriesCalm,
    required this.amountLow,
    required this.amountMain,
    required this.amountHigh,
    required this.amountWrongLow,
    required this.amountWrong,
    required this.amountNone,
    required this.amountEnd,
    required this.frame,
    required this.onLight,
    required this.onDark,
    required this.change,
    required this.track,
    required this.tip,
    required this.tag,
    required this.tagEdge,
    required this.title,
    required this.titleEdge,
  });

  final Color page;
  final Color panel;
  final Color card;
  final Color edge;
  /// Between the rows of a table.
  final Color rowEdge;
  /// How a story begins, on the board.
  final Color story;
  final Color well;
  final Color gridFine;
  final Color gridStrong;
  final Color text;
  final Color soft;
  final Color wire;
  /// What somebody can give a wire. No green, yellow or red, because those mean something.
  final Color wireBlue;
  final Color wireTeal;
  final Color wirePurple;
  final Color wirePink;
  final Color wireOrange;
  /// Data, and what is chosen.
  final Color main;
  /// Where the panel goes when it is let go.
  final Color target;
  /// Text on it.
  final Color onMain;
  final Color mainHover;
  /// Behind what is picked in a list or a row of choices.
  final Color picked;
  /// A button that cannot be used now, and its words.
  final Color off;
  final Color onOff;
  /// The same for a field.
  final Color fieldOff;
  /// Around a box to tick, so that it is easy to see while it is empty.
  final Color boxEdge;
  /// What moves in a switch.
  final Color knob;
  /// In an empty field, what belongs there.
  final Color hint;
  /// Under the pointer.
  final Color hover;
  /// The same on the page itself.
  final Color tabHover;
  /// Under what lies above the rest.
  final Color shadow;
  /// These have a meaning, the same on every screen.
  final Color light;
  final Color medium;
  final Color heavy;
  final Color extreme;
  final Color note;
  /// Words that can be pressed, under the pointer.
  final Color linkHover;
  /// A sentence about something wrong. Lighter than its edge, so that small letters are easy to read.
  final Color wrong;
  /// In a line that starts a program: which one, and its options.
  final Color command;
  final Color option;
  /// In the code of a step. Calm ones, because a grade is never meant.
  final Color codeWord;
  final Color codeText;
  final Color codeNumber;
  final Color lineNumber;
  /// A line that only one of two versions has.
  final Color differs;
  /// Two versions below each other: what is only in the older one, and only in the newer one.
  final Color lineGone;
  final Color lineNew;
  /// Behind pages that a step made, which mostly expect white.
  final Color paper;
  /// What a chart draws. Apart from each other for every kind of eye, on a card.
  final Color seriesBlue;
  final Color seriesOrange;
  final Color seriesTeal;
  final Color seriesPurple;
  final Color seriesGrey;
  /// What is there, so calm that what is missing stands out.
  final Color seriesCalm;
  /// An amount in a chart, from little to much, and the same for what is wrong. With six digits,
  /// because the colours between them are worked out.
  final Color amountLow;
  final Color amountMain;
  final Color amountHigh;
  final Color amountWrongLow;
  final Color amountWrong;
  /// The same between less and more than nothing.
  final Color amountNone;
  /// Where the strongest amount goes, if somebody chose the colour.
  final Color amountEnd;
  /// Around what is chosen in a chart.
  final Color frame;
  /// Words on a light and on a dark one of these. With pure black and white, one of the two can be
  /// read on every colour.
  final Color onLight;
  final Color onDark;
  /// Whether a number went up or down. Neither is good or bad.
  final Color change;
  /// What is still missing to a goal.
  final Color track;
  /// Behind the values beside the pointer.
  final Color tip;
  final Color tag;
  final Color tagEdge;
  /// Behind the name of a step beside its tabs, so that nobody takes it for one of them. With
  /// `transparent` it has no edge, or nothing behind it.
  final Color title;
  final Color titleEdge;

  /// Those of wires, by the names that the core has for them.
  Map<String, Color> get wires => {'blue': wireBlue, 'teal': wireTeal, 'purple': wirePurple, 'pink': wirePink, 'orange': wireOrange};

  /// By its name, for data that names one.
  Color? operator [](String name) => switch (name) {
    'page' => page,
    'panel' => panel,
    'card' => card,
    'edge' => edge,
    'rowEdge' => rowEdge,
    'story' => story,
    'well' => well,
    'gridFine' => gridFine,
    'gridStrong' => gridStrong,
    'text' => text,
    'soft' => soft,
    'wire' => wire,
    'wireBlue' => wireBlue,
    'wireTeal' => wireTeal,
    'wirePurple' => wirePurple,
    'wirePink' => wirePink,
    'wireOrange' => wireOrange,
    'main' => main,
    'target' => target,
    'onMain' => onMain,
    'mainHover' => mainHover,
    'picked' => picked,
    'off' => off,
    'onOff' => onOff,
    'fieldOff' => fieldOff,
    'boxEdge' => boxEdge,
    'knob' => knob,
    'hint' => hint,
    'hover' => hover,
    'tabHover' => tabHover,
    'shadow' => shadow,
    'light' => light,
    'medium' => medium,
    'heavy' => heavy,
    'extreme' => extreme,
    'note' => note,
    'linkHover' => linkHover,
    'wrong' => wrong,
    'command' => command,
    'option' => option,
    'codeWord' => codeWord,
    'codeText' => codeText,
    'codeNumber' => codeNumber,
    'lineNumber' => lineNumber,
    'differs' => differs,
    'lineGone' => lineGone,
    'lineNew' => lineNew,
    'paper' => paper,
    'seriesBlue' => seriesBlue,
    'seriesOrange' => seriesOrange,
    'seriesTeal' => seriesTeal,
    'seriesPurple' => seriesPurple,
    'seriesGrey' => seriesGrey,
    'seriesCalm' => seriesCalm,
    'amountLow' => amountLow,
    'amountMain' => amountMain,
    'amountHigh' => amountHigh,
    'amountWrongLow' => amountWrongLow,
    'amountWrong' => amountWrong,
    'amountNone' => amountNone,
    'amountEnd' => amountEnd,
    'frame' => frame,
    'onLight' => onLight,
    'onDark' => onDark,
    'change' => change,
    'track' => track,
    'tip' => tip,
    'tag' => tag,
    'tagEdge' => tagEdge,
    'title' => title,
    'titleEdge' => titleEdge,
    _ => null,
  };
}

/// What programs in the terminal call by these names.
class ShellColours {
  const ShellColours({
    required this.background,
    required this.foreground,
    required this.cursor,
    required this.selectionBackground,
    required this.black,
    required this.red,
    required this.green,
    required this.yellow,
    required this.blue,
    required this.magenta,
    required this.cyan,
    required this.white,
    required this.brightBlack,
    required this.brightRed,
    required this.brightGreen,
    required this.brightYellow,
    required this.brightBlue,
    required this.brightMagenta,
    required this.brightCyan,
    required this.brightWhite,
  });

  final Color background, foreground, cursor, selectionBackground, black, red, green, yellow, blue, magenta, cyan, white, brightBlack, brightRed, brightGreen, brightYellow, brightBlue, brightMagenta, brightCyan, brightWhite;
}

/// What is behind the cards, and what is drawn on it.
class Ground {
  const Ground({required this.back, required this.gridFine, required this.gridStrong, required this.wire, required this.edge});

  final Color back, gridFine, gridStrong, wire, edge;
}

class Theme {
  const Theme({required this.isDark, required this.colours, required this.terminal, required this.canvases});

  final bool isDark;
  final Colours colours;
  final ShellColours terminal;

  /// What one can choose. The first one is there until somebody does.
  final Map<String, Ground> canvases;
}
