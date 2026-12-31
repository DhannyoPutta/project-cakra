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

/// How far around its place something is needed, because a blur of it comes back in.
typedef Around = ({double across, double down});

/// Paints what one step of a filter gives. `cost` is how many layers and pictures it paints, with all that is in it,
/// and never nothing. `deep` is how many of the layers are in each other.
typedef Made = ({void Function(Canvas canvas, Around around) paint, int cost, int deep});

const _toLight = ColorFilter.srgbToLinearGamma(), _fromLight = ColorFilter.linearToSrgbGamma();
const _mostCost = 100, _blurCost = 20, mostSteps = 100;

/// How much more work these are than to paint the same place once, as measured without a graphics card.
const _plain = 1.0, _colours = 4.0, _light = 12.0;

/// The last step of a filter, or `null` when it has something that is not known here. `source` paints
/// the part itself, `widest` is the widest blur that shows anything, `pictureOf` what a `feImage` shows,
/// and `said` what a part has by itself or by the rules. `onLayer` is called for each layer, with how
/// much work it is, and `onStep` for each step that is painted.
Made? filtered(List<Part> known, Part filter, {
  required double widest, required Made source, required Made? Function(Part image) pictureOf, required Rect? region, required Map<String, String> Function(Part) said,
  required void Function(double weight, Around around) onLayer, required void Function() onStep,
}) {
  if (known.length > mostSteps || filter.values['primitiveUnits'] == 'objectBoundingBox') return null;
  final done = <String, Made>{};
  Made? last;

  Made all(List<Made> inside) => (
    paint: (canvas, around) {
      onStep();
      for (final one in inside) {
        one.paint(canvas, around);
      }
    },
    cost: max(1, inside.fold(0, (sum, one) => sum + one.cost)), deep: inside.fold(0, (most, one) => max(most, one.deep)),
  );
  Made layer(List<Made> inside, {Paint? paint, double work = _plain, int cost = 1, Around blur = (across: 0, down: 0)}) {
    final body = all(inside);
    return (
      paint: (canvas, around) {
        final own = (across: around.across + blur.across, down: around.down + blur.down);
        onLayer(work, own);
        canvas.saveLayer(null, paint ?? Paint());
        body.paint(canvas, own);
        canvas.restore();
      },
      cost: cost + body.cost, deep: body.deep + 1,
    );
  }
  Made onto(Made below, Made above, BlendMode mode) => layer([below, layer([above], paint: Paint()..blendMode = mode)]);
  Made coloured(Made made, ColorFilter colours) => layer([made], paint: Paint()..colorFilter = colours, work: _colours);
  Made weaker(Made made, double alpha) => alpha == 1 ? made : layer([made], paint: Paint()..color = Color.fromRGBO(0, 0, 0, alpha));
  Made moved(Made made, double x, double y) => (
    paint: (canvas, around) {
      onStep();
      canvas
        ..save()
        ..translate(x, y);
      made.paint(canvas, around);
      canvas.restore();
    },
    cost: made.cost, deep: made.deep,
  );
  Made blurred(Made made, String? text) {
    final numbers = numbersIn(text ?? ''), across = (numbers.firstOrNull ?? 0).clamp(0.0, widest), down = (numbers.elementAtOrNull(1) ?? across).clamp(0.0, widest);
    // Three times as far, there is nothing left of it.
    // A narrow one is done point by point. One in a single direction has no short way.
    final near = max(across, down) * 250 / widest, work = near < 1 ? 50.0 : min(across, down) == 0 ? 40.0 : 20.0;
    return across == 0 && down == 0 ? made : layer(
      [made], paint: Paint()..imageFilter = ImageFilter.blur(sigmaX: across, sigmaY: down, tileMode: TileMode.decal), work: work, cost: _blurCost,
      blur: (across: 3 * across, down: 3 * down),
    );
  }

  Made from(String? name) => switch (name) {
    null || '' => last ?? source,
    'SourceGraphic' => source,
    'SourceAlpha' => coloured(source, _only(0, 0, 0, 1)),
    // What is not there is the step before, as in a browser. No browser knows `BackgroundImage`.
    _ => done[name] ?? last ?? source,
  };

  final light = said(filter)['color-interpolation-filters'];
  for (final step in known) {
    final values = step.values, own = said(step);
    double number(String name, double other) => lengthOf(values[name]) ?? other;
    Color colour() {
      final alpha = (lengthOf(own['flood-opacity'], whole: 1) ?? 1).clamp(0.0, 1.0), read = readColour(own['flood-color'] ?? '') ?? const Color(0xff000000);
      return read.withValues(alpha: read.a * alpha);
    }

    // Without this, it counts with light, and not with how bright it looks.
    final isPlain = (own['color-interpolation-filters'] ?? light) == 'sRGB';
    final Made? made;
    switch (step.name) {
      case 'feImage':
        made = pictureOf(step);
      case 'feOffset':
        made = moved(from(values['in']), number('dx', 0), number('dy', 0));
      case 'feGaussianBlur':
        made = blurred(from(values['in']), values['stdDeviation']);
      case 'feFlood':
        final paint = Paint()..color = colour();
        made = region == null ? null : (cost: 1, deep: 0, paint: (canvas, around) {
          onStep();
          onLayer(1, around);
          canvas.drawRect(region, paint);
        });
      case 'feDropShadow':
        final flood = colour(), body = from(values['in']);
        final shadow = coloured(blurred(body, values['stdDeviation'] ?? '2'), _only(flood.r, flood.g, flood.b, flood.a));
        made = all([moved(shadow, number('dx', 2), number('dy', 2)), body]);
      case 'feMerge':
        made = all([for (final one in step.parts) if (one.name == 'feMergeNode') from(one.values['in'])]);
      case 'feBlend':
        final mode = values['mode'] ?? 'normal', known = mode == 'normal' ? BlendMode.srcOver : _modes[mode];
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
        made = colours == null ? null : isPlain || !_isMixed(matrix!) ? coloured(body, colours) : layer([body], work: _light, paint: Paint()
          ..imageFilter = ImageFilter.compose(outer: _fromLight, inner: ImageFilter.compose(outer: colours, inner: _toLight)));
      default:
        made = null;
    }
    if (made == null || made.cost > _mostCost) return null;
    last = made;
    if (values['result'] case final name?) done[name] = made;
  }
  // One without any step shows nothing.
  return last ?? all(const []);
}

