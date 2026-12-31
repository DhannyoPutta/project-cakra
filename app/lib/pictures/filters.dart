// What a `<filter>` does, as layers on each other.
//
// The kinds that plots and usual drawings have: shadows, changed colours, and parts that are put
// together. Those that need each point by itself, such as light on a surface, are not here.

import 'dart:math';
import 'dart:ui';

import '../look/path.dart';
import 'colours.dart';
import 'style.dart';
import 'xml.dart';

/// Paints what one step of a filter gives. `cost` is how many layers and pictures it paints, with all that is in it.
typedef Made = ({void Function(Canvas canvas) paint, int cost});

const _toLight = ColorFilter.srgbToLinearGamma(), _fromLight = ColorFilter.linearToSrgbGamma();
const _mostCost = 100, _blurCost = 20;

/// The last step of a filter, or `null` when it has something that is not known here. `source` paints
/// the part itself, `pictureOf` what a `feImage` shows, and `onLayer` is called for each layer, with how much work it is.
Made? filtered(List<Part> steps, Part filter, {
  required void Function(Canvas canvas) source, required Made? Function(Part image) pictureOf, required Rect? region, required void Function(double weight) onLayer,
}) {
  final own = (paint: source, cost: 1), done = <String, Made>{};
  Made? last;

  Made all(List<Made> inside) => (
    paint: (canvas) {
      for (final one in inside) {
        one.paint(canvas);
      }
    },
    cost: inside.fold(0, (sum, one) => sum + one.cost),
  );
  Made layer(List<Made> inside, [Paint? paint, int weight = 1]) => (
    paint: (canvas) {
      onLayer(weight * 0.25);
      canvas.saveLayer(null, paint ?? Paint());
      all(inside).paint(canvas);
      canvas.restore();
    },
    cost: weight + all(inside).cost,
  );
  Made onto(Made below, Made above, BlendMode mode) => layer([below, layer([above], Paint()..blendMode = mode)]);
  Made coloured(Made made, ColorFilter colours) => layer([made], Paint()..colorFilter = colours);
  Made weaker(Made made, double alpha) => alpha == 1 ? made : layer([made], Paint()..color = Color.fromRGBO(0, 0, 0, alpha));
  Made moved(Made made, double x, double y) => (
    paint: (canvas) {
      canvas
        ..save()
        ..translate(x, y);
      made.paint(canvas);
      canvas.restore();
    },
    cost: made.cost,
  );
  Made blurred(Made made, String? text) {
    final numbers = numbersIn(text ?? ''), across = _near(numbers.firstOrNull ?? 0), down = _near(numbers.elementAtOrNull(1) ?? across);
    return across == 0 && down == 0 ? made : layer([made], Paint()..imageFilter = ImageFilter.blur(sigmaX: across, sigmaY: down, tileMode: TileMode.decal), _blurCost);
  }

  Made from(String? name) => switch (name) {
    null || '' => last ?? own,
    'SourceGraphic' => own,
    'SourceAlpha' => coloured(own, _only(0, 0, 0, 1)),
    // What is not there is the step before, as in a browser. No browser knows `BackgroundImage`.
    _ => done[name] ?? last ?? own,
  };

  final known = steps.where((one) => one.name.startsWith('fe')).toList();
  if (filter.values['primitiveUnits'] == 'objectBoundingBox') return null;
  for (final step in known) {
    final values = step.values;
    double number(String name, double other) => lengthOf(values[name]) ?? other;
    Color colour() {
      final alpha = (lengthOf(_said(step, 'flood-opacity'), whole: 1) ?? 1).clamp(0.0, 1.0), read = readColour(_said(step, 'flood-color') ?? '') ?? const Color(0xff000000);
      return read.withValues(alpha: read.a * alpha);
    }

    // Without this, it counts with light, and not with how bright it looks.
    final isPlain = (_said(step, 'color-interpolation-filters') ?? _said(filter, 'color-interpolation-filters')) == 'sRGB';
    final Made? made;
    switch (step.name) {
      case 'feImage':
        made = pictureOf(step);
      case 'feOffset':
        made = moved(from(values['in']), number('dx', 0), number('dy', 0));
      case 'feGaussianBlur':
        made = blurred(from(values['in']), values['stdDeviation']);
      case 'feFlood':
        final own = colour();
        made = region == null ? null : (paint: (canvas) => canvas.drawRect(region, Paint()..color = own), cost: 1);
      case 'feDropShadow':
        final own = colour(), body = from(values['in']);
        final shadow = coloured(blurred(body, values['stdDeviation'] ?? '2'), _only(own.r, own.g, own.b, own.a));
        made = all([moved(shadow, number('dx', 2), number('dy', 2)), body]);
      case 'feMerge':
        made = all([for (final one in step.parts) if (one.name == 'feMergeNode') from(one.values['in'])]);
      case 'feBlend':
        final mode = _said(step, 'mode') ?? 'normal', known = mode == 'normal' ? BlendMode.srcOver : _modes[mode];
        made = known == null ? null : onto(from(values['in2']), from(values['in']), known);
      case 'feComposite':
        final above = from(values['in']), operator = values['operator'] ?? 'over';
        final [k1, k2, k3, k4] = [for (var i = 1; i <= 4; i++) number('k$i', 0)];
        final isSum = operator == 'arithmetic' && k1 == 0 && k4 == 0 && k2 >= 0 && k2 <= 1 && k3 >= 0 && k3 <= 1;
        final below = from(values['in2']);
        made = switch (operator) {
          'over' => all([below, above]),
          'in' => onto(above, below, BlendMode.dstIn),
          'out' => onto(above, below, BlendMode.dstOut),
          'atop' => onto(below, above, BlendMode.srcATop),
          'xor' => onto(below, above, BlendMode.xor),
          'arithmetic' when isSum && isPlain => onto(weaker(below, k3), weaker(above, k2), BlendMode.plus),
          'arithmetic' when isSum => coloured(onto(weaker(coloured(below, _toLight), k3), weaker(coloured(above, _toLight), k2), BlendMode.plus), _fromLight),
          _ => null,
        };
      case 'feColorMatrix' || 'feComponentTransfer':
        final matrix = step.name == 'feColorMatrix' ? _matrixOf(values['type'] ?? 'matrix', numbersIn(values['values'] ?? '')) : _transferOf(step);
        final colours = matrix == null ? null : ColorFilter.matrix(matrix), body = from(values['in']);
        made = colours == null ? null : isPlain || !_isMixed(matrix!) ? coloured(body, colours) : layer([body], Paint()
          ..imageFilter = ImageFilter.compose(outer: _fromLight, inner: ImageFilter.compose(outer: colours, inner: _toLight)));
      default:
        made = null;
    }
    if (made == null || made.cost > _mostCost) return null;
    last = made;
    if (values['result'] case final name?) done[name] = made;
  }
  // One without any step shows nothing.
  return last ?? (paint: (_) {}, cost: 0);
}

