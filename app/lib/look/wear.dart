// Which theme shows, and what is behind the cards. The user chooses both, and the core keeps it
// (`crates/cli/src/board/look.rs`).

import 'package:flutter/widgets.dart';

import 'colours.dart';
import 'mixing.dart';
import 'theme.dart';
import 'themes/dark.dart';
import 'themes/light.dart';

const themes = {'dark': dark, 'light': light};

class Looks {
  const Looks({required this.theme, required this.canvas, this.size = 100});

  /// `dark`, `light` or `computer`.
  final String theme;

  /// Behind the cards in each theme: one of its `canvases`, or an own colour as `#rrggbb`.
  final Map<String, String> canvas;

  /// How large everything is, in percent.
  final int size;

  Looks copy({String? theme, Map<String, String>? canvas, int? size}) =>
      Looks(theme: theme ?? this.theme, canvas: {...this.canvas, ...?canvas}, size: size ?? this.size);

  /// What changed since `before`, as the core wants it.
  Map<String, Object> since(Looks before) => {
    if (theme != before.theme) 'theme': theme,
    for (final MapEntry(:key, :value) in canvas.entries) if (value != before.canvas[key]) key: value,
    if (size != before.size) 'size': size,
  };
}

final _own = RegExp(r'^#[0-9a-fA-F]{6}$');

/// What the core says. What is missing or not known any more is as at first.
Looks readLooks(Map<String, dynamic> said) {
  String canvasOf(String side) {
    final canvas = said[side] as String? ?? '', all = themes[side]!.canvases;
    return _own.hasMatch(canvas) || all.containsKey(canvas) ? canvas : all.keys.first;
  }

  final theme = said['theme'], size = said['size'];
  return Looks(theme: theme == 'light' || theme == 'computer' ? theme as String : 'dark', canvas: {'dark': canvasOf('dark'), 'light': canvasOf('light')},
    size: size is int ? size : 100);
}

/// The grid and the lines for an own colour, lighter or darker than it, whatever is easier to see.
Ground canvasOn(Color back) {
  final end = _endOn(back);
  Color away(double share) => mix(back, end, share);
  return Ground(back: back, gridFine: away(0.06), gridStrong: away(0.14), edge: away(0.2), wire: _seenOn(back, mix(back, end, 0.3), _line));
}

/// So much contrast needs a line, and so much a word.
const _line = 3.0, _word = 4.5;
const _black = Color(0xff000000), _white = Color(0xffffffff);

Color _endOn(Color under) => contrast(under, _black) > contrast(under, _white) ? _black : _white;

/// This colour, or the one closest to it that is easy to see there.
Color _seenOn(Color under, Color colour, double least) {
  final end = _endOn(under);
  for (var i = 0; i <= 20; i++) {
    final one = mix(colour, end, i / 20);
    if (contrast(one, under) >= least) return one;
  }
  return end;
}

/// What is drawn on the canvas itself, with the words and the lines that are chosen.
class OnCanvas {
  OnCanvas._(this.canvas, Colours colours)
    : soft = _seenOn(canvas.back, colours.soft, _word),
      text = _seenOn(canvas.back, colours.text, _word),
      main = _seenOn(canvas.back, colours.main, _line),
      note = _seenOn(canvas.back, colours.note, _word),
      wires = {for (final MapEntry(:key, :value) in colours.wires.entries) key: _seenOn(canvas.back, value, _line)};

  factory OnCanvas.of(String side, String name) {
    final Theme(:canvases, :colours) = themes[side]!;
    return OnCanvas._(canvases[name] ?? canvasOn(readColour(name)), colours);
  }

  final Ground canvas;
  final Color soft, text, main, note;

  /// What somebody can give a wire, by its name.
  final Map<String, Color> wires;
  Color get back => canvas.back;
  Color get gridFine => canvas.gridFine;
  Color get gridStrong => canvas.gridStrong;
  Color get wire => canvas.wire;
  Color get edge => canvas.edge;
}

/// How the app looks right now: `final look = Look.of(context)`. Whoever asks is built again when it
/// changes. What paints gets one from its widget.
class Look {
  Look(this.looks, {required bool isDarkOutside}) : side = looks.theme != 'computer' ? looks.theme : isDarkOutside ? 'dark' : 'light';

  final Looks looks;
  final String side;
  late final Theme theme = themes[side]!;
  late final OnCanvas canvas = OnCanvas.of(side, looks.canvas[side]!);
  Colours get colours => theme.colours;

  /// A meaning that has a colour: `light`, `medium`, `heavy`, `extreme` or `note`. Else plain words.
  Color tone(String? tone) => switch (tone) {
    'light' => colours.light,
    'medium' => colours.medium,
    'heavy' => colours.heavy,
    'extreme' => colours.extreme,
    'note' => colours.note,
    'soft' => colours.soft,
    _ => colours.text,
  };

  /// The style of some words. Without anything, those of the page.
  TextStyle words({double size = Fonts.size, FontWeight weight = Fonts.plain, Color? colour, bool isCode = false, double? line, FontStyle? slant, TextDecoration? decoration}) => TextStyle(
    fontFamily: isCode ? Fonts.code : Fonts.text, fontFamilyFallback: isCode ? Fonts.otherCode : Fonts.others,
    fontSize: size, height: line == null ? Fonts.height : line / size, fontWeight: weight, color: colour ?? colours.text, fontStyle: slant,
    decoration: decoration ?? TextDecoration.none, leadingDistribution: TextLeadingDistribution.even,
  );

  static Look of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<Wear>()!.look;
}

/// Gives everything below it the look.
class Wear extends InheritedWidget {
  const Wear({super.key, required this.look, required super.child});
  final Look look;

  @override
  bool updateShouldNotify(Wear old) => old.look != look;
}
