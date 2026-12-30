// What a chart is drawn on: the colours of the theme, and how wide words are there. All that a chart
// has to know of where it shows is in here, so that its places can be worked out anywhere, also in
// the core.

import 'dart:math' as math;
import 'dart:ui' show Color;

import '../../look/colours.dart';
import '../../look/mixing.dart';
import '../../look/theme.dart';
import 'figure.dart';

/// Between two words that do not belong together.
const apart = 12.0;

/// About as wide as a letter, where nothing can be measured, as in the tests.
const letter = 6.6;

/// The names of the theme for each colour that somebody can name.
const _named = {
  'blue': 'seriesBlue', 'orange': 'seriesOrange', 'teal': 'seriesTeal', 'purple': 'seriesPurple', 'grey': 'seriesGrey',
  // Not for people to choose.
  'calm': 'seriesCalm',
  'green': 'light', 'yellow': 'note', 'red': 'extreme',
};

/// For a shape: the name that the theme has for it, or its six digits.
String inkOf(Paint paint) => _named[paint] ?? paint;

/// What stands on an amount: its colour, and that of the words on it.
typedef Filled = ({String fill, String ink});

/// Where on the way it is, from 0 to 1, and its colour.
typedef _Stop = (double at, Color colour);

class Paper {
  const Paper(this.colours, {this.wideOf = _guessed});
  final Colours colours;

  /// How wide words are in a chart, in its only size of letters.
  final double Function(String words) wideOf;
  static double _guessed(String words) => words.length * letter;

  double widestOf(Iterable<String> all) => all.fold(0, (wide, words) => math.max(wide, wideOf(words)));

  /// As much of it as there is room for, and at least one letter.
  String cutTo(String words, double room) {
    if (wideOf(words) <= room) return words;
    String cut(int letters) => '${words.substring(0, letters).trimRight()}…';
    var fits = 1, over = words.length;
    while (over - fits > 1) {
      final middle = (fits + over) ~/ 2;
      wideOf(cut(middle)) <= room ? fits = middle : over = middle;
    }
    return cut(math.min(fits, words.length));
  }

  /// A colour of a shape or a word, as it shows.
  Color show(String ink) => colours[ink] ?? readColour(ink);
  Color _read(Paint paint) => show(inkOf(paint));

  static const double _middle = Shapes.amountMain;
  List<_Stop> get _main => [(0, colours.amountLow), (_middle, colours.amountMain), (1, colours.amountHigh)];
  List<_Stop> get _wrong => [(0, colours.amountWrongLow), (1, colours.amountWrong)];

  /// From close to the card, over the colour, to one of the same kind that is far from the card.
  List<_Stop> _rampOf(Paint paint) {
    final own = _read(paint);
    return [(0, mix(colours.card, own, 0.12)), (_middle, own), (1, mix(own, colours.amountEnd, 0.55))];
  }

  /// A colour on the way from one to the other.
  String paintBetween(Paint one, Paint other, double share) => writeColour(mix(_read(one), _read(other), share));

  /// From the card itself to the full colour.
  String strongAs(Paint paint, double share) => paintBetween('card', paint, share);

  /// Behind words of a card, so calm that one still reads them.
  String softOf(Paint paint) => strongAs(paint, 0.27);

  String _inkFor(Color colour) => writeColour(contrast(colour, colours.onLight) > contrast(colour, colours.onDark) ? colours.onLight : colours.onDark);

  /// Words that are easy to read on this colour.
  String inkOn(Paint paint) => _inkFor(_read(paint));

  Filled _along(List<_Stop> stops, double share) {
    final at = share.clamp(0.0, 1.0), found = stops.indexWhere((stop) => stop.$1 >= at), next = math.max(1, found);
    final (from, one) = stops[next - 1];
    final (to, other) = stops[next];
    final colour = mix(one, other, (at - from) / (to - from));
    return (fill: writeColour(colour), ink: _inkFor(colour));
  }

  /// From little to much, `share` from 0 to 1. `tone` is `main` or `wrong`, and `own` a colour that
  /// somebody chose for it.
  Filled amountOf(String tone, double share, [Paint? own]) => _along(own != null ? _rampOf(own) : tone == 'wrong' ? _wrong : _main, share);

  /// The colour of an amount between these two. With a `middle`, what is equally far from it on both
  /// sides is equally strong.
  Filled amountIn(double from, double to, Amounts own, double value) {
    final middle = own.middle;
    if (middle == null) return amountOf('main', to > from ? (value - from) / (to - from) : 1, own.colour);
    final far = _orOne(math.max((to - middle).abs(), (from - middle).abs())), share = (value - middle).abs() / far;
    return value < middle ? _along(_rampOf(own.below ?? 'orange'), share) : _along(_rampOf(own.colour ?? 'blue'), share);
  }

  /// The colour of an amount on this ramp, also if somebody chose others. Without own ones, both sides
  /// of a middle go from grey to the colours for less and for more than nothing.
  Filled amountOn(Ramp ramp, Amounts? own, double value) {
    final middle = ramp.middle;
    if (middle == null || own != null) return amountIn(ramp.from, ramp.to, Amounts({'middle': ?middle, ...?own?.json}), value);
    final far = _orOne(math.max(ramp.to - middle, middle - ramp.from));
    return _along([(0, colours.amountNone), (1, _read(value < middle ? 'orange' : 'blue'))], (value - middle).abs() / far);
  }

  static double _orOne(double value) => value == 0 ? 1 : value;
}
