// The charts of the canvas: their cards and wires, which parts fit a result, and what one can do
// with them.

import 'dart:async';

import 'package:cakrawala_app/charts/charting.dart';
import 'package:cakrawala_app/charts/charts.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/state.dart' show Step;
import 'package:cakrawala_app/views/making.dart';
import 'package:cakrawala_app/views/views.dart';
import 'package:flutter/widgets.dart' show Size;
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'core_with_answers.dart';

View chart(String name, Json shows, {Json? mistake, String version = '1'}) => View({
  'name': name, 'title': null, 'version': version, 'mistake': mistake,
  'cards': [if (mistake == null) {...nothingShown.json, ...shows, 'line': 1, 'mistake': null}],
});
Json show(String part, Json settings) => {'show': {'part': part, 'settings': settings}};
Json setting(String name, String is_, {bool isNeeded = true}) => {'name': name, 'about': '', 'takes': {'is': is_}, 'is_needed': isNeeded};
PartKind part(String name, List<Json> settings, {bool hasTable = true}) => PartKind({
  'name': name, 'title': name.replaceAll('_', ' '), 'group': 'Some', 'about': '', 'settings': [if (hasTable) setting('from', 'table'), ...settings],
});
final parts = [
  part('box_plot', [setting('of', 'numbers'), setting('by', 'column', isNeeded: false)]),
  part('line_chart', [setting('across', 'column'), setting('of', 'numbers')]),
  part('histogram', [setting('of', 'numbers')]),
  part('bubble_chart', [setting('across', 'column'), setting('of', 'numbers'), setting('size', 'numbers')]),
  part('progress_bar', [setting('of', 'numbers'), setting('goal', 'number')]),
  part('table_diff', [setting('before', 'table'), setting('after', 'table'), setting('by', 'column')], hasTable: false),
  part('image_grid', [setting('images', 'images')], hasTable: false),
];
const day = (name: 'day', type: 'DATE'), cups = (name: 'cups', type: 'INTEGER'), shop = (name: 'shop', type: 'VARCHAR');
const table = (name: 'daily', is_: 'table');
List<String> names(List<Fit> fits) => [for (final fit in fits) fit.part.name];
Fit fitOf(List<Fit> fits, String name) => fits.firstWhere((fit) => fit.part.name == name);

