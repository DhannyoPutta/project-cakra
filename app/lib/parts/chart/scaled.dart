// A chart between two scales: one from left to right, and one with numbers that goes up.

import 'dart:collection';
import 'dart:math' as math;
import 'dart:typed_data';

import 'arrows.dart';
import 'axes.dart';
import 'boxes.dart';
import 'bubbles.dart';
import 'closer.dart';
import 'figure.dart';
import 'format.dart';
import 'hexagons.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

/// For the numbers on the right, and the words below.
const _right = 38.0, _below = 22.0, _top = 10.0;

/// The same with the name of a line above everything.
const _topNamed = 24.0;

/// From one row of names above to the next.
const _lower = 16.0;

/// With its value on it.
const _widestSaying = 34.0;

/// Between the words below and the name of that axis.
const _line = 18.0;

/// Of an axis, in letters, to have room beside the chart.
const _longestName = 12;

/// A line with dashes that is one of the data, and not only a help.
const _ownDashes = 1.8;

/// Outside of every chart.
const _far = 1e6;
const day = 86400000.0;

/// Bars below this width share pixels with those beside them, also on a canvas that is far away.
const _thin = 6.0;

/// One beside others above the same word.
const _crowded = 3.6;

/// Of more points, single ones cannot be told apart, and they are drawn at once.
const mostDots = 1000;
const _nothingBetween = Empty('There is nothing between these two ends.');

/// One bar of a series, and the ends of it as numbers.
typedef _Bar = ({double at, double from, double to});

/// A mark with points. Those of an area have a lower and an upper edge.
class _Layer {
  _Layer(this.mark) : series = mark.series, points = mark.points, is_ = mark.is_;
  final Mark mark;
  final String is_;
  final int series;
  final List<Point> points;
  late final List<Band> bands = bandsIn(mark);
  late final List<List<Said>>? said = mark.said;
  late final List<double>? rows = mark.json['rows'] == null ? null : numbersIn(mark.json['rows']);
  late final List<String?>? names = (mark.json['names'] as List?)?.cast();
  late final List<Point>? homes = mark.json['homes'] == null ? null : pointsIn(mark.json['homes']);
  bool get isArea => is_ == 'area';

  /// All values at a point.
  List<double?> valuesOf(int i) => isArea ? [bands[i].$2, bands[i].$3] : [points[i].$2];
}

List<Band> bandsIn(Mark mark) => [
  for (final one in mark.json['points'] as List)
    if (one case [final num at, final num? low, final num? high]) (at.toDouble(), low?.toDouble(), high?.toDouble()),
];

