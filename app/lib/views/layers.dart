// Makes one chart of the layers on a card, as the core read each of them.

import 'package:flutter/foundation.dart' show mergeSort;

import '../core/door.dart';
import '../state.dart' show inGroups;

/// One layer (`crates/engine/src/duck/draw.rs`).
extension type Drawn(Json json) {
  /// `day`, `time`, `number` or `word`.
  String get across => json['across'];

  /// Where each is from left to right, and its value or both ends of a band.
  List<(Object, List<num?>)> get points => [for (final [at as Object, values as List] in json['points'] as List) (at, values.cast())];
  int get allRows => json['all_rows'];
  bool get isPart => json['is_part'];
}

typedef Layered = ({String way, String name, String colour, Drawn drawn});

/// The figure as the core gives those of the parts (`parts/chart/figure.dart`).
Json figureOf(List<Layered> layers, String across) {
  final points = [for (final layer in layers) layer.drawn.points];
  final about = {'about': '', 'left_out': _leftOut(layers), 'now': <Object>[]};
  final kinds = {for (final layer in layers) layer.drawn.across == 'day' ? 'time' : layer.drawn.across};
  if (kinds.length > 1) {
    const why = 'These do not fit into one chart, because one has dates or numbers from left to right, and another one has something else.';
    return {...about, 'is': 'nothing', 'why': why};
  }
  final words = kinds.contains('word') ? _inOrder([for (final own in points) [for (final (at, _) in own) at as String]]) : const <String>[];
  final places = {for (final (i, word) in words.indexed) word: i};
  List<List<num?>> placed(List<(Object, List<num?>)> own, {required bool isBand}) {
    final all = [
      for (final (at, values) in own) [at is String ? places[at] : at as num, values.elementAtOrNull(0), if (isBand) values.elementAtOrNull(1)],
    ];
    // Two layers can have the same words in another order.
    if (words.isNotEmpty) mergeSort(all, compare: (one, other) => one[0]!.compareTo(other[0]!));
    return all;
  }

  return {
    ...about,
    'is': 'chart',
    'across': {
      'name': across,
      if (kinds.contains('word')) ...{'is': 'words', 'words': words}
      else if (kinds.contains('time')) ...{'is': 'time', 'is_day': layers.every((layer) => layer.drawn.across == 'day')}
      else ..._number,
    },
    'up': {'name': null, ..._number},
    'series': [for (final layer in layers) {'name': layer.name, 'colour': layer.colour}],
    'marks': [
      for (final (i, layer) in layers.indexed)
        {
          'is': switch (layer.way) { 'band' => 'area', 'points' => 'dots', final way => way },
          'series': i,
          'points': placed(points[i], isBand: layer.way == 'band'),
        },
    ],
  };
}

const _number = {'is': 'number', 'from': null, 'to': null, 'is_whole': false};

/// Nobody may take a part for all of it.
List<String> _leftOut(List<Layered> layers) {
  final part = layers.where((layer) => layer.drawn.isPart).firstOrNull?.drawn;
  if (part == null) return [];
  return ['${inGroups((part.json['points'] as List).length)} of ${inGroups(part.allRows)} points shown'];
}

/// All words once, in an order that fits to that of every layer, if there is one.
List<String> _inOrder(List<List<String>> layers) {
  final all = <String>[];
  for (final layer in layers) {
    final known = {...all}, waiting = <String>[];
    for (final word in {...layer}) {
      if (!known.contains(word)) {
        waiting.add(word);
      } else {
        all.insertAll(all.indexOf(word), waiting);
        waiting.clear();
      }
    }
    all.addAll(waiting);
  }
  return all;
}
