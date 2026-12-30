import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/marked.dart';
import 'package:cakrawala_app/parts/chart/measures.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart' show looked, said, series;
import 'plotted.dart';

const Json more = {'about': '', 'left_out': <String>[], 'now': <Json>[]};
List<Json> sure(num percent) => [said('sure', {'percent': percent})];
final marks = [series('Drink'), series('Place', 'orange')];
final Json text = {
  'is': 'text', 'series': marks, 'kind': 'kind', ...more,
  'pieces': [
    {'text': 'A '}, {'text': 'tea', 'mark': {'series': 0, 'said': sure(97.5)}}, {'text': ' at the '}, {'text': 'h' * 80, 'mark': {'series': 1, 'said': <Json>[]}},
  ],
};
final Json alone = {
  'file': 'more/a.png', 'name': 'a.png', 'said': <Json>[],
  'places': [
    {'left': 10, 'top': 10, 'right': 20, 'bottom': 15, 'series': 0, 'said': sure(90)}, {'left': 0, 'top': 0, 'right': 100, 'bottom': 50, 'series': 1, 'said': <Json>[]},
  ],
};
final Json images = {'is': 'images', 'series': marks, 'kind': 'label', 'of': 'photos', 'unit': 'pixels', 'images': [alone], ...more};
final Json grid = {
  'is': 'images', 'series': <Json>[], 'kind': '', 'of': 'photos', 'unit': 'pixels', ...more,
  'images': [{'file': 'more/a.png', 'name': 'cup', 'said': sure(90), 'places': <Json>[]}],
};
final lines = [
  {'x1': 0, 'y1': 50, 'x2': 200, 'y2': 50, 'value': 310, 'series': 0, 'said': [said('Pixels', {'rows': 200})]},
  {'x1': 140, 'y1': 40, 'x2': 140, 'y2': 70, 'value': 46.5, 'series': 1, 'said': <Json>[]},
];
final Json measured = {
  'is': 'images', 'series': [series('Longest', 'orange'), series('Others')], 'kind': 'line', 'of': 'photo', 'unit': 'pixels', 'measure': {'each': 1.55, 'unit': 'µm'}, ...more,
  'images': [{...alone, 'file': null, 'places': <Json>[], 'lines': lines}],
};

Json textSays(String key) => toldOf(tellText(MarkedText(text), key)!);
Json imageSays(Json images, String key) => toldOf(tellImages(Photos(images), key)!);

void main() {
  test('each marked word says what it is', () {
    expect(keysOfText(MarkedText(text)), ['1', '3']);
    expect(textSays('1'), {
      'head': 'tea', 'rows': [{'name': 'kind', 'words': 'Drink', 'colour': 'seriesBlue'}, {'name': 'sure', 'words': '97.5%'}],
    });
    expect(textSays('3')['head'], '${'h' * 60}…');
    expect(tellText(MarkedText(text), '0'), null);
  });

  test('a place in an image says how large it is, and an image without one what it is', () {
    expect(keysOfImages(Photos(images)), ['0-0', '0-1']);
    expect(imageSays(images, '0-0'), {'head': 'Drink', 'rows': [{'name': 'sure', 'words': '90%'}, {'name': 'Size', 'words': '10 × 5 pixels'}]});
    final Json shares = {
      ...images, 'unit': 'shares',
      'images': [{...alone, 'places': [{'left': 0.25, 'top': 0, 'right': 0.5, 'bottom': 0.1, 'series': 0, 'said': <Json>[]}]}],
    };
    expect(imageSays(shares, '0-0')['rows'], [{'name': 'Size', 'words': '25% × 10% of the image'}]);
    expect(keysOfImages(Photos(grid)), ['0']);
    expect(imageSays(grid, '0'), {'head': 'cup', 'rows': [{'name': 'sure', 'words': '90%'}, {'name': 'File', 'words': 'more/a.png'}]});
    expect(tellImages(Photos(images), '7-0'), null);
    expect(tagOf(Photo(alone).places.first, Photos(images).series), 'Drink 90%');
  });

  test('a small place is drawn above the large one around it', () {
    expect(largestFirst(Photo(alone)).map((one) => one.at), [1, 0]);
  });

  test('names and colours of the marks can be other ones, and a wrong name is said', () {
    final got = looked(text, {'names': {'Drink': 'To drink'}, 'colours': {'Place': '#c58af9', 'Foood': 'blue'}, 'legend': 'none'});
    expect(got['series'], [series('To drink'), series('Place', '#c58af9')]);
    expect(got['legend'], 'none');
    expect('${got['left_out']}', contains('Foood'));
    final named = looked(grid, {'names': {'cup': 'Cup'}});
    expect(Photos(named).images.first.name, 'Cup');
    expect(named['left_out'], isEmpty);
  });

  test('lines over an image have their numbers where there is room, and a bar has a round length', () {
    const size = (wide: 400.0, high: 300.0), own = (each: 1.55, unit: 'µm');
    final (:all, :bar) = measuresOf(lines.map(Measured.new).toList(), own, 200, size, night);
    expect(all[0].path, 'M0,25L100,25M0,19.5L0,30.5M100,19.5L100,30.5');
    expect(all[0].tag!.words, '310');
    expect(all[0].tag!.box.y, 15);
    // It is short, and the other number is on it, so its own one stands beside it.
    expect(all[1].tag!.words, '46.5');
    expect(all[1].tag!.box.x, greaterThan(70));
    expect(bar!.words, '100 µm');
    expect(bar.to - bar.from, closeTo(100 / 1.55 * 0.5, 0.01));
    expect(bar.box.x + bar.box.wide <= 200 && bar.box.y + bar.box.high <= 150, isTrue);
    expect(measuresOf(lines.map(Measured.new).toList(), (each: 1, unit: 'w' * 3000), 200, size, night).bar!.words.length, lessThan(30));
    expect(measuresOf(lines.map(Measured.new).toList(), own, 40, size, night).bar, null);
    final crowd = List.filled(200, Measured(lines.first));
    expect(measuresOf(crowd, null, 200, size, night).all.where((one) => one.tag != null), hasLength(1));
  });

  test('a line says how long it is', () {
    expect(keysOfImages(Photos(measured)), ['0-0', '0-1']);
    expect(imageSays(measured, '0-0'), {'head': 'Longest', 'rows': [{'name': 'Length', 'words': '310 µm'}, {'name': 'Pixels', 'words': '200'}]});
    expect(tellImages(Photos(measured), '0-7'), null);
    final other = looked(measured, {'names': {'Longest': 'Crack'}, 'colours': {'Crack': 'teal'}});
    expect(Photos(other).series.first.name, 'Crack');
    expect('${other['left_out']}', contains('Crack'));
  });
}