Drawing scaledOf(Chart chart, Paper paper, double width, double usual) {
  final across = chart.across, up = chart.up, series = chart.series, marks = chart.marks, finish = chart.finish;
  List<Mark> all(String is_) => [for (final mark in marks) if (mark.is_ == is_) mark];
  final height = usual + (finish.height == null && all('arrows').isNotEmpty ? taller : 0);
  final (endFrom, endTo) = across.isWords ? (null, null) : (across.from, across.to);
  bool isIn(double at) => at >= (endFrom ?? double.negativeInfinity) && at <= (endTo ?? double.infinity);
  final layers = [for (final mark in marks) if (const {'line', 'bars', 'dots', 'area'}.contains(mark.is_)) _Layer(mark)];
  final binMarks = all('bins'), bins = [for (final mark in binMarks) ...mark.items('bins')];
  final boxMarks = all('boxes'), boxes = [for (final mark in boxMarks) ...mark.items('boxes')];
  final rules = all('rule'), zones = all('zone'), notes = all('note'), corners = all('corner');
  final bars = [for (final layer in layers) if (layer.is_ == 'bars') layer];
  // These have a size, and all of it has to be inside.
  final circles = circlesOf(all('bubbles')), hives = all('hexagons');
  final arrowMarks = all('arrows'), arrows = [for (final mark in arrowMarks) ...mark.items('arrows')];
  final sized = [
    for (final one in circles) (one.at, one.value),
    for (final one in [...arrows, for (final mark in hives) ...mark.items('hexagons')]) (one.at, one.value),
  ];
  final filled = [for (final layer in layers) if (layer.is_ == 'line' && layer.mark.flag('is_filled')) layer];
  final stand = bars.isNotEmpty || filled.isNotEmpty ? chart.bars : 'beside', isBeside = stand == 'beside';

  /// What stands on each other, and what begins at nothing.
  final standers = bars.isNotEmpty || isBeside ? bars : filled;
  final standing = _standingOf(standers, stand);
  final values = [
    for (final layer in layers)
      if (!standers.contains(layer))
        for (final (i, (at, _)) in layer.points.indexed)
          if (isIn(at)) ...layer.valuesOf(i).nonNulls,
    for (final own in standing) for (final (at: _, :from, :to) in own) ...[from, to],
    for (final bin in bins) bin.value,
    for (final (at, value) in sized) if (isIn(at)) value,
    for (final one in boxes) ...[one.number('low'), one.number('high'), ...numbersIn(one.json['far'])],
  ];
  // Somebody can have chosen a part without anything in it.
  if (values.isEmpty) return (endFrom ?? endTo) == null ? nothing : _nothingBetween;
  // A bar says how much by how long it is, so it begins at nothing.
  final hasBars = bins.isNotEmpty || bars.isNotEmpty;
  if (hasBars || filled.isNotEmpty) values.add(0);
  final lowest = least(values), highest = most(values);
  // So near to nothing that one expects to see it.
  if (boxes.isNotEmpty && lowest > 0 && lowest < highest / 3) values.add(0);
  values.addAll([
    for (final rule in rules) if (!rule.isUpright) rule.at,
    for (final zone in zones) if (!zone.isUpright) ...[?zone.from, ?zone.to],
    for (final note in notes) note.up,
  ]);
  final isShare = stand == 'shares', percent = chart.percent;
  final (:ticks, words: plainWords, from: lowEnd, to: highEnd) = upOf(up, values, isShare: isShare, hasBars: hasBars, isPercent: isShare || percent != null);
  final words = percent != null && up.format == null ? [for (final word in plainWords) '$word%'] : plainWords;
  // A short name stands between the numbers, and a long one above them.
  final upName = up.name, isShort = upName != null && upName.length <= _longestName;
  final right = width - math.max(_right, paper.widestOf([...words, if (isShort && up.isNamed) upName]) + 8);
  final hasNameAbove = upName != null && !isShort, hasRulesAbove = rules.any((rule) => rule.isUpright && rule.name != '');

  /// The names of the lines stand below that of the axis, or they would cover each other.
  final lower = hasNameAbove && hasRulesAbove ? _lower : 0.0;
  final top = (hasNameAbove || hasRulesAbove || notes.isNotEmpty ? _topNamed : _top) + lower;
  final bottom = height - _below - (across.isNamed ? _line : 0);
  Scale place(double from, double to) => placed(up.isNumber && up.isLog, lowEnd, highEnd, from, to);
  final plainly = place(bottom, top);
  final isCut = [across, up].any((axis) => !axis.isWords && (axis.from ?? axis.to) != null);
  final size = sizeOf([for (final one in arrows) if (isIn(one.at)) one], right, bottom - top);

  /// So much room has an arrow at the edge, whichever way it goes.
  final half = arrows.isNotEmpty ? size.high / 2 : 0.0;
  final spans = isCut ? const <(double, double)>[] : [
    for (final one in arrows) (plainly(one.value) + half, plainly(one.value) - half),
    for (final one in circles) (plainly(one.value) + one.r, plainly(one.value) - one.r),
    for (final mark in hives)
      for (final one in mark.items('hexagons'))
        if (heightOf(one, mark.number('high')) case (final low, final high)) (plainly(low), plainly(high)),
  ];
  final yOf = place(least([bottom, for (final (low, _) in spans) 2 * bottom - low]), most([top, for (final (_, high) in spans) 2 * top - high]));

  /// What has an area ends where the chart ends.
  double yIn(double value) => math.max(top, math.min(bottom, yOf(value)));
  final format = finish.format ?? up.format, written = _writtenIn(format, isPercent: percent != null, isShare: isShare);

  /// What else belongs to a place, such as a score. It is never a percentage of the axis.
  final asNumber = _writtenIn(format);

  /// Of a share, which is written in percent itself.
  final amount = isShare ? numberWords : written;

  final ats = {
    for (final layer in layers) for (final (at, _) in layer.points) at,
    for (final one in boxes) one.at,
    for (final (at, _) in sized) at,
  }.where(isIn).toList()..sort();
  if (ats.isEmpty && bins.isEmpty) return _nothingBetween;
  final columns = isBeside ? bars.length : 1, beside = math.max(1, columns);
  // Alone, one would become as wide as the chart.
  final edges = isCut || ats.length == 1 ? const <double>[] : [
    for (final mark in hives)
      for (final one in mark.items('hexagons'))
        if (widthOf(one, mark.number('wide')) case (final from, final to)) ...[from, to],
  ];
  final (:xOf, :slot, :from, :to) = acrossOf(
    across, [...ats, ...edges], right,
    bars: [for (final layer in bars) [for (final (at, _) in layer.points) at], for (final mark in boxMarks) [for (final one in mark.items('boxes')) one.at]],
    columns: beside, bins: [for (final bin in bins) (from: bin.from, to: bin.to)],
    room: most([3, half + 1, for (final one in circles) one.r + 1]),
  );
  // A whole number is in the middle of its own bar, and not where that begins.
  final aside = across.isNumber && across.isWhole && bins.isNotEmpty ? 0.5 : 0.0;
  double middleOf(double at) => xOf(at + aside);
  final (widest, share) = finish.hasValues ? (_widestSaying, 0.88) : (widestBar, 0.62);
  final thick = math.max(1.0, math.min(widest, slot * share / beside));
  final tints = finish.tints, paints = [for (final one in series) one.colour];
  Paint paintOf(int index, [double? at]) => (at == null ? null : tints?[at]) ?? paints[index];
  String colourOf(int index, [double? at]) => inkOf(paintOf(index, at));

  /// One group for each colour, of things at such places.
  Map<String, List<T>> inColours<T>(int index, List<T> own, double Function(T one) atOf) =>
      tints != null ? grouped(own, (one) => colourOf(index, atOf(one))) : own.isEmpty ? {} : {colourOf(index): own};

  Box barBox(_Bar bar, int own) {
    final (:x, :y, :wide, :high) = between(
      xOf(bar.at) + (columns > 1 ? own - columns / 2 : -0.5) * thick, columns > 1 ? math.max(1, thick - 1) : thick, yIn(bar.from), yIn(bar.to),
    );
    // A thin line between two that stand on each other.
    return (x: x, y: y, wide: wide, high: !isBeside && high > 2 ? high - 1 : high);
  }

  final isCloud = layers.fold(0, (all, layer) => all + (layer.is_ == 'dots' ? layer.points.length : 0)) > mostDots;
  List<Spot> spotsOf(Iterable<Point> points) => [for (final (at, value) in points) if (value != null && isIn(at)) (x: xOf(at), y: yOf(value))];
  Drawn signs(String sign, Iterable<Point> points, String colour) => Drawn(isHollow(sign) ? 'hollow' : 'signs', signPath(sign, spotsOf(points)), colour: colour);

  /// So many points stay numbers.
  Cloud cloud(List<Point> points, String colour) {
    final spots = Float64List(2 * points.length);
    var many = 0;
    for (final (at, value) in points) {
      if (value == null) continue;
      final x = xOf(at), y = yOf(value);
      if (x < 0 || x > right || y < top - 1 || y > bottom + 1) continue;
      spots[many++] = x;
      spots[many++] = y;
    }
    return Cloud(colour, Float64List.sublistView(spots, 0, many));
  }

  Box zoneBox(Mark zone) {
    final Mark(:from, :to) = zone;
    if (!zone.isUpright) return between(0, right, from == null ? bottom : yIn(from), to == null ? top : yIn(to));
    final one = from == null ? 0.0 : middleOf(from), other = to == null ? right : middleOf(to);
    return boxAt(math.min(one, other), math.min(top, bottom), (other - one).abs(), (bottom - top).abs());
  }

  /// Only a median lies on its points.
  final isMiddle = boxMarks.any((mark) => mark.style == 'middle');
  List<Shape> lineOf(_Layer layer) {
    final mark = layer.mark, points = layer.points, colour = colourOf(layer.series);
    final Series(:sign, :isDashed) = series[layer.series];
    final own = standers.indexOf(layer);
    if (own >= 0) {
      final tops = {for (final bar in standing[own]) bar.at: bar};
      return [
        Drawn('bars', areaPath([for (final (at, _) in points) (at, tops[at]?.from, tops[at]?.to)], xOf, yIn), colour: colour),
        // The edge between two areas that stand on each other, in the colour behind them.
        Drawn('line', linePath([for (final (at, _) in points) (at, tops[at]?.to)], xOf, yOf), colour: 'card', thick: 1.2),
      ];
    }
    return [
      if (mark.flag('is_filled')) Drawn('area', areaPath([for (final (at, value) in points) (at, value == null ? null : 0, value)], xOf, yIn), colour: colour),
      Drawn(
        mark.flag('is_dashed') || isDashed ? 'dashes' : 'line',
        mark.isSteps ? stepsPath(points, xOf, yOf, mark.flag('is_falling') ? 100 : 0) : linePath(points, xOf, yOf),
        // One that only helps to read the others stays thin.
        colour: colour, thick: mark.isGuide ? null : finish.thick ?? (isDashed ? _ownDashes : null),
      ),
      if (sign != null && !mark.isGuide) signs(sign, points, colour),
    ];
  }

  List<Shape> dotsOf(_Layer layer) {
    final sign = series[layer.series].sign;
    return [
      // A word can have a colour of its own.
      for (final MapEntry(key: colour, value: own) in inColours(layer.series, layer.points, (point) => rounded(point.$1).toDouble()).entries)
        if (isCloud) cloud(own, colour)
        else if (isMiddle && sign == null) Drawn('far', dotsPath(spotsOf(own)), colour: colour, thick: _crowded)
        // In a row they lie on each other, and the edge of each would hide the one before.
        else if (layer.mark.json['said'] != null && sign == null) Drawn('far', dotsPath(spotsOf(own)), colour: colour)
        else signs(sign ?? 'dot', own, colour),
    ];
  }

  List<Shape> shapesOf(Mark mark, _Layer? layer) => switch (mark.is_) {
    'rule' => [Drawn(mark.flag('is_event') ? 'event' : 'rule', _rulePath(mark, middleOf, yOf, right, _top + 6 + lower, bottom), colour: mark.colour == null ? '' : inkOf(mark.colour!))],
    'zone' => [Drawn('zone', block(zoneBox(mark), 0), colour: inkOf(mark.colour!))],
    'corner' => [Drawn('rule', 'M0,${plain(short(yIn(mark.up)))}H${plain(short(xOf(mark.at)))}V${plain(short(bottom))}')],
    'hexagons' => hexagonShapes(mark, finish.amounts, paper, xOf, yOf),
    'bins' => [Drawn('bars', [for (final bin in mark.items('bins')) block(_binBox(bin, xOf, yIn))].join(), colour: colourOf(mark.series))],
    'area' => [Drawn('area', areaPath(mark.isSteps ? stairs(layer!.bands) : layer!.bands, xOf, yOf), colour: colourOf(mark.series))],
    'line' => lineOf(layer!),
    'dots' => dotsOf(layer!),
    'boxes' => [
      for (final MapEntry(key: colour, value: own) in inColours(mark.series, [for (final one in mark.items('boxes')) if (isIn(one.at)) one], (one) => one.at).entries)
        ...boxShapes(own, mark.style, colour, xOf, yOf, slot),
    ],
    'bars' => [
      if (bars.indexOf(layer!) case final own)
        for (final MapEntry(key: colour, value: all) in inColours(mark.series, [for (final bar in standing[own]) if (isIn(bar.at)) bar], (bar) => bar.at).entries)
          Drawn('bars', [for (final bar in all) block(barBox(bar, own))].join(), colour: colour, isThin: own > 0 && isBeside && thick < _thin),
    ],
    // Those without two scales are drawn elsewhere.
    _ => const [],
  };

  final layerOf = {for (final layer in layers) layer.mark.json: layer};
  final paint = arrowMarks.isEmpty ? 'blue' : paintOf(arrowMarks.first.series);
  final shapes = [
    ...circleShapes(circles, xOf, yOf, paintOf),
    // Behind everything the wide ones, and on top what is thin.
    for (final is_ in ['zone', 'hexagons', 'area', 'bins', 'bars', ...(isMiddle ? ['dots', 'boxes'] : ['boxes', 'dots']), 'line', 'corner', 'rule'])
      for (final mark in marks)
        if (mark.is_ == is_) ...shapesOf(mark, layerOf[mark.json]),
    ...arrowShapes([for (final one in arrows) if (isIn(one.at)) one], size, paint, paper, xOf, yOf),
  ];

  // With ends that somebody chose, some of it can be outside.
  final window = isCut ? boxAt(0, top - 1, right, bottom - top + 2) : null;
  final isNearest = switch (chart.answers) {
    final answers? => answers == 'nearest',
    _ => sized.isNotEmpty || (layers.isNotEmpty && layers.every((layer) => layer.is_ == 'dots')),
  };
  final isPercentAcross = percent == 'both', placeAt = wordsAt(across, ats, isPercent: isPercentAcross), hasSign = isPercentAcross && across.format == null;
  String placeOf(double at, bool isFull) => hasSign ? '${placeAt(at, isFull)}%' : placeAt(at, isFull);
  final acrossName = across.name;
  String headOf(String words) => across.isNumber && acrossName != null && acrossName != '' ? '$acrossName $words' : words;
  // What only helps to read the others has nothing to say itself.
  final saying = [for (final layer in layers) if (!((layer.is_ == 'line' || layer.isArea) && layer.mark.isGuide)) layer];

  /// What each series has at each place, as the numbers of its points.
  late final known = [for (final layer in saying) grouped(Iterable<int>.generate(layer.points.length), (i) => layer.points[i].$1)];

  /// The value of each of those that stand on each other.
  late final heights = [for (final layer in standers) {for (final (at, value) in layer.points.reversed) at: value}];
  late final happened = grouped(
    [for (final rule in rules) if (rule.flag('is_event') && rule.name != '' && ats.isNotEmpty) rule],
    (rule) => ats.reduce((best, at) => (xOf(at) - xOf(rule.at)).abs() < (xOf(best) - xOf(rule.at)).abs() ? at : best),
  );
  Told tell(double at) {
    final there = [for (final own in heights) own[at]], together = there.nonNulls.fold(0.0, (sum, value) => sum + value);
    final rows = <Fact>[];
    for (final (i, layer) in saying.indexed) {
      final own = known[i][at];
      if (own == null) continue;
      final name = series[layer.series].name, colour = colourOf(layer.series, at), value = layer.points[own.first].$2;
      final said = layer.is_ == 'line' ? layer.said : null, count = layer.isArea ? null : layer.rows?[own.first];
      final words = _manyWords([for (final i in own) layer.valuesOf(i)], layer.isArea, written);
      if (said != null) {
        final all = [for (final i in own) ...said[i]];
        rows.addAll(series.length == 1 ? factsOf(all, asNumber) : [fact(name, [for (final one in all) valueWords(one.value, asNumber)].join(', '), colour)]);
      } else if (isShare && standers.contains(layer) && value != null) {
        rows.add(fact(name, valueWords({'count': value, 'all': together, 'of': 'all', 'is_amount': true}, amount), colour));
      } else if (count != null && saying.length > 1) {
        rows.add(fact(name, '$words (${countWords(count, 'row')})', colour));
      } else {
        rows.addAll([fact(name, words, colour), if (count != null) fact('Rows', numberWords(count))]);
      }
    }
    if (stand == 'stacked' && standers.length > 1 && there.any((value) => value != null)) rows.add(fact('All', written(together)));
    for (final event in happened[at] ?? const <Mark>[]) {
      rows.add(fact('Event', event.name));
    }
    return (head: headOf(placeOf(at, true)), rows: rows);
  }

  /// Each circle and each hexagon.
  List<Hit> sizes() => [
    for (final one in circles)
      circleHit(one, xOf, yOf, () {
        final rows = [fact(series[one.series].name, written(one.value)), fact(one.sizeName, numberWords(one.size))], where = placeOf(one.at, true);
        return one.name == '' ? (head: headOf(where), rows: rows) : (head: one.name, rows: [fact(acrossName ?? '', where), ...rows]);
      }),
    for (final one in arrows) arrowHit(one, size, xOf, yOf, () => (head: headOf(placeOf(one.at, true)), rows: factsOf(one.said, asNumber))),
    for (final mark in hives)
      for (final one in mark.items('hexagons'))
        hexagonHit(one, mark, xOf, yOf, () => (
          // Its middle can stand at any hour, and means the nearest day.
          head: headOf(placeOf(across.is_ == 'time' && across.isDay ? rounded(one.at / day) * day : roundOf(one.at, mark.number('wide')), true)),
          rows: [fact(mark.name, written(roundOf(one.value, mark.number('high')))), ...rowsOf(ofAll(one.json['rows'], mark.json['all']))],
        )),
  ];

  /// Every point on its own. Its colour and its words are found out only when it is chosen.
  Hit single(_Layer layer, int i, Spot spot) {
    final (at, value) = layer.points[i];
    final isDots = layer.is_ == 'dots', home = isDots ? (layer.homes?[i]) : null;
    return Hit(
      at: spot, row: isDots ? home ?? (at, value) : null, choose: () => ChosenDot(colourOf(layer.series, rounded(at).toDouble())),
      tell: () {
        final name = series[layer.series].name, said = isDots || layer.is_ == 'line' ? (layer.said?[i]) : null;
        if (said != null) return (head: name, rows: factsOf(said, asNumber));
        final own = fact(name, written(value!)), named = isDots ? (layer.names?[i]) : null;
        if (named == null || named == '') return (head: headOf(placeOf(at, true)), rows: [own]);
        return (head: named, rows: [fact(acrossName ?? '', placeOf(at, true)), own]);
      },
    );
  }

  List<Hit> nearest() {
    final first = xOf(from) - 0.5, last = xOf(to) + 0.5;
    bool isSeen(double x, double y) => window == null || (x >= first && x <= last && y >= top - 1 && y <= bottom + 1);
    final all = Singles._(saying, xOf, yOf, isSeen, single), more = sizes();
    return more.isEmpty ? all : inOrder([...all, for (final one in more) if (isSeen(one.at.x, one.at.y)) one], (one, other) => one.at.x.compareTo(other.at.x));
  }

  Box strip(int i) {
    final x = xOf(ats[i]), left = i == 0 ? -_far : (xOf(ats[i - 1]) + x) / 2, end = i == ats.length - 1 ? _far : (xOf(ats[i + 1]) + x) / 2;
    return boxAt(left, -_far, end - left, 2 * _far);
  }

  List<Hit> onOthers() => [
    for (final (i, at) in ats.indexed)
      ...() {
        final own = [
          for (final (j, layer) in bars.indexed)
            if ((heights[j][at], standing[j].where((bar) => bar.at == at).firstOrNull) case (final value?, final bar?)) (value: value, index: layer.series, box: barBox(bar, j)),
        ];
        if (own.isEmpty) return const <Hit>[];
        final total = own.fold(0.0, (sum, one) => sum + one.value);
        // What goes down has no share of the rest.
        final hasShares = own.every((one) => one.value >= 0);
        final highest = least(own.map((one) => one.box.y)), lowest = most(own.map((one) => one.box.y + one.box.high));
        return [
          for (final (:value, :box, :index) in own)
            () {
              // Beside a bar and above all of them, the nearest one counts.
              final from = box.y == highest ? -_far : box.y, to = box.y + box.high == lowest ? _far : box.y + box.high;
              final (:x, y: _, :wide, high: _) = strip(i);
              return Hit(
                area: boxAt(x, from, wide, to - from), at: topOf(box), choose: () => ChosenBox(box),
                tell: () => (
                  head: '${series[index].name}, ${placeOf(at, true)}',
                  rows: rowsOf(Said.of(chart.what ?? 'Value', hasShares ? {'count': value, 'all': total, 'of': placeOf(at, false), 'is_amount': true} : value), amount),
                ),
              );
            }(),
        ];
      }(),
  ];

  List<Hit> hits() {
    if (bins.isNotEmpty) {
      return [
        for (final bin in bins)
          if (bin.to > (endFrom ?? double.negativeInfinity) && bin.from < (endTo ?? double.infinity))
            Hit(
              area: boxAt(xOf(bin.from), top, xOf(bin.to) - xOf(bin.from), bottom - top), at: topOf(_binBox(bin, xOf, yIn)), choose: () => ChosenBox(_binBox(bin, xOf, yIn)),
              tell: () => (head: headOf(rangeWords(bin.from, bin.to, across, placeOf)), rows: factsOf(bin.said)),
            ),
      ];
    }
    if (isNearest) return nearest();
    if (boxes.isNotEmpty) {
      final all = [for (final mark in boxMarks) for (final one in mark.items('boxes')) if (isIn(one.at)) (one, frameOf(one, mark.style, xOf, yIn, slot))];
      return [
        for (final (one, box) in inOrder(all, (a, b) => a.$1.at.compareTo(b.$1.at)))
          Hit(
            area: strip(ats.indexOf(one.at)), at: topOf(box), choose: () => ChosenBox(box),
            tell: () => (head: headOf(placeOf(one.at, true)), rows: factsOf(one.said, asNumber)),
          ),
      ];
    }
    if (bars.isNotEmpty && !isBeside && saying.every((layer) => layer.is_ == 'bars')) return onOthers();
    final tops = [for (final own in standing) grouped(own, (bar) => bar.at)];
    return [
      for (final (i, at) in ats.indexed)
        () {
          final x = xOf(at);
          final spots = [
            for (final (j, layer) in saying.indexed)
              if (layer.is_ != 'bars')
                for (final value in standers.contains(layer) ? [for (final bar in tops[standers.indexOf(layer)][at] ?? const <_Bar>[]) bar.to] : [for (final i in known[j][at] ?? const <int>[]) ...layer.valuesOf(i)])
                  if (value != null && yOf(value) == yIn(value)) (x: x, y: yOf(value), colour: colourOf(layer.series)),
          ];
          return Hit(
            area: strip(i), at: (x: x, y: least([bottom, for (final one in spots) one.y, if (bars.isNotEmpty) (top + bottom) / 2])),
            choose: () => ChosenPlace(spots), tell: () => tell(at),
          );
        }(),
    ];
  }

  /// The value of a bar, on it if there is room, or else above it.
  List<Label> valueLabel(Box box, double value, Paint paint, bool isBelow) {
    final words = written(value), wide = paper.wideOf(words), x = box.x + box.wide / 2;
    if (wide > math.max(box.wide, slot / beside) - 2) return const [];
    if (box.high >= 18 && wide <= box.wide + 2) {
      final y = !isBeside ? box.y + box.high / 2 + 4.5 : isBelow ? box.y + box.high - 7 : box.y + 14;
      return [Label(x, y, words, 'middle', ink: paper.inkOn(paint))];
    }
    // Between two that stand on each other, there is no place above.
    return [if (isBeside) Label(x, isBelow ? box.y - 5 : box.y + box.high + 14, words, 'middle', isClear: true)];
  }

  Part? partOf(double one, double other) {
    final left = math.max(0.0, math.min(one, other)), end = math.min(right, math.max(one, other));
    bool isBetween(double x) => x >= left && x <= end;
    final inside = [for (final at in ats) if (isBetween(xOf(at))) at];
    final picked = [for (final bin in bins) if (isBetween((xOf(bin.from) + xOf(bin.to)) / 2)) bin];
    final (first, last) = bins.isNotEmpty
        ? (picked.firstOrNull?.from, picked.lastOrNull?.to)
        // A single point has room around it. Between bars or on a line, only what has a value counts.
        : isNearest && !across.isWords && inside.isNotEmpty
        ? (numberAt(xOf, left, from, to), numberAt(xOf, end, from, to))
        : (inside.firstOrNull, inside.lastOrNull);
    if (first == null || last == null || (first == last && !across.isWords)) return null;
    final isAll = bins.isNotEmpty ? picked.length == bins.length : inside.length == ats.length;
    return isAll ? null : (from: first, to: last, up: (from: lowEnd, to: highEnd, ticks: ticks));
  }

  final labels = [
    for (final (i, tick) in ticks.indexed) Label(width, yOf(tick) + 4.5, words[i], 'end'),
    if (upName != null && upName != '')
      Label(width, isShort ? math.min(yOf(ticks.last) + 26, (yOf(ticks.last) + yOf(ticks.length > 1 ? ticks[ticks.length - 2] : lowEnd)) / 2 + 4.5) : 12, upName, 'end'),
    ...belowOf(across, ats, paper, from: from, to: to, slot: slot, right: right, y: bottom + _below - 4, middleOf: middleOf, placeOf: placeOf),
    if (across.isNamed && acrossName != null && acrossName != '') Label(right / 2, height - 4, acrossName, 'middle'),
    for (final zone in zones)
      if (zone.name != '')
        () {
          final (:x, :y, :wide, high: _) = zoneBox(zone);
          final end = math.min(right, x + wide) - 6;
          // A narrow one at the right edge has its name on the left.
          return x + 6 + paper.wideOf(zone.name) <= right ? Label(x + 6, y + 14, zone.name, 'start') : Label(end, y + 14, paper.cutTo(zone.name, end), 'end');
        }(),
    if (finish.hasValues) ...[
      for (final (own, layer) in bars.indexed)
        for (final bar in standing[own])
          if (isIn(bar.at)) ...valueLabel(barBox(bar, own), isShare ? (bar.to - bar.from) / 100 : bar.to - bar.from, paintOf(layer.series, bar.at), bar.to >= bar.from),
      for (final mark in binMarks)
        for (final bin in mark.items('bins'))
          if (bin.value > 0) ...valueLabel(_binBox(bin, xOf, yIn), bin.value, paintOf(mark.series), true),
    ],
    ...circleNames(circles, xOf, yOf, boxAt(0, 0, right, bottom), paper),
    ..._ruleLabels([for (final rule in rules) if (rule.isUpright ? isIn(rule.at) : rule.at >= lowEnd && rule.at <= highEnd) rule], across, paper, middleOf, yOf, right, 20 + lower),
    for (final corner in corners)
      if (corner.name != '' && isIn(corner.at))
        () {
          final at = corner.at, words = '${corner.name} ${across.format != null ? placeOf(at, false) : (finish.format == null ? numberWords : numberFormat(finish.format!))(at)}';
          final isRight = xOf(at) + 6 + paper.wideOf(words) <= right;
          return Label(xOf(at) + (isRight ? 6 : -6), bottom - 8, words, isRight ? 'start' : 'end', isClear: true, isOver: true);
        }(),
    for (final note in notes)
      if (isIn(note.at))
        () {
          final text = note.json['text'] as String, half = paper.wideOf(text) / 2;
          return Label(math.max(half, math.min(right - half, middleOf(note.at))), yIn(note.up) - 7, text, 'middle', isClear: true, isOver: true);
        }(),
  ];
  return Plot(
    width: width, height: height, right: right, top: top, bottom: bottom, shapes: shapes, labels: labels, hits: hits, partOf: partOf, window: window, opacity: finish.opacity,
    reach: saying.any((layer) => layer.is_ == 'line') ? Reach.line : hives.isNotEmpty ? 0 : Reach.dot,
    lines: [if (finish.hasGrid) for (final tick in ticks) yOf(tick)],
    key: arrowKey(size, paint, paper, written),
    newest: () {
      if (ats.isEmpty) return const [];
      final last = ats.last, at = isMiddle ? rounded(last).toDouble() : last, box = boxes.where((one) => one.at == at).firstOrNull;
      final where = Said.of('', placeOf(last, false));
      if (box != null) return [where, ...boxMarks.any((mark) => mark.style == 'candle') ? box.said : box.said.take(2)];
      if (isNearest) {
        final all = saying.fold(circles.length + arrows.length, (all, layer) => all + layer.points.length);
        final seen = window == null ? all : hits().length;
        return [Said.of('', seen < all ? '${numberWords(seen.toDouble())} of ${countWords(all, 'point')}' : countWords(all, 'point'))];
      }
      return [where, for (final (:name, :words, colour: _) in tell(last).rows) Said.of(name, words)];
    },
  );
}

