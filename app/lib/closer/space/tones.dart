// Which colour each point or face has, and how large an atom is.

import 'dart:math';
import 'dart:ui';

import '../../look/colours.dart';
import 'ribbons.dart';
import 'solid.dart';
import 'space_lens.dart';

/// Of parts, chains and shapes. What is wrong is orange, and nothing else is.
List<Color> _seriesOf(Colours colours) => [
  colours.seriesBlue, colours.seriesTeal, colours.seriesPurple, colours.seriesGrey, colours.wirePink,
  Color.lerp(colours.seriesBlue, colours.text, 0.45)!, Color.lerp(colours.seriesTeal, colours.text, 0.45)!, Color.lerp(colours.seriesPurple, colours.text, 0.45)!,
];

Color _brighter(Color one, Color other) => one.computeLuminance() > other.computeLuminance() ? one : other;

Color toneOfGroup(String way, String name, int place, Colours colours) {
  final series = _seriesOf(colours);
  return switch ((way, name)) {
    ('part', 'helix' || 'protein') => colours.seriesBlue,
    ('part', 'sheet') => colours.seriesTeal,
    ('part', 'loop') => colours.seriesGrey,
    ('part', 'ligand') => colours.seriesPurple,
    ('part', 'DNA or RNA') => colours.wirePink,
    ('part', 'water') => colours.seriesCalm,
    ('element', 'C') => colours.seriesGrey,
    ('element', 'N') => colours.seriesBlue,
    ('element', 'O') => colours.wirePink,
    ('element', 'H') => Color.lerp(colours.seriesGrey, _brighter(colours.card, colours.text), 0.65)!,
    ('element', 'S') => colours.seriesTeal,
    ('element', 'P') => colours.seriesPurple,
    ('element', _) => series[5 + place % 3],
    _ => series[place % series.length],
  };
}

/// Less than this, and nobody should count on where it is.
const sureEnough = 70.0;

/// From the lowest to the highest, for heights and for how much an atom moves.
Color toneOfShare(double share, Colours colours) {
  final at = share.clamp(0.0, 1.0);
  // The weakest one would not be seen on the ground.
  final low = Color.lerp(colours.amountLow, colours.amountMain, 0.45)!;
  return at < 0.5 ? Color.lerp(low, colours.amountMain, 2 * at)! : Color.lerp(colours.amountMain, colours.amountHigh, 2 * at - 1)!;
}

Color toneOfMeasure(SpaceLens lens, double measure, Colours colours) {
  if (!lens.sum!.isGuessed) return toneOfShare(measure / lens.mostMeasure, colours);
  return measure < sureEnough ? colours.seriesOrange : toneOfShare((measure - sureEnough) / (100 - sureEnough), colours);
}

class Tones {
  Tones(this.lens, this.solid, this.colours) : sum = lens.sum! {
    _way = sum.by.indexWhere((one) => one.name == lens.tonesBy);
    if (_way >= 0) {
      _of = solid.by[_way];
      _groups = [for (final (place, one) in sum.by[_way].groups.indexed) toneOfGroup(lens.tonesBy, one.name, place, colours).toARGB32()];
    }
    _elements = [for (final one in sum.by) if (one.name == 'element') for (final group in one.groups) _wides[group.name] ?? 1.7];
    _elementOf = sum.by.indexWhere((one) => one.name == 'element');
    _partOf = sum.by.indexWhere((one) => one.name == 'part');
    _one = colours.seriesBlue.toARGB32();
  }

  final SpaceLens lens;
  final Solid solid;
  final Sum sum;
  final Colours colours;
  List<int>? _of;
  List<int> _groups = const [];
  late final List<double> _elements;
  late final int _way, _elementOf, _partOf, _one;

  /// From the middle of an atom to where others begin, in Å.
  static const _wides = {'H': 1.1, 'C': 1.7, 'N': 1.55, 'O': 1.52, 'F': 1.47, 'P': 1.8, 'S': 1.8, 'Cl': 1.75, 'Br': 1.85, 'I': 1.98};
  double wide(int point) => _elementOf < 0 ? 1.7 : _elements[solid.by[_elementOf][point]];

  String? _partNameOf(int point) => _partOf < 0 ? null : sum.by[_partOf].groups[solid.by[_partOf][point]].name;

  bool isOfChain(int point) => !const ['ligand', 'water', null].contains(_partNameOf(point));
  late final List<int> _elementTones = _elementOf < 0 ? const [] : [for (final (place, one) in sum.by[_elementOf].groups.indexed) toneOfGroup('element', one.name, place, colours).toARGB32()];
  int ofElement(int point) => _elementTones[solid.by[_elementOf][point]];
  bool isWater(int point) => _partNameOf(point) == 'water';

  /// What the piece of a chain looks like to which a part belongs.
  Fold foldOf(Path path, int part) => _partOf < 0 ? Fold.loop : switch (sum.by[_partOf].groups[path.by[_partOf][part]].name) {
    'helix' => Fold.helix, 'sheet' => Fold.sheet, 'DNA or RNA' => Fold.base, _ => Fold.loop,
  };

  int ofPart(Path path, int part) {
    if (_way >= 0) return _groups[path.by[_way][part]];
    return lens.tonesBy == 'measure' ? toneOfMeasure(lens, path.measures[part], colours).toARGB32() : _one;
  }

  static const _stepsOf = 64;
  late final List<int> _shares = [for (var i = 0; i <= _stepsOf; i++) toneOfShare(i / _stepsOf, colours).toARGB32()];

  /// Up is where a room or a print is highest.
  late final int _axis = lens.turning.up ?? 2;
  late final double _low = (sum.low - sum.origin).on(_axis), _long = max(1e-30, sum.size.on(_axis));
  int _height(double at) => _shares[((at - _low) / _long * _stepsOf).round().clamp(0, _stepsOf)];

  int ofPoint(int point) {
    if (_of case final of? when !solid.hasFaces) return _groups[of[point]];
    return switch (lens.tonesBy) {
      'colours' when solid.colours.isNotEmpty => 0xff000000 | solid.colours[3 * point] << 16 | solid.colours[3 * point + 1] << 8 | solid.colours[3 * point + 2],
      'height' => _height(solid.points[3 * point + _axis]),
      'measure' when solid.measures.isNotEmpty => toneOfMeasure(lens, solid.measures[point], colours).toARGB32(),
      _ => _one,
    };
  }

  int ofFace(int face) {
    if (_of case final of?) return _groups[of[face]];
    final a = solid.faces[3 * face], b = solid.faces[3 * face + 1], c = solid.faces[3 * face + 2];
    if (lens.tonesBy == 'height') return _height((solid.points[3 * a + _axis] + solid.points[3 * b + _axis] + solid.points[3 * c + _axis]) / 3);
    if (lens.tonesBy != 'colours') return _one;
    final (one, other, last) = (ofPoint(a), ofPoint(b), ofPoint(c));
    int part(int shift) => ((one >> shift & 255) + (other >> shift & 255) + (last >> shift & 255)) ~/ 3 << shift;
    return 0xff000000 | part(16) | part(8) | part(0);
  }
}
