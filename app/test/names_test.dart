import 'package:cakrawala_app/names.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('a mistake in the project file is told in the words of the board, and names stay', () {
    expect(onBoard('node `forecast` needs `dayly`, but no node has that name'), 'Step `forecast` needs `dayly`, but no step has that name');
    expect(onBoard('`node` cannot be a node name'), '`node` cannot be a step name');
    expect(onBoard('these nodes wait for each other: a → b'), 'These steps wait for each other: a → b');
  });
}