/// Every point of a cloud from left to right. There can be a hundred thousand of them, so they stay
/// numbers, and only one that is chosen gets to know more.
class Singles extends ListBase<Hit> {
  factory Singles._(List<_Layer> layers, Scale xOf, Scale yOf, bool Function(double x, double y) isSeen, Hit Function(_Layer layer, int i, Spot spot) hitOf) {
    final many = layers.fold(0, (sum, layer) => sum + layer.points.length);
    final xs = Float64List(many), ys = Float64List(many), owners = Int32List(many), places = Int32List(many);
    var next = 0;
    for (final (owner, layer) in layers.indexed) {
      for (final (i, (at, value)) in layer.points.indexed) {
        if (value == null) continue;
        final x = xOf(at), y = yOf(value);
        if (!isSeen(x, y)) continue;
        xs[next] = x;
        ys[next] = y;
        owners[next] = owner;
        places[next++] = i;
      }
    }
    final order = _orderOf(xs, next);
    final sortedX = Float64List(next), sortedY = Float64List(next);
    for (var i = 0; i < next; i++) {
      sortedX[i] = xs[order[i]];
      sortedY[i] = ys[order[i]];
    }
    return Singles._sorted(sortedX, sortedY, (i) => hitOf(layers[owners[order[i]]], places[order[i]], (x: sortedX[i], y: sortedY[i])));
  }

