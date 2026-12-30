import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/history/history.dart';
import 'package:cakrawala_app/history/then.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'said.dart';

void main() {
  testWidgets('the views of a run have its results', (tester) async {
    final all = allSaid(), bed = bedWith(all), week = ((all['offerState'] as Json)['views'] as List).first as Json;
    final then = Then({...all['then'] as Json, 'views': [week, {...week, 'name': 'other', 'title': 'Other', 'cards': [{'title': hostile, 'mistake': {'line': 3, 'message': 'no step called gone'}}]}]});
    await show(tester, TabBody(server: bed.server, child: ViewsThen(state: then, cardOf: wordsOnCard)));
    // `1` is the run that they are from.
    expect(wordsIn(tester), contains('Cups: total, All cups (1)'));
    tester.widget<PickList>(find.byType(PickList)).onPick('other');
    await tester.pumpAndSettle();
    expect(wordsIn(tester), contains(hostile));
    expect(wordsIn(tester), contains('Line 3: no step called gone.'));
    await show(tester, TabBody(server: bed.server, child: ViewsThen(state: Then({...then.json, 'views': <Json>[]}), cardOf: wordsOnCard)));
    expect(wordsIn(tester), 'There was no view in this run.');
  });

  testWidgets('what stands in an earlier run asks for that run', (tester) async {
    final all = allSaid(), bed = bedWith(all);
    await show(tester, Here(server: bed.server, child: InThen(state: Then(all['then'] as Json), child: Builder(builder: (context) => Text('${Here.of(context).past}')))));
    expect(find.text('1'), findsOneWidget);
  });
}