const _modes = {
  'multiply': BlendMode.multiply, 'screen': BlendMode.screen, 'overlay': BlendMode.overlay, 'darken': BlendMode.darken, 'lighten': BlendMode.lighten,
  'color-dodge': BlendMode.colorDodge, 'color-burn': BlendMode.colorBurn, 'hard-light': BlendMode.hardLight, 'soft-light': BlendMode.softLight,
  'difference': BlendMode.difference, 'exclusion': BlendMode.exclusion, 'hue': BlendMode.hue, 'saturation': BlendMode.saturation,
  'color': BlendMode.color, 'luminosity': BlendMode.luminosity,
};

/// A wider one takes very long, and shows nothing.
double _near(double blur) => blur.clamp(0, 500);

String? _said(Part part, String name) {
  for (final (key, value) in Rules.valuesIn(part.values['style'] ?? '')) {
    if (key == name) return value;
  }
  return part.values[name];
}

/// One colour everywhere, as strong as the part is there.
ColorFilter _only(double red, double green, double blue, double alpha) =>
    ColorFilter.matrix([0, 0, 0, 0, red * 255, 0, 0, 0, 0, green * 255, 0, 0, 0, 0, blue * 255, 0, 0, 0, alpha, 0]);

/// Whether it makes a colour from another one, so that it matters how colours are counted.
bool _isMixed(List<double> matrix) {
  for (var row = 0; row < 4; row++) {
    for (var column = 0; column < 3; column++) {
      if (matrix[row * 5 + column] != (row == column ? 1 : 0) && matrix[row * 5 + column] != 0) return true;
    }
    final more = matrix[row * 5 + 4];
    if (row < 3 && more != 0 && more != 255) return true;
  }
  return false;
}

/// The last number of each row is what is added, from 0 to 255.
List<double>? _matrixOf(String type, List<double> numbers) {
  final one = numbers.firstOrNull;
  switch (type) {
    case 'matrix':
      if (numbers.isEmpty) return _same;
      if (numbers.length != 20 && !(numbers.length == 25)) return null;
      return [for (var i = 0; i < 20; i++) (i % 5 == 4 ? numbers[i] * 255 : numbers[i]).clamp(-PathNumbers.most, PathNumbers.most)];
    case 'saturate':
      final s = one ?? 1;
      return [
        0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0, 0, 0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0, 0,
        0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0, 0, 0, 0, 0, 1, 0,
      ];
    case 'hueRotate':
      final turn = (one ?? 0) * pi / 180, c = cos(turn), s = sin(turn);
      return [
        0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928, 0, 0,
        0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283, 0, 0,
        0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072, 0, 0, 0, 0, 0, 1, 0,
      ];
    case 'luminanceToAlpha':
      return const [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0.2125, 0.7154, 0.0721, 0, 0];
  }
  return null;
}

const _same = <double>[1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0];

/// Each colour by itself: only times something and plus something.
List<double>? _transferOf(Part step) {
  final matrix = [..._same];
  for (final one in step.parts) {
    final row = const ['feFuncR', 'feFuncG', 'feFuncB', 'feFuncA'].indexOf(one.name), type = one.values['type'] ?? 'identity';
    if (row < 0 || type == 'identity') continue;
    if (type != 'linear') return null;
    matrix[row * 6] = lengthOf(one.values['slope']) ?? 1;
    matrix[row * 5 + 4] = (lengthOf(one.values['intercept']) ?? 0) * 255;
  }
  return matrix;
}