  Singles._sorted(this.xs, this.ys, this._hitOf);
  final Float64List xs, ys;
  final Hit Function(int i) _hitOf;

  @override
  int get length => xs.length;
  @override
  set length(int _) => throw UnsupportedError('fixed');
  @override
  Hit operator [](int index) => _hitOf(index);
  @override
  void operator []=(int index, Hit value) => throw UnsupportedError('fixed');

  /// The number of the nearest one, closer than `reach`. Equals stay with the first.
  int? nearestTo(double x, double y, double reach) {
    int? best;
    var far = reach * reach;
    // From the first one that is not too far to the left.
    var low = 0, high = xs.length;
    while (low < high) {
      final middle = (low + high) >> 1;
      xs[middle] < x - reach ? low = middle + 1 : high = middle;
    }
    for (var i = low; i < xs.length && xs[i] <= x + reach; i++) {
      final wide = xs[i] - x, up = ys[i] - y, now = wide * wide + up * up;
      if (now < far) (best, far) = (i, now);
    }
    return best;
  }

  /// The places of the first `many` from the smallest to the largest, and equals in their order. They
  /// are put into narrow columns first, which is several times as fast as sorting all of them.
  static Int32List _orderOf(Float64List xs, int many) {
    if (many == 0) return Int32List(0);
    var low = xs[0], high = xs[0];
    for (var i = 1; i < many; i++) {
      low = math.min(low, xs[i]);
      high = math.max(high, xs[i]);
    }
    final columns = many ~/ 8 + 1, times = high > low ? (columns - 1) / (high - low) : 0.0;
    int columnOf(int i) => ((xs[i] - low) * times).toInt();
    final starts = Int32List(columns + 1);
    for (var i = 0; i < many; i++) {
      starts[columnOf(i) + 1]++;
    }
    for (var column = 0; column < columns; column++) {
      starts[column + 1] += starts[column];
    }
    final order = Int32List(many), next = Int32List.fromList(starts);
    for (var i = 0; i < many; i++) {
      order[next[columnOf(i)]++] = i;
    }
    int compare(int one, int other) {
      final x = xs[one].compareTo(xs[other]);
      return x == 0 ? one - other : x;
    }

    for (var column = 0; column < columns; column++) {
      final from = starts[column], to = starts[column + 1];
      if (to - from < 2) continue;
      if (to - from > 40) {
        Int32List.sublistView(order, from, to).sort(compare);
        continue;
      }
      for (var i = from + 1; i < to; i++) {
        final one = order[i];
        var at = i;
        while (at > from && xs[order[at - 1]] > xs[one]) {
          order[at] = order[at - 1];
          at--;
        }
        order[at] = one;
      }
    }
    return order;
  }
}

