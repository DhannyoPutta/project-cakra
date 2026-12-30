import 'package:cakrawala_app/knobs/opened.dart';
import 'package:flutter_test/flutter_test.dart';

import '../answers.dart';

void main() {
  test('a card opens and folds, keeps that with another name, and the core hears of each', () async {
    final server = Answers(onPost: (_, _) => throw 'nobody is there'), opened = Opened(server, ['many']), first = opened.names;
    opened
      ..turn('forecast')
      ..rename('forecast', 'outlook')
      ..rename('nobody', 'somebody')
      ..turn('many');
    expect([opened.names, first], [{'outlook'}, {'many'}]);
    await pumpEventQueue();
    expect([for (final (path, body) in server.posts) '$path $body'], ['/cards {open: [many, forecast]}', '/cards {open: [many, outlook]}', '/cards {open: [outlook]}']);
  });
}
