import 'package:cakrawala_app/change.dart';
import 'package:cakrawala_app/deleted.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  const from = (step: 'daily', result: null);

  test('what was deleted is said with its name', () {
    expect(goneOf(Change.delete('daily'), isData: false), 'Deleted the step `daily`.');
    expect(goneOf(Change.delete('sales'), isData: true), 'Deleted the data `sales`.');
    expect(goneOf(Change.disconnect('shopping', input: 'daily', from: from), isData: false), 'Removed the wire from `daily` to `shopping`.');
  });

  test('what is not a delete has nothing to take back', () {
    expect(goneOf(Change.rename('daily', 'day'), isData: false), null);
  });

  test('what came back is said too', () {
    expect(backOf(Change.disconnect('shopping', input: 'daily', from: from)), 'The wire from `daily` to `shopping` is back.');
    expect(backOf(Change.delete('daily')), '`daily` is back.');
    expect(backOf(Change.addData(name: 'sales', data: 'a.csv')), '`sales` is back.');
  });

  test('a name with a backtick stays one name', () {
    expect(goneOf(Change.delete('a`b'), isData: false)!.split('`').length, 3);
  });
}
