// Works with colours.

import 'dart:math';
import 'dart:ui';

/// From `#rrggbb`.
Color readColour(String hex) => Color(0xff000000 | int.parse(hex.substring(1), radix: 16));

/// As `#rrggbb`.
String writeColour(Color colour) => '#${(colour.toARGB32() & 0xffffff).toRadixString(16).padLeft(6, '0')}';

List<int> _parts(Color colour) => [for (final part in [colour.r, colour.g, colour.b]) (part * 255).round()];

Color mix(Color one, Color other, double share) {
  final from = _parts(one), to = _parts(other);
  // As JavaScript rounds, where a half goes up.
  int part(int i) => (from[i] + (to[i] - from[i]) * share + 0.5).floor();
  return Color.fromARGB(255, part(0), part(1), part(2));
}

/// How well one can be read on the other, from 1 to 21.
double contrast(Color one, Color other) {
  final a = _brightness(one), b = _brightness(other);
  return (max(a, b) + 0.05) / (min(a, b) + 0.05);
}

/// How bright a colour is to the eye, from 0 to 1.
double _brightness(Color colour) {
  final [red, green, blue] = [
    for (final part in _parts(colour)) part / 255 <= 0.03928 ? part / 255 / 12.92 : pow((part / 255 + 0.055) / 1.055, 2.4).toDouble(),
  ];
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}
