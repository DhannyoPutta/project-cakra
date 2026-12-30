import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/state.dart' show Step;
import 'package:cakrawala_app/views/layers.dart';
import 'package:cakrawala_app/views/viewing.dart';
import 'package:cakrawala_app/views/views.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'core_with_answers.dart';

final steps = cafeState().steps!;
Shows card(Json some) => nothingShown.changed(some);
Shown inFile(Json some, [int line = 1]) => Shown({...card(some).json, 'line': line, 'mistake': null});
Json view(String name, List<Shown> cards, {String version = 'v1'}) => {'name': name, 'title': null, 'version': version, 'mistake': null, 'cards': cards};
Json layer({String way = 'line', List<String> columns = const ['cups'], String from = 'daily', String? name}) =>
    {'way': way, 'columns': columns, 'from': from, 'name': name, 'colour': null};

/// The step as it is, with other values for these fields.
Step changed(Step step, Json fields) => Step({...step.json, ...fields});

void main() {
  test('each place on a card offers what fits', () {
    expect(sourcesFor('table', steps), ['sales', 'daily', 'forecast.cups', 'shopping']);
    expect(sourcesFor('value', steps), ['sales', 'daily', 'forecast.busiest', 'forecast.cups', 'shopping']);
    expect(sourcesFor('picture', steps), ['chart']);
    // A drawing in SVG can hold a program, so it is no image for a part.
    List<Step> typed(String type) => [
      for (final step in steps) step.name == 'chart' ? changed(step, {'results': [for (final one in step.results) {...one.json, 'type': type}]}) : step,
    ];
    expect([for (final all in [steps, typed('folder'), typed('svg')]) sourcesFor('images', all)], [['chart'], ['chart'], <String>[]]);
  });

  test('a large value is a value or a table with only one', () {
    Found value(String from, [List<Step>? of]) => valueOf(sourceOf(from, of ?? steps)!);
    final busiest = steps.firstWhere((step) => step.name == 'forecast').looks.first;
    expect(value('forecast.busiest'), (is_: 'value', words: busiest.value));
    expect(value('daily').is_, 'wrong');
    expect(value('daily', [for (final step in steps) changed(step, {'looks': <Object>[], 'rows': null})]).is_, 'soon');
    expect(sourceOf('nobody', steps), null);
    expect(stepIn('forecast.cups'), 'forecast');
  });

  test('a result from an earlier run is there, and one that never ran is not', () {
    final (:step, :result) = sourceOf('daily', steps)!;
    bool as(bool isNow, bool isOld) =>
        isThere((step: changed(step, {'results': [{...step.results.first.json, 'is_there': isNow, 'is_old': isOld}]}), result: result));
    expect([as(true, false), as(false, true), as(false, false)], [true, true, false]);
  });

  test('charts are read again when a result can be another one', () {
    final daily = stepOf(cafeState(), 'daily'), sales = stepOf(cafeState(), 'sales');
    expect(versionOf(daily, 1), versionOf(daily, 2));
    expect(versionOf(sales, 1), isNot(versionOf(sales, 2)));
    expect(versionOf(daily, 1), isNot(versionOf(changed(daily, {'standing': {...daily.standing.json, 'ran_at': 1}}), 1)));
  });

  test('a new chart begins with time and the first number', () {
    const columns = <Column>[(name: 'id', type: 'BIGINT'), (name: 'day', type: 'DATE'), (name: 'cups', type: 'HUGEINT')];
    expect(firstColumns(columns), (across: 'day', number: 'id'));
    expect(firstColumns(columns.sublist(2)), (across: 'cups', number: 'cups'));
    expect(firstColumns([(name: 'who', type: 'VARCHAR')]), (across: 'who', number: null));
  });

  test('what nobody finished does not go into the file', () {
    final half = card({'title': ' ', 'across': 'day', 'rows': 5, 'draw': [layer(name: ' '), layer(way: 'band', name: ' '), layer(columns: [''])]});
    expect(finished(half).json, card({'across': 'day', 'draw': [layer()]}).json);
    expect(saysNothing(finished(card({'title': 'a', 'note': 'b', 'across': 'day'}))), isTrue);
    expect(saysNothing(finished(card({'text': 'a'}))), isFalse);
  });

  test('a card is found again after somebody changed the file', () {
    final a = inFile({'text': 'a'}), b = inFile({'text': 'b'}), c = inFile({'text': 'c'});
    expect(placeOfCard([a, b], 1, b), 1);
    expect(placeOfCard([c, a, b], 1, b), 2);
    expect(placeOfCard([a, c], 1, b), null);
    expect(placeOfCard([c, b, b], 0, b), null, reason: 'nobody knows which one');
  });

  test('two versions of a page show only what is different', () {
    final a = inFile({'title': 'one', 'value': 'a'}), b = inFile({'title': 'one', 'value': 'b'}), c = inFile({'title': 'two', 'text': 'c'});
    final d = inFile({'title': 'two', 'text': 'd'}), e = inFile({'title': 'one', 'value': 'e'});
    expect(differing([a, b], [b, a]), isEmpty);
    // Two cards can have one title. The one that stayed is not taken for the earlier one.
    expect(differing([a, b], [b, e]), [(before: a, now: e)]);
    expect(differing([c], [d, a]), [(before: c, now: d), (before: null, now: a)]);
    expect(differing([a, c], []), [(before: a, now: null), (before: c, now: null)]);
  });

  test('all that a card shows is known by name', () {
    expect(usedBy(card({'value': 'forecast.busiest', 'table': 'daily', 'draw': [layer(), layer()]})), ['forecast.busiest', 'daily']);
    expect(usedBy(card({'style': 'forecast.look'})), ['forecast.look']);
    expect(usedBy(card({'style': {'grid': true}})), isEmpty);
  });

  test('a column that somebody wrote is never replaced on its own', () {
    const known = <Column>[(name: 'day', type: 'DATE'), (name: 'cups', type: 'BIGINT'), (name: 'high', type: 'BIGINT')];
    List<String> filled(List<String> columns, {String way = 'line', bool isOther = false}) =>
        fillColumns(Layer(layer(way: way, columns: columns)), known, isOther: isOther).columns;
    expect(filled(['High']), ['High']);
    expect(filled(['gone']), ['gone']);
    expect(filled([]), ['cups']);
    expect(filled(['High'], way: 'band'), ['High', 'cups']);
    expect(filled(['low', 'high']), ['low']);
    // Somebody chose another table: what is not in it goes.
    expect(filled(['High'], isOther: true), ['High']);
    expect(filled(['gone'], isOther: true), ['cups']);
  });

  test('a part reads what its settings name, and one that compares reads two', () {
    List<String> reads(Json settings) => resultsOf(Show({'part': 'any', 'settings': settings}));
    expect(reads({'from': 'sales', 'with': 'events'}), ['sales', 'events']);
    expect(reads({'from': 'shops', 'before': 'old_menu', 'after': 'new_menu'}), ['shops']);
    expect(reads({'before': 'yesterday', 'after': 'today', 'by': 'id'}), ['yesterday', 'today']);
  });

  group('layers', () {
    Layered drawn(List<List<Object>> points, {String way = 'line', String across = 'day', String name = 'cups', int? all}) => (
      way: way, name: name, colour: 'blue',
      drawn: Drawn({'across': across, 'points': points, 'all_rows': all ?? points.length, 'is_part': all != null}),
    );
    Layered words(String all, {String way = 'line'}) => drawn([for (final (i, word) in all.split(' ').indexed) [word, [i]]], way: way, across: 'word');
    List<Object?> order(List<Layered> all) => figureOf(all, 'n')['across']['words'];

    test('become one chart with a mark for each', () {
      final figure = figureOf([drawn([[0, [3]], [1, [null]]]), drawn([[0, [1, 2]]], way: 'band'), drawn([[0, [4]]], way: 'points')], 'day');
      expect(figure['across'], {'name': 'day', 'is': 'time', 'is_day': true});
      expect(figure['marks'], [
        {'is': 'line', 'series': 0, 'points': [[0, 3], [1, null]]},
        {'is': 'area', 'series': 1, 'points': [[0, 1, 2]]},
        {'is': 'dots', 'series': 2, 'points': [[0, 4]]},
      ]);
      expect(figureOf([drawn([[0, [1]]], across: 'time'), drawn([[0, [1]]])], 'n')['across']['is_day'], isFalse);
      expect(figureOf([drawn([[2, [1]]], across: 'number')], 'n')['across']['is'], 'number');
    });

    test('that do not fit say so', () {
      final figure = figureOf([drawn([[0, [1]]]), drawn([['a', [1]]], way: 'bars', across: 'word')], 'n');
      expect(figure['is'], 'nothing');
      expect(figure['why'], contains('do not fit'));
    });

    test('are never taken for all of the points if they are a part', () {
      expect(figureOf([drawn([[0, [3]]], all: 5000)], 'day')['left_out'], ['1 of 5,000 points shown']);
    });

    test('with words stand in the order of both', () {
      expect(order([words('Feb Mar'), words('Jan Feb Mar')]), ['Jan', 'Feb', 'Mar']);
      expect(order([words('Mon Tue'), words('Sat Sun')]), ['Mon', 'Tue', 'Sat', 'Sun']);
      expect(order([words('a d'), words('a b c d e')]), ['a', 'b', 'c', 'd', 'e']);
      // If they do not agree, no line goes backwards.
      expect(figureOf([words('a b c'), words('c b a')], 'n')['marks'][1]['points'], [[0, 2], [1, 1], [2, 0]]);
    });
  });

  group('working on views', () {
    late MadeUp core;
    late Viewing viewing;
    late List<String> said;
    final a = inFile({'text': 'a'}), b = inFile({'text': 'b'}, 5);
    setUp(() {
      core = MadeUp((path, body) => {'view': (body as Json)['view'] ?? 'new'});
      said = [];
      viewing = Viewing(core.server, [View(view('one', [a, b])), View(view('two', []))], say: said.add);
    });

    test('the first view is open, and stays so if another one comes before it', () {
      expect(viewing.shown!.name, 'one');
      viewing.views = [View(view('before', [])), View(view('one', []))];
      expect(viewing.shown!.name, 'one');
      viewing.views = [View(view('before', []))];
      expect(viewing.shown!.name, 'before');
      viewing.views = [];
      expect(viewing.shown, null);
    });

    test('a new view opens', () async {
      expect(await viewing.addView('New'), null);
      expect(core.asked.single.$1, '/api/at/4/views');
      expect(core.asked.single.$2, {'do': 'add_view', 'title': 'New'});
      viewing.views = [...viewing.views, View(view('new', []))];
      expect(viewing.shown!.name, 'new');
    });

    test('a card is written until it is saved, also after the file changed above it', () async {
      var heard = 0;
      viewing.addListener(() => heard++);
      final one = viewing.shown!;
      viewing.begin(one, 1);
      viewing.write((shows) => shows.changed({'text': 'c', 'title': ' '}));
      expect(viewing.draft!.shows.text, 'c');
      viewing.pick('two');
      expect(viewing.draft, null, reason: 'it belongs to the other view');
      viewing.pick('one');
      final next = View(view('one', [inFile({'text': 'x'}), a, b], version: 'v2'));
      viewing.views = [next];
      expect(await viewing.save(next), null);
      expect(core.asked.single.$2, {'do': 'set_card', 'view': 'one', 'version': 'v2', 'at': 2, 'shows': card({'text': 'c'}).json});
      expect(viewing.draft, null);
      expect(heard, greaterThan(4));
    });

    test('a card that changed in the file is not written over', () async {
      viewing.begin(viewing.shown!, 1);
      expect(await viewing.save(View(view('one', [a]))), contains('changed in the file'));
      expect(core.asked, isEmpty);
      expect(viewing.draft, isNotNull);
    });

    test('a no keeps the card and says why, and one after the end tells nobody', () async {
      core.answer = (_, _) => throw const Refusal('trouble', 'The disk is full');
      viewing.begin(viewing.shown!, null);
      viewing.write((shows) => shows.changed({'text': 'c'}));
      expect(await viewing.save(viewing.shown!), 'The disk is full');
      expect(viewing.draft, isNotNull);
      expect(viewing.isSending, isFalse);
      await viewing.deleteCard(viewing.shown!, 0);
      expect(said, ['The disk is full']);
      final last = viewing.deleteView(viewing.shown!);
      viewing.dispose();
      await last;
      expect(said.length, 1);
    });
  });
}