/// Where each bar begins and ends, also if they stand on each other. What is below zero goes down.
List<List<_Bar>> _standingOf(List<_Layer> bars, String stand) {
  final heights = <(double, bool), double>{}, all = <double, double>{};
  for (final layer in bars) {
    for (final (at, value) in layer.points) {
      all[at] = (all[at] ?? 0) + (value ?? 0);
    }
  }
  _Bar barOf(double at, double value) {
    if (stand == 'beside') return (at: at, from: 0, to: value);
    final own = stand == 'stacked' ? value : all[at] == 0 ? 0.0 : value / all[at]! * 100;
    final side = (at, own < 0), from = heights[side] ?? 0;
    heights[side] = from + own;
    return (at: at, from: from, to: from + own);
  }

  return [for (final layer in bars) [for (final (at, value) in layer.points) if (value != null) barOf(at, value)]];
}

/// How the values of a chart are written.
Written _writtenIn(String? format, {bool isPercent = false, bool isShare = false}) {
  if (format != null) return (isPercent ? percentFormat : numberFormat)(format);
  return isShare ? (share) => '${rounded(share * 100)}%' : numberWords;
}

String rangeWords(double from, double to, Scaled axis, PlaceOf placeOf) {
  if (axis.format != null) return '${placeOf(from, true)} to ${placeOf(to, true)}';
  if (!axis.isNumber || !axis.isWhole) return '${placeWords(from)} to ${placeWords(to)}';
  return to - from <= 1 ? placeWords(from) : '${placeWords(from)} to ${placeWords(to - 1)}';
}