/// How far from what is there a filter can paint something, or `null` when it paints where nothing is.
Around? reachOf(List<Part> steps) {
  var across = 0.0, down = 0.0;
  for (final step in steps) {
    final values = step.values;
    double number(String name, double other) => (lengthOf(values[name]) ?? other).abs();
    switch (step.name) {
      case 'feFlood' || 'feImage':
        return null;
      case 'feColorMatrix' when (_matrixOf(values['type'] ?? 'matrix', numbersIn(values['values'] ?? ''))?.last ?? 0) > 0:
      case 'feComponentTransfer' when (_transferOf(step)?.last ?? 0) > 0:
        return null;
      case 'feOffset':
        across += number('dx', 0);
        down += number('dy', 0);
    }
    if (step.name == 'feDropShadow') {
      across += number('dx', 2);
      down += number('dy', 2);
    }
    if (step.name == 'feDropShadow' || step.name == 'feGaussianBlur') {
      final numbers = numbersIn(values['stdDeviation'] ?? '2');
      across += 3 * (numbers.firstOrNull ?? 0).abs();
      down += 3 * (numbers.elementAtOrNull(1) ?? numbers.firstOrNull ?? 0).abs();
    }
  }
  return (across: across, down: down);
}

const _modes = {
  'multiply': BlendMode.multiply, 'screen': BlendMode.screen, 'overlay': BlendMode.overlay, 'darken': BlendMode.darken, 'lighten': BlendMode.lighten,
  'color-dodge': BlendMode.colorDodge, 'color-burn': BlendMode.colorBurn, 'hard-light': BlendMode.hardLight, 'soft-light': BlendMode.softLight,
  'difference': BlendMode.difference, 'exclusion': BlendMode.exclusion, 'hue': BlendMode.hue, 'saturation': BlendMode.saturation,
  'color': BlendMode.color, 'luminosity': BlendMode.luminosity,
};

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
