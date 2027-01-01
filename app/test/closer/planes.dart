// Planes that are made up, and the answers that the core gives about them.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:cakrawala_app/core/door.dart';

class Made {
  Made(this.shape, this.valueOf, {this.type = 'float32', this.kind = 'numbers', this.more = const {}, this.there, this.asksFirst = false, this.asksForAll = false});
  final List<int> shape;
  final double Function(List<int> at) valueOf;
  final String type, kind;
  final Json more;

  /// So many numbers are in the file, if it ends early.
  final int? there;

  /// Whether all of a plane is a lot to read.
  final bool asksFirst;

  /// Whether all planes together are a lot to read, and one of them is not.
  final bool asksForAll;
  final asked = <Json>[];

  int get all => shape.fold(1, (all, one) => all * one);

  Json get about => {
    'kind': kind, 'words': 'numbers in rows and columns', 'shape': 'plane', 'why': 'it begins like a NumPy array', 'bytes': 128 + 4 * all, 'can': <Object>[],
    'about': {'shape': shape, 'type': type, 'all': all, 'there': there ?? all, 'scale': null, ...more},
  };

  static const _heavy = {'asks': {'words': 'medium', 'grade': 'medium', 'work': '13 GB'}};

  Object? read(Json ask, bool knows) {
    asked.add(ask);
    if (ask['is'] == 'place') return _place((ask['at'] as List).cast());
    if (asksFirst && !knows && ask['is'] != 'window') return _heavy;
    if (ask['is'] == 'all' && asksForAll && !knows) return _heavy;
    if (ask['is'] == 'all') return _sum(const {'down': 0, 'across': 1, 'at': null});
    final Json of = ask['of'];
    return ask['is'] == 'sum' ? _sum(of) : _window(of, (ask['rows'] as List).cast(), (ask['columns'] as List).cast(), (ask['most'] as List).cast(), ask['mean']);
  }

  double? _at(List<int> at) {
    var place = 0;
    for (var axis = 0; axis < shape.length; axis++) {
      place = place * shape[axis] + at[axis];
    }
    return place >= (there ?? all) ? null : valueOf(at);
  }

  Json _place(List<int> at) {
    final value = _at(at);
    return {'value': value != null && value.isFinite ? value : null, 'words': value == null ? null : '$value', 'odd': value == null ? 'missing' : value.isNaN ? 'nan' : value.isInfinite ? 'above' : null};
  }

  static (int, int, int) _steps(List<int> part, int all, int most) {
    final to = min(part[1], all);
    var step = 1;
    while (((to - part[0]) / step).ceil() > most) {
      step *= 2;
    }
    return (step, part[0] ~/ step * step, min(all, (to / step).ceil() * step));
  }

  double? _of(Json of, int row, int column) => _at([...(of['at'] as List).cast<int>()]..[of['down']] = row..[of['across']] = column);

  Json _window(Json of, List<int> rows, List<int> columns, List<int> most, bool hasMean) {
    final (down, fromRow, toRow) = _steps(rows, shape[of['down']], most[0]);
    final (across, fromColumn, toColumn) = _steps(columns, shape[of['across']], most[1]);
    final low = <double>[], top = <double>[], mean = <double>[], odd = <int>[], values = <double>[];
    for (var row = fromRow; row < toRow; row += down) {
      for (var column = fromColumn; column < toColumn; column += across) {
        var (from, to, sum, many, is_) = (double.infinity, double.negativeInfinity, 0.0, 0, 0);
        for (var y = row; y < min(toRow, row + down); y++) {
          for (var x = column; x < min(toColumn, column + across); x++) {
            final value = _of(of, y, x);
            if (down == 1 && across == 1) values.add(value ?? double.nan);
            if (value == null || !value.isFinite) {
              is_ |= value == null ? 4 : value.isNaN ? 1 : 2;
              continue;
            }
            from = min(from, value);
            to = max(to, value);
            sum += value;
            many++;
          }
        }
        low.add(many == 0 ? 0 : from);
        top.add(many == 0 ? 0 : to);
        mean.add(many == 0 ? 0 : sum / many);
        odd.add(is_ | (many == 0 ? 8 : 0));
      }
    }
    String short(List<double> all) => base64Encode(Uint8List.sublistView(Float32List.fromList(all)));
    return {
      'from': [fromRow, fromColumn], 'step': [down, across], 'high': ((toRow - fromRow) / down).ceil(), 'wide': ((toColumn - fromColumn) / across).ceil(), 'low': short(low), 'odd': base64Encode(odd),
      if (down != 1 || across != 1) ...{'top': short(top), if (hasMean) 'mean': short(mean)},
      if (down == 1 && across == 1 && values.length <= 4096) 'values': base64Encode(Uint8List.sublistView(Float64List.fromList(values))),
    };
  }