/// What one series has at one place.
String _manyWords(List<List<double?>> all, bool isRange, Written written) {
  String words(double? one) => one == null ? 'empty' : written(one);
  if (all.length <= 3) return [for (final one in all) one.map(words).join(isRange ? ' to ' : '')].join(', ');
  final numbers = [for (final one in all) ...one.nonNulls];
  if (numbers.isEmpty) return 'empty';
  return '${numberWords(all.length.toDouble())} values from ${words(least(numbers))} to ${words(most(numbers))}';
}

String _rulePath(Mark rule, Scale xOf, Scale yOf, double right, double top, double bottom) =>
    rule.isUpright ? 'M${plain(short(xOf(rule.at)))},${plain(top)}V${plain(short(bottom))}' : 'M0,${plain(short(yOf(rule.at)))}H${plain(short(right))}';

/// The names beside the lines, as far as they do not cover each other. The pointer says the others.
List<Label> _ruleLabels(List<Mark> rules, Scaled across, Paper paper, Scale xOf, Scale yOf, double right, double y) {
  final taken = <(double, double)>[], labels = <Label>[];
  bool isFree(double from, double wide) => taken.every((other) => from > other.$2 + 6 || from + wide < other.$1 - 6);
  for (final rule in rules) {
    final at = rule.at, name = rule.name, isOwn = rule.flag('is_own');
    if (name == '') continue;
    if (!rule.isUpright) {
      labels.add(Label(right, yOf(at) - 5, name, 'end', isClear: true, isOver: true));
      continue;
    }
    final words = across.isNumber && !isOwn ? '$name ${numberWords(at)}' : name, wide = paper.wideOf(words), x = xOf(at);
    final fits = [(x + 6, 'start'), (x - 6 - wide, 'end')].where((side) => side.$1 >= 0 && side.$1 + wide <= right && isFree(side.$1, wide)).firstOrNull;
    if (fits case (final from, final anchor)) {
      taken.add((from, from + wide));
      labels.add(Label(anchor == 'start' ? x + 6 : x - 6, y, words, anchor, isClear: true));
      continue;
    }
    // Somebody wrote it, so a part of it is better than nothing.
    final isRight = right - x > x, room = math.max(right - x, x) - 6;
    final cut = paper.cutTo(words, room), own = paper.wideOf(cut), from = isRight ? x + 6 : x - 6 - own;
    if (!isOwn || own > room || !isFree(from, own)) continue;
    taken.add((from, from + own));
    labels.add(Label(isRight ? x + 6 : x - 6, y, cut, isRight ? 'start' : 'end', isClear: true));
  }
  return labels;
}

/// A little room on both sides, so that one can tell the bars apart.
Box _binBox(Item bin, Scale xOf, Scale yOf) {
  final left = xOf(bin.from), right = xOf(bin.to), room = right - left > 5 ? 1.0 : 0.25;
  return between(left + room, right - left - 2 * room, yOf(0), yOf(bin.value));
}
