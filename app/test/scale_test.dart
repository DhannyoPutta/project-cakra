import 'package:cakrawala_app/scale.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';

Step step(String name, num bytes, String grade, {String by = 'plan'}) => Step({
  ...cafeState().steps!.first.json, 'name': name,
  'weight': {'words': grade, 'grade': grade, 'bytes': bytes, 'work': 'some', 'mostly': null, 'by': by},
});

void main() {
  test('the grades fill the whole line', () {
    expect([for (final band in bands) band.grade], ['light', 'medium', 'heavy', 'extreme']);
    expect(bands.fold(0.0, (sum, band) => sum + band.width), closeTo(1, 1e-9));
  });

  test('a mark stands in the part of its grade, also at its very beginning', () {
    const begins = [0, 1e9, 1e11, 1e13];
    final marks = marksOf([for (final (i, band) in bands.indexed) step(band.grade, begins[i], band.grade)], null);
    var from = 0.0;
    for (final (i, band) in bands.indexed) {
      expect(marks[i].at, closeTo(from, 1e-9), reason: marks[i].name);
      from += band.width;
    }
  });

  test('a mark never leaves the line', () {
    expect([for (final mark in marksOf([step('none', 0, 'light'), step('huge', 1e30, 'extreme')], null)) mark.at], [0, 1]);
  });

  test('a guess is known as one, and the heaviest lies on top', () {
    final big = step('big', 1e12, 'heavy', by: 'guess');
    final marks = marksOf([big, step('small', 1e4, 'light'), Step({...big.json, 'name': 'unknown', 'weight': null})], 'big');
    expect([for (final mark in marks) (mark.name, mark.isGuess, mark.isHeaviest)], [('small', false, false), ('big', true, true)]);
  });
}
