import 'dart:convert';

import 'package:cakrawala_app/same.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';

void main() {
  test('what was sent twice says the same', () {
    final said = jsonEncode(cafeState().json);
    expect(sayTheSame(jsonDecode(said), jsonDecode(said)), isTrue);
  });

  test('one that is different anywhere does not', () {
    const same = {'a': [1, null, {'b': 'x'}], 'c': null};
    for (final other in const [
      {'a': [1, null, {'b': 'y'}], 'c': null}, {'a': [1, null, {'b': 'x'}, 2], 'c': null}, {'a': [1, null, {'b': null}], 'c': null}, {'a': [1, null, {'b': 'x'}]},
      {'a': [1, null, {'b': 'x'}], 'd': null}, {'a': [1, false, {'b': 'x'}], 'c': null}, {'a': {'0': 1}, 'c': null}, [same], null, 'a',
    ]) {
      expect((sayTheSame(same, other), sayTheSame(other, same)), (false, false), reason: '$other');
    }
  });
}
