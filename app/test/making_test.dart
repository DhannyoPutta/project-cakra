import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/views/making.dart';
import 'package:cakrawala_app/views/views.dart';
import 'package:flutter_test/flutter_test.dart';

Json setting(String name, Json takes, {bool isNeeded = true}) => {'name': name, 'about': 'the $name', 'takes': takes, 'is_needed': isNeeded};
PartKind part(String name, String group, List<Json> settings, {String? about}) => PartKind({
  'name': name, 'title': name.replaceFirst('_', ' '), 'group': group, 'about': about ?? 'What $name is for.',
  'settings': [setting('from', {'is': 'table'}), ...settings],
});
const numbers = {'is': 'numbers'}, column = {'is': 'column'};
Show showing(String part, Json settings) => Show({'part': part, 'settings': settings});

final histogram = part('histogram', 'Spread', [setting('of', numbers), setting('bins', {'is': 'whole', 'from': 1, 'to': 200}, isNeeded: false)]);
final box = part('box_plot', 'Spread', [setting('of', numbers), setting('by', column, isNeeded: false)]);
final points = part('points', 'Relation', [setting('across', column), setting('of', numbers), setting('by', column, isNeeded: false)]);
const firsts = (table: 'daily', images: 'photos'), other = (table: 'sales', images: 'photos');
const columns = <Column>[(name: 'id', type: 'BIGINT'), (name: 'day', type: 'DATE'), (name: 'Cups', type: 'DOUBLE'), (name: 'shop', type: 'VARCHAR')];

void main() {
  test('parts are found by all words of their name, group and text', () {
    Map<String, List<String>> found(String words, [List<PartKind>? more]) =>
        search([...?more, histogram, points, box], words).map((group, parts) => MapEntry(group, [for (final part in parts) part.name]));
    expect(found(''), {'Spread': ['histogram', 'box_plot'], 'Relation': ['points']});
    expect(found('BOX spread'), {'Spread': ['box_plot']});
    expect(found('points spread'), isEmpty);
    // Others only speak about it. Enter takes the first.
    final dots = part('dots', 'Relation', [], about: 'Unlike a histogram, shows each row.');
    final density = part('density', 'Spread', [], about: 'Unlike a histogram, compares groups.');
    final first = found('histogram', [dots, density]);
    expect(first, {'Spread': ['histogram', 'density'], 'Relation': ['dots']});
    expect(first.keys.first, 'Spread');
  });

  test('a part begins with a table and with columns that fit', () {
    final empty = begin(points, firsts);
    expect(empty.settings, {'from': 'daily', 'across': '', 'of': ''});
    expect(isWholeShow(empty), isFalse);
    Show filled(List<Column> known) => fillSettings(empty, points, known, isOther: false);
    expect(filled(columns).settings, {'from': 'daily', 'across': 'day', 'of': 'id'});
    expect(isWholeShow(filled(columns)), isTrue);
    // Both need a number, and never get the same one.
    expect(filled([columns[0], columns[2]]).settings, {'from': 'daily', 'across': 'Cups', 'of': 'id'});
    // Nothing fits, so somebody has to choose.
    expect(isWholeShow(filled([columns[3]])), isFalse);
  });

  test('what somebody said stays, unless they chose another table', () {
    final show = showing('scatter_plot', {'from': 'daily', 'across': 'day', 'of': 'cups', 'by': 'gone'});
    expect(fillSettings(show, points, columns, isOther: false).json, show.json);
    expect(fillSettings(show, points, columns, isOther: true).settings, {'from': 'daily', 'across': 'day', 'of': 'cups'});
    expect(begin(box, other, show, points).settings, {'from': 'daily', 'of': 'cups', 'by': 'gone'});
    expect(begin(histogram, other, show.withSettings({'of': 5})).settings, {'from': 'sales', 'of': ''});
  });

  test('a setting that is not needed goes out of the file when it is empty', () {
    final [_, of, bins] = histogram.settings;
    final show = withSetting(showing('histogram', {'from': 'daily', 'of': 'cups'}), bins, 12);
    expect(show.settings, {'from': 'daily', 'of': 'cups', 'bins': 12});
    expect(withSetting(show, bins, null).settings, {'from': 'daily', 'of': 'cups'});
    final half = withSetting(show, of, null);
    expect(isWholeShow(half), isFalse);
    // The file never loses it because of that.
    expect(finished(nothingShown.changed({'show': half})).show!.json, half.json);
  });

  test('settings have words that somebody understands', () {
    expect([for (final name in ['from', 'of', 'bins', 'false_alarms']) wordsFor(PartSetting(setting(name, {'is': 'text'})))], ['Result', 'Numbers', 'Bars', 'False alarms']);
  });
}
