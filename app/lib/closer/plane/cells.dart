// A part of a plane as the core gives it, and the colours for it. Knows nothing of widgets.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' show Color, Rect;

import 'package:flutter/foundation.dart';

import '../../core/door.dart';
import '../../look/colours.dart';
import '../../parts/chart/figure.dart' show Ramp;
import '../../parts/chart/numbers.dart' show write;
import '../../parts/chart/paper.dart';

/// Numbers in base64, the smallest part of each first, as all our computers have them.
Uint8List _raw(Object? words) => words == null ? Uint8List(0) : base64Decode(words as String);
Float32List _short(Object? words) => Float32List.sublistView(_raw(words));

/// What is in a place besides numbers.
const _nan = 1, _endless = 2, _missing = 4, _empty = 8;

/// Places beside and below each other. Each stands for one number, or for several of them.
class Cells {
  Cells._(this.fromRow, this.fromColumn, this.toRow, this.toColumn, this.stepDown, this.stepAcross, this.high, this.wide, this.low, this.top, this.mean, this.odd, this.values);

  factory Cells(Json said, {required int rows, required int columns}) {
    final [fromRow, fromColumn] = (said['from'] as List).cast<int>();
    final [down, across] = (said['step'] as List).cast<int>();
    final low = _short(said['low']);
    final int high = said['high'], wide = said['wide'];
    return Cells._(
      fromRow, fromColumn, min(rows, fromRow + high * down), min(columns, fromColumn + wide * across), down, across, high, wide,
      low, said['top'] == null ? low : _short(said['top']), said['mean'] == null ? null : _short(said['mean']), _raw(said['odd']),
      said['values'] == null ? null : Float64List.sublistView(_raw(said['values'])),
    );
  }

  final int fromRow, fromColumn, toRow, toColumn;

  /// So many rows and columns are one place.
  final int stepDown, stepAcross;

  /// How many places there are.
  final int high, wide;

  /// The lowest and the highest number of each place, and the average if somebody asked for it.
  final Float32List low, top;
  final Float32List? mean;
  final Uint8List odd;

  /// The numbers themselves, if there are few.
  final Float64List? values;

  bool get isSingle => stepDown == 1 && stepAcross == 1;

  int placeOf(int row, int column) => (row - fromRow) ~/ stepDown * wide + (column - fromColumn) ~/ stepAcross;
  bool has(int row, int column) => row >= fromRow && row < toRow && column >= fromColumn && column < toColumn;
  bool covers(({int fromRow, int toRow, int fromColumn, int toColumn}) part) =>
      part.fromRow >= fromRow && part.toRow <= toRow && part.fromColumn >= fromColumn && part.toColumn <= toColumn;

  bool isOdd(int place) => odd[place] & (_nan | _endless) != 0;
  bool isEmpty(int place) => odd[place] & _empty != 0;

  /// Whether one looks through any of them.
  late final bool hasOdd = odd.any((one) => one & (_nan | _endless) != 0);

  /// The lowest and the highest number of all these places.
  ({double low, double high})? get ends {
    double from = double.infinity, to = double.negativeInfinity;
    for (var place = 0; place < low.length; place++) {
      if (isEmpty(place)) continue;
      from = min(from, low[place]);
      to = max(to, top[place]);
    }
    return from > to ? null : (low: from, high: to);
  }

  /// Which rows and columns the file does not have any more, because it ends early.
  late final List<Rect> missing = _missingParts();

