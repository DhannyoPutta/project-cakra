// What a table says about the files of a folder, one value for each file. Knows nothing of widgets.

import '../../core/door.dart';
import '../../core/things.dart';
import '../../parts/chart/words.dart' show numberWords;

/// One column, by the place of the file in the list. A file without a row has nothing.
class Column {
  const Column.numbers(this.name, List<double?> this.numbers) : words = null, at = null;
  const Column.words(this.name, List<String> this.words, List<int?> this.at) : numbers = null;

  final String name;
  final List<double?>? numbers;

  /// Each word once, and which one each file has.
  final List<String>? words;
  final List<int?>? at;

  bool get isNumber => numbers != null;

  String? wordOf(int thing) => switch (at?[thing]) { null => null, final at => words![at] };

  /// To read it.
  String? shownOf(int thing) => isNumber ? switch (numbers![thing]) { null => null, final number => numberWords(number) } : wordOf(thing);
}

/// All that one table says.
class Told {
  Told({required this.from, required this.columns, required this.lost, required this.again, required this.hasMore, Set<int> things = const {}}) : _things = things;

  /// The folders in which the files are say something too.
  static Column? folders(List<String> names) {
    final words = <String>[], known = <String, int>{};
    final at = <int?>[
      for (final name in names)
        switch (name.lastIndexOf('/')) {
          < 0 => null,
          final end => known.putIfAbsent(name.substring(0, end), () {
            words.add(name.substring(0, end));
            return words.length - 1;
          }),
        },
    ];
    return words.isEmpty ? null : Column.words(folder, words, at);
  }

  static const folder = 'folder';

  factory Told.of(Telling from, Json said, int many) {
    final things = (said['things'] as List).cast<int>();
    List<T?> spread<T>(List<Object?> values, T Function(Object value) of) {
      final all = List<T?>.filled(many, null);
      for (final (i, thing) in things.indexed) {
        if (values[i] case final value?) all[thing] = of(value);
      }
      return all;
    }

    return Told(
      things: things.toSet(), from: from, lost: said['lost'], again: said['again'], hasMore: said['has_more'],
      columns: [
        for (final one in (said['columns'] as List).cast<Json>())
          one['numbers'] != null
              ? Column.numbers(one['name'], spread(one['numbers'], (value) => (value as num).toDouble()))
              : Column.words(one['name'], (one['words'] as List).cast(), spread(one['at'], (value) => value as int)),
      ],
    );
  }

  final Telling from;
  final List<Column> columns;

  /// The files that have a row in it.
  final Set<int> _things;
  bool has(int thing) => _things.contains(thing);
  int get many => _things.length;

  /// Rows that name no file, and those that name one for the second time.
  final int lost, again;
  final bool hasMore;
}

/// Two columns that say the same kind of thing about each file: what it is, and what a model says.
typedef Pair = ({Column truth, Column guess});

final _guesses = RegExp('guess|pred|model|output|said|answer', caseSensitive: false);

/// Whether a column with this name has what a model says.
bool isGuess(String name) => _guesses.hasMatch(name);

/// The first two columns that can be compared, or nothing. They have the same words, or most of them.
Pair? pairIn(List<Column> columns) {
  final words = [for (final one in columns) if (!one.isNumber && one.words!.length > 1 && one.words!.length <= 2000) one];
  for (final guess in words.where((one) => isGuess(one.name))) {
    for (final truth in words) {
      if (truth == guess || isGuess(truth.name)) continue;
      final there = {for (final word in truth.words!) lastOf(word)};
      if (guess.words!.where(there.contains).length * 2 >= guess.words!.length) return (truth: truth, guess: guess);
    }
  }
  return null;
}

/// The file or the folder without what it is in.
String lastOf(String name) => name.substring(name.lastIndexOf('/') + 1);

/// Whether the guess is another one. Nothing if one of both is not known.
bool? isWrong(Pair pair, int thing) {
  final truth = pair.truth.wordOf(thing), guess = pair.guess.wordOf(thing);
  return truth == null || guess == null ? null : lastOf(truth) != lastOf(guess);
}