  Json _sum(Json of) {
    final all = <double>[], isAll = of['at'] == null;
    (double, List<int>)? low, high;
    List<int>? odd;
    var (nan, above, missing) = (0, 0, 0);
    for (var depth = 0; depth < (isAll ? shape[2] : 1); depth++) {
      final own = isAll ? {'down': 0, 'across': 1, 'at': [0, 0, depth]} : of;
      for (var row = 0; row < shape[own['down']! as int]; row++) {
        for (var column = 0; column < shape[own['across']! as int]; column++) {
          final value = _of(own, row, column);
          if (value == null || !value.isFinite) {
            value == null ? missing++ : value.isNaN ? nan++ : above++;
            if (value != null) odd ??= [row, column];
            continue;
          }
          all.add(value);
          if (low == null || value < low.$1) low = (value, [row, column]);
          if (high == null || value > high.$1) high = (value, [row, column]);
        }
      }
    }
    final many = all.length;
    all.sort();
    List<int> bars(double from, double to) {
      final bars = List.filled(120, 0);
      for (final one in all) {
        if (one >= from && one <= to) bars[to > from ? min(119, (one - from) / (to - from) * 120 ~/ 1) : 60]++;
      }
      return bars;
    }

    final middle = [all[(many - 1) ~/ 100], all[(many - 1) * 99 ~/ 100]];
    return {
      'low': all.first, 'high': all.last, 'mean': all.reduce((a, b) => a + b) / many, 'low_at': low!.$2, 'high_at': high!.$2, 'middle': middle,
      'spread': bars(all.first, all.last), 'spread_middle': bars(middle[0], middle[1]), 'sorted': many, 'numbers': many,
      'nan': nan, 'above': above, 'below': 0, 'missing': missing, 'odd_at': odd, 'rows': <Object>[], 'columns': <Object>[],
    };
  }
}

double _hill(double x, double y, double wide) => exp(-(x * x + y * y) / (2 * wide * wide));

/// How alike 1,200 products are: groups of them along the diagonal, and one block that is broken.
Made alike() {
  final dice = Random(4), own = [for (var i = 0; i < 1200; i++) dice.nextDouble() - 0.5];
  return Made([1200, 1200], (at) {
    final [row, column] = at;
    if (row >= 700 && row < 760 && column >= 200 && column < 330) return double.nan;
    if (row == 401 && column == 977) return 1.8;
    if (row == column) return 1;
    final isSame = row ~/ 150 == column ~/ 150, near = _hill((row - column).toDouble(), 0, 60);
    return (isSame ? 0.55 : -0.12) * (0.6 + 0.4 * cos(row / 37) * cos(column / 37)) + 0.3 * near + 0.5 * own[row] * own[column];
  });
}

/// Which word looks at which other one, in 12 heads of a model.
Made attention() => Made([12, 24, 24], (at) {
  final [head, row, column] = at;
  if (column > row) return 0;
  final raw = exp(-(row - column - head).abs() / (1 + head / 3)) + (column == 0 ? 0.6 : 0);
  return raw / (1.6 + 0.2 * head);
});

/// A head: skin, bone, and two rooms inside.
Made head({Json more = const {}}) => Made([120, 144, 60], (at) {
  final x = (at[0] - 60) / 48, y = (at[1] - 72) / 62, z = (at[2] - 27) / 25, far = sqrt(x * x + y * y + z * z);
  if (far > 1) return 0;
  if (far > 0.94) return 420;
  if (far > 0.85) return 90;
  final folds = 60 * sin(x * 17 + 3 * sin(y * 9)) * cos(y * 15 + z * 6), room = _hill(x.abs() - 0.16, y - 0.05, 0.11) * (z.abs() < 0.5 ? 1 : 0);
  return 620 + (far > 0.55 ? folds + 90 : folds / 3) - 520 * room;
}, type: 'int16', kind: 'scan', more: {
  'sides': [{'step': 1.5, 'from': 'right', 'to': 'left'}, {'step': 1.5, 'from': 'back', 'to': 'front'}, {'step': 3.0, 'from': 'bottom', 'to': 'top'}],
  'unit': 'mm', 'time_unit': 's', ...more,
});