void main() {
  final steps = cafeState().steps!;
  final line = chart('cups', show('line_chart', {'from': 'daily', 'across': 'date', 'of': 'cups'}));

  test('a chart has a wire from each result that it draws, and none twice', () {
    expect(wiresOfCharts([line], steps), [(from: 'daily', result: 'output', to: 'chart-cups', input: null, label: null)]);
    final both = chart('both', {...show('table_diff', {'before': 'daily', 'after': 'forecast.cups', 'by': 'date'}), 'table': 'daily'});
    expect([for (final wire in wiresOfCharts([both], steps)) '${wire.from}.${wire.result}'], ['daily.output', 'forecast.cups']);
    expect(stepOfChart(both, steps), 'daily');
    // Neither a mistake nor a step that is gone has one.
    final gone = chart('old', {'table': 'gone'});
    expect(wiresOfCharts([chart('bad', {}, mistake: {'line': 1, 'message': 'no'}), gone], steps), isEmpty);
    expect(stepOfChart(gone, steps), null);
    expect(cardIn(View({...line.json, 'cards': <Object>[]})).wrong!.message, 'this file is empty');
  });

  test('without a title, a chart is called what it is', () {
    final roc = PartKind({...part('roc_curve', []).json, 'title': 'ROC curve'});
    expect(titleOfChart(chart('one', {'title': 'Mine', ...show('roc_curve', {})}), [roc]), 'Mine');
    expect(titleOfChart(chart('one', show('roc_curve', {})), [roc]), 'ROC curve');
    expect(titleOfChart(chart('one', show('box_plot', {})), []), 'Box plot');
    expect(titleOfChart(chart('my_file', {'value': 'total'}), [roc]), 'My file');
  });

  test('a card is as high as its chart, in whole squares', () {
    expect([heightFor(181), heightFor(200)], [200, 200]);
    final [card, other] = cardsOfCharts([line, chart('new', {})], [], {'chart-cups': 260});
    expect((card.name, card.kind, card.chart), ('chart-cups', 'Line chart', const Size(300, 260)));
    expect(other.chart, const Size(300, 200));
  });

  test('the parts that show at once come first, and over time first of all a line', () {
    final fits = fitting(parts, table, '', [day, cups]);
    expect(names(fits), ['line_chart', 'histogram', 'box_plot', 'progress_bar', 'table_diff', 'bubble_chart', 'image_grid']);
    expect(fitOf(fits, 'line_chart').show.settings, {'from': 'daily', 'across': 'day', 'of': 'cups'});
    expect(isReady(fitOf(fits, 'histogram')), isTrue);
    expect(names(fitting(parts, table, '', [cups])).first, 'histogram');
  });

  test('the bars and the facts get the columns that they need besides', () {
    final either = [
      part('bar_chart', [for (final name in ['across', 'by']) setting(name, 'column', isNeeded: false)]),
      part('key_facts', [for (final name in ['name', 'of']) setting(name, 'column', isNeeded: false)]),
    ];
    Json of(List<Column> columns, int? rows, String name) => fitOf(fitting(either, table, '', columns, rows: rows), name).show.settings;
    expect(of([day, shop, cups], 9, 'bar_chart'), {'from': 'daily', 'by': 'shop', 'of': 'cups'});
    expect(of([day, cups], 9, 'bar_chart'), {'from': 'daily', 'across': 'day', 'of': 'cups'});
    expect(of([shop], 9, 'bar_chart'), {'from': 'daily', 'by': 'shop'});
    expect(of([shop, day], null, 'key_facts'), {'from': 'daily', 'name': 'shop', 'of': 'day'});
    // One row is a fact for each column.
    expect(of([shop, day], 1, 'key_facts'), {'from': 'daily'});
    expect(of([shop], 9, 'key_facts'), {'from': 'daily'});
  });

  test('a part that does not fit says why, and one that needs more asks for it', () {
    final fits = fitting(parts, table, '', [day, cups]);
    (String?, String?) said(String name) => (fitOf(fits, name).lacks, fitOf(fits, name).asks);
    expect(said('bubble_chart'), ('Needs 2 columns of numbers', null));
    expect(said('image_grid'), ('Needs images', null));
    expect(said('progress_bar'), (null, 'Goal'));
    // It could only compare the table with itself.
    expect(said('table_diff'), (null, 'After'));
    expect(isReady(fitOf(fits, 'table_diff')) || isReady(fitOf(fits, 'bubble_chart')), isFalse);
    expect(fitOf(fitting(parts, table, '', [shop]), 'histogram').lacks, 'Needs a column of numbers');
    final images = fitting(parts, (name: 'photos', is_: 'images'), 'photos', []);
    expect(names(images).first, 'image_grid');
    expect(fitOf(images, 'histogram').lacks, 'Needs a table');
  });

  test('the search finds the name first', () {
    final fits = fitting(parts, table, '', [day, cups]);
    expect(names(found(fits, 'plot box')), ['box_plot']);
    expect(found(fits, '  ').length, fits.length);
    expect(found(fits, 'nothing'), isEmpty);
  });

  test('a step inside others can be drawn too, because a chart lets it keep its result', () {
    final inside = [for (final step in steps) step.name == 'daily' ? Step({...step.json, 'standing': {...step.standing.json, 'is': 'inside'}}) : step];
    expect(drawable(inside).any((one) => one.name == 'daily'), isTrue);
    expect(sourcesFor('table', inside), isNot(contains('daily')));
  });

  group('working on charts', () {
    late MadeUp core;
    late Charting charting;
    late List<String> said;
    late List<(String, int)> gone;
    setUp(() {
      core = MadeUp((path, body) => path == '/api/parts' ? [for (final part in parts) part.json] : {'chart': 'cups', 'undo': 7});
      (said, gone) = ([], []);
      charting = Charting(core.server, [line], say: said.add, onGone: (chart, id) => gone.add((chart.name, id)));
    });

    test('the parts come from the core', () async {
      await soon();
      expect(charting.parts.length, parts.length);
    });

    test('one is made, changed and deleted', () async {
      const place = {'after': 'daily', 'before': null, 'by': [2, 0]};
      charting.begin({'table': 'daily', 'title': ''}, place);
      charting.write((shows) => shows.changed({'title': 'Days'}));
      expect(await charting.save(), (id: 'chart-cups', why: null));
      expect(core.asked.last.$1, '/api/at/4/charts');
      expect(core.asked.last.$2, {'change': {'do': 'add', 'shows': nothingShown.changed({'table': 'daily', 'title': 'Days'}).json}, 'place': place});
      expect(charting.draft, null);
      charting.change(line);
      charting.write((shows) => shows.changed({'title': 'Cups'}));
      await charting.save();
      expect((core.asked.last.$2! as Json)['change'], {'do': 'set', 'chart': 'cups', 'version': '1', 'shows': showsOf(line.cards.first).changed({'title': 'Cups'}).json});
      await charting.delete(line);
      expect(gone, [('cups', 7)]);
      expect(said, isEmpty);
    });

    test('one that changed in the file, or is gone from it, is not written over', () async {
      for (final now in [chart('cups', {'table': 'sales'}, version: '2'), chart('cups', {}, mistake: {'line': 1, 'message': 'no'}), chart('other', {})]) {
        charting.charts = [line];
        charting.change(line);
        charting.charts = [now];
        expect((await charting.save()).why, contains('changed in the file'));
        expect(charting.draft, isNotNull);
      }
      expect(core.asked, isEmpty);
    });

    test('a no is said, only one thing goes at a time, and nobody hears it after the end', () async {
      final answer = Completer<Object?>();
      core.answer = (_, _) => answer.future;
      final first = charting.delete(line);
      expect(charting.isSending, isTrue);
      expect((await charting.add(nothingShown, null)).why, contains('on its way'));
      answer.completeError(const Refusal('trouble', 'The disk is full'));
      await first;
      expect(said, ['The disk is full']);
      charting.dispose();
      await charting.delete(line);
      expect(said.length, 1);
    });
  });
}
