// How the values of a table are shown.

import 'package:cakrawala_app/panel/kinds.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('numbers in a table have separators, unless they are names', () {
    const all = [
      ('visitors', 'BIGINT', '2172126', '2,172,126'),
      ('revenue', 'DECIMAL(9,2)', '-12345.10', '-12,345.10'),
      ('year', 'INTEGER', '2026', '2026'),
      ('postcode', 'VARCHAR', '10115', '10115'),
      ('id', 'BIGINT', '10001', '10001'),
      ('customer_id', 'BIGINT', '10001', '10001'),
      ('customerId', 'BIGINT', '10001', '10001'),
      ('paid', 'BIGINT', '10001', '10,001'),
      ('very small', 'DOUBLE', '1e-20', '1e-20'),
    ];
    for (final (name, type, value, words) in all) {
      expect(cellWords(value, name: name, type: type), words, reason: name);
    }
  });
}
