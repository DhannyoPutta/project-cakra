// Gives a card with a chart to the user as a file. It is made here, so nothing leaves the computer.

import 'dart:convert';
import 'dart:typed_data';

import '../../core/door.dart';
import 'numbers.dart';

/// `does` is `picture`, `drawing` or `numbers`.
const saveWays = [
  (does: 'picture', words: 'Save as picture (PNG)'),
  (does: 'drawing', words: 'Save as drawing (SVG)'),
  (does: 'numbers', words: 'Save its numbers (CSV)'),
];

/// So many pixels of the file for one of the app, so that it is sharp in print too.
const sharp = 3.0;

/// Where a file goes. The app asks the user, and writes it. Nothing happens if they do not want it.
abstract interface class Files {
  Future<void> give(String name, Uint8List bytes);
}

/// The card as it shows, made only when somebody wants it: a picture, `sharp` times as large, or a
/// drawing as SVG (`drawing.dart`).
typedef Shot = ({Future<Uint8List?> Function() picture, Future<String> Function() drawing});

/// `figure` is what the chart shows, with the look that it has. Nothing if it was saved, or why not.
Future<String?> save(Files files, {required String title, required String way, required Json? figure, required Shot shot}) async {
  final name = nameOf(title);
  try {
    switch (way) {
      case 'numbers':
        final numbers = figure == null ? null : numbersOf(figure);
        if (numbers == null) return 'This card has no numbers to save.';
        // Without the mark at the beginning, some programs read other letters than there are.
        await files.give('$name.csv', utf8.encode('\uFEFF$numbers'));
      case 'drawing':
        await files.give('$name.svg', utf8.encode(await shot.drawing()));
      default:
        final picture = await shot.picture();
        if (picture == null) return 'There is no picture of it now. Save it as a drawing instead.';
        await files.give('$name.png', picture);
    }
    return null;
  } on Object catch (error) {
    return wordsOf(error);
  }
}

final _other = RegExp(r'[^\p{L}\p{M}\p{N}]+', unicode: true), _ends = RegExp(r'^-+|-+$');

/// One that every system can write.
String nameOf(String title) {
  final words = title.replaceAll(_other, '-').replaceAll(_ends, '');
  final name = String.fromCharCodes(words.runes.take(60)).toLowerCase();
  return name.isEmpty ? 'chart' : name;
}
