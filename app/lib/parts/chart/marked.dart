// Marked words of a text and marked places in an image: what the pointer finds, and how somebody
// wants them to look. Knows nothing of widgets.

import '../../core/door.dart';
import 'figure.dart';
import 'look.dart';
import 'numbers.dart';
import 'paper.dart';
import 'sheet.dart';
import 'words.dart';

/// The longest words above what a mark says.
const _longest = 60;
String _short(String words) => words.length > _longest ? '${words.substring(0, _longest).trimRight()}…' : words;

List<Fact> _rowsOf(Tagged mark, List<Series> series, String kind) =>
    [if (kind != '') fact(kind, series[mark.series].name, inkOf(series[mark.series].colour)), ...factsOf(mark.said)];

List<String> keysOfText(MarkedText text) => [for (final (i, piece) in text.pieces.indexed) if (piece.mark != null) keyOf(i)];

Told? tellText(MarkedText text, String key) {
  final at = int.parse(key), pieces = text.pieces;
  if (at >= pieces.length) return null;
  final (text: words, :mark) = pieces[at];
  return mark == null ? null : (head: _short(words), rows: _rowsOf(mark, text.series, text.kind));
}

/// An image says what it is, unless its marks do.
List<String> keysOfImages(Photos all) => [
  for (final (i, image) in all.images.indexed)
    if ((image.lines?.length ?? 0, image.places.length) case (final lines, final places))
      if (lines + places == 0) keyOf(i) else for (var at = 0; at < (lines > 0 ? lines : places); at++) keyOf(i, at),
];

Told? tellImages(Photos all, String key) {
  final [index, ...rest] = key.split('-').map(int.parse).toList();
  final images = all.images;
  if (index >= images.length) return null;
  final image = images[index], at = rest.firstOrNull;
  if (at == null) return (head: image.name, rows: [...factsOf(image.said), if (image.file != null && image.file != image.name) fact('File', image.file!)]);
  final lines = image.lines ?? const [], places = image.places;
  if (at < lines.length) return (head: all.series[lines[at].series].name, rows: [fact('Length', lengthWords(all, lines[at].value)), ...factsOf(lines[at].said)]);
  if (at >= places.length) return null;
  return (head: all.series[places[at].series].name, rows: [...factsOf(places[at].said), fact('Size', _sizeWords(places[at], all.unit))]);
}

/// `416 µm`.
String lengthWords(Photos all, double value) => '${numberWords(value)}${all.measure == null ? '' : ' ${all.measure!.unit}'}';

String _sizeWords(ImagePlace place, String unit) {
  final wide = place.right - place.left, high = place.bottom - place.top;
  if (unit == 'pixels') return '${numberWords(wide)} × ${numberWords(high)} pixels';
  return '${numberWords(wide * 100)}% × ${numberWords(high * 100)}% of the image';
}

/// What stands at a mark: `cup 97%`.
String tagOf(Tagged mark, List<Series> all) => [all[mark.series].name, for (final one in mark.said) valueWords(one.value)].join(' ');

/// The largest first, so that a small one inside of it can still be found.
List<({ImagePlace place, int at})> largestFirst(Photo image) {
  double size(ImagePlace place) => (place.right - place.left) * (place.bottom - place.top);
  return inOrder([for (final (at, place) in image.places.indexed) (place: place, at: at)], (one, other) => size(other.place).compareTo(size(one.place)));
}

/// With other names and colours. What is not there ends in `missed`.
({Json figure, List<String> known}) styledMarks(Json figure, ChartLook look, Set<String> missed) {
  final series = Chart(figure).series, images = figure['images'] == null ? const <Photo>[] : Photos(figure).images, names = look.names, colours = look.colours;
  // The files are not names that anybody gave.
  final known = {for (final one in series) one.name, for (final one in images) if (one.places.isEmpty && (one.lines ?? const []).isEmpty) one.name};
  missed.addAll([...names.keys, ...colours.keys].where((name) => !known.contains(name)));
  return (
    known: known.toList(),
    figure: {
      ...figure, 'legend': ?look.legend,
      'series': [for (final one in series) {...one.json, 'name': names[one.name] ?? one.name, 'colour': ?colours[one.name]}],
      if (figure['images'] != null) 'images': [for (final one in images) {...one.json, 'name': names[one.name] ?? one.name}],
    },
  );
}