  List<Rect> _missingParts() {
    final all = <Rect>[];
    for (var y = 0; y < high; y++) {
      var from = 0;
      while (from < wide) {
        bool isGone(int x) => odd[y * wide + x] & (_missing | _empty) == _missing | _empty;
        if (!isGone(from)) {
          from++;
          continue;
        }
        var to = from;
        while (to < wide && isGone(to)) {
          to++;
        }
        final part = Rect.fromLTRB(
          (fromColumn + from * stepAcross).toDouble(), (fromRow + y * stepDown).toDouble(),
          min(toColumn, fromColumn + to * stepAcross).toDouble(), min(toRow, fromRow + (y + 1) * stepDown).toDouble(),
        );
        final last = all.isEmpty ? null : all.last;
        // The same as in the row above it.
        last != null && last.left == part.left && last.right == part.right && last.bottom == part.top ? all.last = last.expandToInclude(part) : all.add(part);
        from = to;
      }
    }
    return all;
  }
}

/// What a place shows if it stands for several numbers.
const picks = {'far': 'Shown: what stands out', 'high': 'Shown: the highest', 'low': 'Shown: the lowest', 'mean': 'Shown: the average'};

/// Which colour a number has.
@immutable
class Shade {
  const Shade({required this.from, required this.to, required this.usual, required this.hasMiddle, required this.pick, required this.colours});

  /// What the weakest and the strongest colour stand for.
  final double from, to;

  /// What stands out is far from this.
  final double usual;

  /// Whether there are two colours, one below nothing and one above it.
  final bool hasMiddle;

  /// One of `picks`.
  final String pick;
  final Colours colours;

  static const _steps = 256;

  Color colourOf(double value) => Color(0xff000000 | _of(value));
  Color inkOn(double value) => _paper.show(_filled(value).ink);
  Paper get _paper => Paper(colours);

  Filled _filled(double value) {
    if (!hasMiddle) return _paper.amountOf('main', to > from ? ((value - from) / (to - from)) : 0.5);
    return _paper.amountOn(Ramp({'from': from, 'to': to, 'name': '', 'middle': 0.0}), null, value);
  }

  int _of(double value) => _paper.show(_filled(value).fill).toARGB32() & 0xffffff;

  /// All colours of the way, which are few, in the order of bytes that a picture has.
  Uint32List get _table => Uint32List.fromList([
    for (var i = 0; i < _steps; i++) if (_of(from + (to - from) * i / (_steps - 1)) case final rgb) 0xff000000 | (rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16,
  ]);

  /// The one number that a place shows.
  double shown(Cells cells, int place) {
    final low = cells.low[place], top = cells.top[place];
    return switch (pick) {
      'high' => top, 'low' => low, 'mean' => cells.mean?[place] ?? (low + top) / 2,
      _ => (top - usual).abs() >= (low - usual).abs() ? top : low,
    };
  }

  /// One point for each place. Where something is no number, one looks through it.
  Uint8List paint(Cells cells) {
    final points = Uint32List(cells.high * cells.wide), table = _table, by = to > from ? (_steps - 1) / (to - from) : 0.0;
    for (var place = 0; place < points.length; place++) {
      if (cells.odd[place] & (_nan | _endless | _empty) != 0) continue;
      final at = by == 0 ? _steps / 2 : (shown(cells, place) - from) * by;
      points[place] = table[at.isNaN ? 0 : at.clamp(0, _steps - 1).toInt()];
    }
    return Uint8List.sublistView(points);
  }

  @override
  bool operator ==(Object other) =>
      other is Shade && (other.from, other.to, other.usual, other.hasMiddle, other.pick, other.colours) == (from, to, usual, hasMiddle, pick, colours);

  @override
  int get hashCode => Object.hash(from, to, usual, hasMiddle, pick, colours);
}

/// A number with so few letters that it fits into a cell.
String cellWords(double value) {
  if (value.isNaN) return 'NaN';
  if (value.isInfinite) return value > 0 ? '∞' : '-∞';
  final size = value.abs();
  if (size >= 1e15 || (size < 1e-3 && value != 0)) return value.toStringAsExponential(0);
  if (value == value.roundToDouble() && size < 1e5) return '${value.round()}';
  return size >= 1000 ? write(value, digits: 1, isShort: true) : write(value, significant: size < 0.1 ? 2 : 3, isGrouped: false);
}
