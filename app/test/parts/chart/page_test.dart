// Holds the charts against what the page made of the same figures. The figures of `page.json` came
// from the core, one for each part, with many looks and sizes.

import 'dart:convert';
import 'dart:io';

import 'package:cakrawala_app/core/door.dart';
import 'package:flutter_test/flutter_test.dart';

import 'plotted.dart';

void main() {
  final all = (jsonDecode(File('test/parts/chart/page.json').readAsStringSync()) as List).cast<Json>();

  for (final (is_, name) in const [('plot', 'everything is where the page has it'), ('look', 'a look changes what it changes on the page'), ('closer', 'a closer look has the same marks')]) {
    test(name, () {
      final own = [for (final one in all) if (one['is'] == is_) one];
      expect(own, isNotEmpty);
      for (final one in own) {
        expect(differenceOf(answerOf(one), one['out'], ''), isNull, reason: '${one['from'] ?? jsonEncode(one['look'])}');
      }
    });
  }

  test('a number that is a little wrong is found', () {
    final one = all.firstWhere((one) => one['is'] == 'plot' && one['out'] is Map);
    final out = jsonDecode(jsonEncode(one['out'])) as Json;
    (out['labels'] as List).first['x'] += 0.01;
    expect(differenceOf(answerOf(one), out, ''), contains('labels[0].x'));
  });
}
