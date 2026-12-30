import 'dart:convert';
import 'dart:typed_data';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/saving/numbers.dart';
import 'package:cakrawala_app/parts/saving/save.dart';
import 'package:flutter_test/flutter_test.dart';

const about = {'about': '', 'left_out': <Object>[], 'now': <Object>[]};
const Json plain = {'is': 'number', 'name': null, 'from': null, 'to': null, 'is_whole': false};
final number = {...plain, 'name': 'cups'};
const tea = {'name': 'Tea', 'colour': 'blue'}, coffee = {'name': 'Coffee', 'colour': 'orange'};
Json words(List<String> all, [String? name]) => {'is': 'words', 'name': name, 'words': all};
Json figure(List<Json> marks, {Json across = const {'is': 'time', 'name': 'day', 'is_day': true}, Json? up, List<Json> series = const [tea]}) =>
    {'is': 'chart', ...about, 'across': across, 'up': up ?? number, 'series': series, 'marks': marks};
List<Json> said(String name, Object? value) => [{'name': name, 'value': value}];

class Kept implements Files {
  final given = <String, Uint8List>{};
  Object? error;
  @override
  Future<void> give(String name, Uint8List bytes) async => error == null ? given[name] = bytes : throw error!;
}

void main() {
  final day = DateTime.utc(2026, 1, 5).millisecondsSinceEpoch, points = [[day, 3.25], [day + 86400000, null]];

  test('the numbers of a chart have the names of its columns, and days as other programs read them', () {
    expect(numbersOf(figure([{'is': 'bars', 'series': 0, 'points': points, 'rows': [2, 0]}])), 'day,cups,rows\n2026-01-05,3.25,2\n2026-01-06,,0\n');
    final two = figure([for (final i in [0, 1]) {'is': 'line', 'series': i, 'points': [points.first]}], series: [tea, {...coffee, 'name': 'Coffee, black'}]);
    expect(numbersOf(two), 'day,group,cups\n2026-01-05,Tea,3.25\n2026-01-05,"Coffee, black",3.25\n');
  });

  test('words with quotes stay one value, and what only helps to read is left out', () {
    final one = figure([
      {'is': 'bars', 'series': 0, 'points': [[0, 1]]}, {'is': 'line', 'series': 0, 'points': [[0, 1]], 'is_guide': true},
    ], across: words(['A "big" one\nof two']));
    expect(numbersOf(one), 'name,cups\n"A ""big"" one\nof two",1\n');
    expect(numbersOf({...about, 'is': 'nothing', 'why': 'empty'}), null);
  });

  test('a table is saved as it is read, without the bars that only show its numbers', () {
    const heads = [{'name': 'shop', 'is_number': false}, {'name': '', 'is_number': false}, {'name': 'cups', 'is_number': true}];
    final sheet = {
      ...about, 'is': 'table', 'heads': heads,
      'rows': [
        {'name': 'Harbour', 'kind': 'plain', 'cells': [{'is': 'bar', 'from': 0, 'to': 1}, {'is': 'value', 'value': 1284.0, 'weight': 'plain'}]},
        {'name': 'Market', 'kind': 'plain', 'cells': [{'is': 'bar', 'from': 0, 'to': 0}, {'is': 'empty'}]},
      ],
    };
    expect(numbersOf(sheet), 'shop,cups\nHarbour,1284\nMarket,\n');
    expect(numbersOf({...sheet, 'heads': [for (final head in heads) {...head, 'name': 'cups'}]}), 'cups,cups 2\nHarbour,1284\nMarket,\n');
  });

  test('two columns with one name are both there, and the second one has another name', () {
    final bars = figure([
      {'is': 'bars', 'series': 0, 'points': [[0, 3]], 'rows': [9]}, {'is': 'bars', 'series': 1, 'points': [[0, 4]], 'rows': [8]},
    ], across: words(['north'], 'group'), series: [tea, coffee]);
    expect(numbersOf(bars), 'group,group 2,cups,rows\nnorth,Tea,3,9\nnorth,Coffee,4,8\n');
    final rows = figure([{'is': 'bars', 'series': 0, 'points': [[0, 3]], 'rows': [9]}], across: words(['north'], 'rows'), up: {...number, 'name': 'value'});
    expect(numbersOf(rows), 'rows,value,rows 2\nnorth,3,9\n');
    // One that is called so already keeps its name.
    final pairs = figure([{'is': 'pairs', 'series': 0, 'columns': [for (final name in ['a', 'a', 'a 2']) {'name': name, 'bins': <Object>[]}], 'rows': [[1, 2, 3]]}]);
    expect(numbersOf(pairs), 'a,a 3,a 2\n1,2,3\n');
    // The same column of two marks is one, also if only one of them has a name in front.
    final named = figure([
      {'is': 'dots', 'series': 0, 'points': [[1, 5]], 'names': ['Bern']}, {'is': 'line', 'series': 0, 'points': [[2, 6]]},
    ], across: {...number, 'name': 'name'});
    expect(numbersOf(named), 'name,name 2,cups\nBern,1,5\n,2,6\n');
  });

  test('marks keep the columns that are called like something of the text or the image', () {
    final own = [...said('words', 'own'), ...said('kind', 7)];
    const marked = {...about, 'kind': 'kind', 'series': [{'name': 'drink', 'colour': 'blue'}]};
    expect(numbersOf({...marked, 'is': 'text', 'pieces': [{'text': 'tea', 'mark': {'series': 0, 'said': own}}, {'text': ' and'}]}), 'words,kind,words 2,kind 2\ntea,drink,own,7\n');
    final image = {'file': 'a.png', 'name': 'a', 'said': [...said('file', 'of the row'), ...said('sure', 1)]};
    final place = {'left': 1, 'top': 2, 'right': 3, 'bottom': 4, 'series': 0, 'said': [...said('sure', 2), ...said('left', 'door')]};
    final images = {...marked, 'is': 'images', 'of': 'photos', 'unit': 'pixels'};
    expect(
      numbersOf({...images, 'images': [{...image, 'places': [place]}]}),
      'file,name,file 2,sure,kind,left,top,right,bottom,sure 2,left 2\na.png,a,of the row,1,drink,1,2,3,4,2,door\n',
    );
    final line = {'x1': 0, 'y1': 0, 'x2': 3, 'y2': 4, 'value': 2.5, 'series': 0, 'said': <Object>[]};
    expect(
      numbersOf({...images, 'measure': {'each': 0.5, 'unit': 'mm'}, 'images': [{'file': null, 'name': 'a', 'said': <Object>[], 'places': <Object>[], 'lines': [line]}]}),
      'name,kind,x1,y1,x2,y2,length,unit\na,drink,0,0,3,4,2.5,mm\n',
    );
  });

  test('how sure something is, and where things go, are numbers too', () {
    Json range(int at, int low, int middle, int high) => {'at': at, 'low': low, 'from': middle, 'middle': middle, 'to': middle, 'high': high, 'far': <Object>[], 'said': said('Average', middle)};
    final averages = {'is': 'boxes', 'series': 0, 'style': 'range', 'boxes': [range(0, 10, 12, 14), range(1, 20, 25, 30), range(2, 18, 18, 18)]};
    expect(numbersOf(figure([averages], across: words(['Mon', 'Tue', 'Sun']), up: plain)), 'name,average,low,high\nMon,12,10,14\nTue,25,20,30\nSun,18,18,18\n');
    final estimates = {
      'is': 'estimates', 'series': 0, 'is_ratio': false,
      'estimates': [for (final (up, [from, value, to]) in [[3, 8, 16], [-11, -3, 5], [3, 6, 9]].indexed) {'up': up, 'from': from, 'value': value, 'to': to, 'is_overall': up == 2, 'said': <Object>[]}],
    };
    expect(
      numbersOf(figure([estimates], across: {...plain, 'name': 'percent'}, up: words(['Harbour', 'Station', 'Overall']))),
      'name,percent,low,high\nHarbour,8,3,16\nStation,-3,-11,5\nOverall,6,3,9\n',
    );
    final stays = figure([
      {'is': 'line', 'series': 0, 'is_steps': true, 'rows': [4, 4, 2, 1], 'points': [[0, 100], [1, 75], [3, 37.5], [4, 0]]},
      {'is': 'area', 'series': 0, 'is_guide': true, 'points': [[0, 100, 100], [1, 30, 100], [3, 0, 90], [4, null, null]]},
    ], across: {...plain, 'name': 'months'}, up: plain);
    expect(numbersOf(stays)!.split('\n')[1], '0,100,4,,');
    final streams = {'is': 'streams', 'series': 0, 'places': <Object>[], 'streams': [{'from': 0, 'to': 2, 'value': 60}, {'from': 1, 'to': 2, 'value': 30}]};
    expect(numbersOf(figure([streams], across: plain, up: words(['Walked by', 'Website', 'Ordered']))), 'from,to,value\nWalked by,Ordered,60\nWebsite,Ordered,30\n');
  });

  test('every other mark has a row for each thing that it shows', () {
    String? of(Json mark, {Json across = plain, Json up = plain, List<Json> series = const [tea]}) => numbersOf(figure([mark], across: across, up: up, series: series));
    final rows = words(['a', 'b']);
    expect(of({'is': 'bins', 'series': 0, 'bins': [{'from': 0, 'to': 5.0, 'value': 2}]}), 'from,to,value\n0,5,2\n');
    expect(of({'is': 'lengths', 'series': 1, 'lengths': [{'up': 1, 'value': 2}]}, up: rows, series: [tea, coffee]), 'name,group,value\nb,Coffee,2\n');
    expect(of({'is': 'cells', 'cells': [{'across': 0, 'up': 1, 'words': [{'count': 3, 'all': 9, 'of': 'row'}]}]}, across: rows, up: rows), 'row,name,value\nb,a,3\n');
    expect(of({'is': 'rule', 'is_upright': false, 'at': 4, 'name': 'goal'}), 'line,at\ngoal,4\n');
    expect(of({'is': 'bubbles', 'series': 0, 'size': 'people', 'bubbles': [{'at': 1, 'value': 2, 'size': 3, 'name': 'x'}]}), 'name,name 2,value,people\nx,1,2,3\n');
    expect(of({'is': 'hexagons', 'hexagons': [{'at': 1, 'value': 2, 'rows': 3}]}), 'name,value,rows\n1,2,3\n');
    expect(of({'is': 'arrows', 'arrows': [{'at': 1, 'said': said('speed', 4)}]}), 'name,speed\n1,4\n');
    expect(of({'is': 'threads', 'series': 0, 'lines': [[1, 2]]}, across: rows), 'a,b\n1,2\n');
    expect(of({'is': 'joins', 'joins': [{'name': 'x', 'at': 2, 'said': [...said('Apart', 2), ...said('Things', {'rows': 5})]}]}), 'name,apart,Things\nx,2,5\n');
    expect(of({'is': 'links', 'links': [{'from': 0, 'to': 1, 'value': 2}]}, up: rows), 'one,other,value\na,b,2\n');
    expect(
      of({'is': 'tree', 'of': 'rows', 'nodes': [{'text': 'x < 1', 'series': null, 'amount': 4, 'score': null}, {'text': 'yes', 'series': 0, 'amount': 3, 'score': 0.5}]}),
      'text,says,rows,score\nx < 1,,4,\nyes,Tea,3,0.5\n',
    );
    expect(of({'is': 'reaches', 'reaches': [{'up': 0, 'from': 1, 'to': 2}]}, up: rows), 'name,from,to\na,1,2\n');
    expect(of({'is': 'days', 'days': [{'at': day, 'value': 2}], 'ramp': {'name': 'cups'}}), 'day,cups\n2026-01-05,2\n');
    expect(of({'is': 'spans', 'series': 0, 'spans': [{'up': 0, 'from': day, 'to': day + 60000}]}, across: {'is': 'time', 'is_day': false, 'name': null}, up: rows), 'name,from,to\na,2026-01-05T00:00:00,2026-01-05T00:01:00\n');
    expect(of({'is': 'ridges', 'ridges': [{'up': 0, 'points': [[1, 2]]}]}, up: rows), 'name,name 2,height\na,1,2\n');
    expect(of({'is': 'ranks', 'ranks': [{'up': 0, 'points': [[1, 2]], 'said': [said('Place', 2)]}]}, up: rows), 'name,name 2,Place\na,1,2\n');
    expect(of({'is': 'fit', 'series': 0, 'values': [0.5]}), 'value\n0.5\n');
    expect(of({'is': 'swarms', 'adds': 'adds', 'value': 'age', 'swarms': [{'up': 0, 'points': [{'adds': 1, 'value': 40}]}]}, up: rows), 'name,adds,age\na,1,40\n');
    expect(of({'is': 'field', 'from': 0, 'wide': 2, 'rows': 2, 'low': 0, 'high': 10, 'unit': 'Hz', 'quieter': [1, 2, 3]}), 'name,Hz,decibels\n1,5,-1\n1,15,-2\n3,5,-3\n');
    expect(of({'is': 'hills', 'across': [1, 2], 'up': [5, 6], 'values': [1, null, 3, 4], 'ramp': {'name': 'high'}}), 'name,up,high\n1,5,1\n1,6,3\n2,6,4\n');
    expect(of({'is': 'moves', 'moves': [{'up': 0, 'before': 1, 'after': 2}]}, up: rows), 'name,Tea,after\na,1,2\n');
    expect(of({'is': 'falls', 'falls': [{'at': 0, 'series': 0, 'from': 1, 'to': 2}]}, across: rows), 'name,from,to\na,1,2\n');
    expect(of({'is': 'slices', 'name': 'cups', 'slices': [{'series': 0, 'value': 2}]}), 'name,cups\nTea,2\n');
    expect(of({'is': 'tiles', 'tiles': [{'up': 0, 'value': 2}]}, up: rows), 'name,value\na,2\n');
    expect(of({'is': 'bands', 'bands': [{'first': 1, 'rows': 9, 'empty': [0, 2]}]}, across: rows), 'first_row,rows,empty in a,empty in b\n1,9,0,2\n');
    expect(of({'is': 'zone', 'is_upright': true, 'from': 1, 'to': 2, 'name': 'x'}), null);
    final large = {...about, 'is': 'number', 'value': {'from': 1.0, 'to': 2}, 'goal': 9, 'change': {'by': {'percent': 5}}, 'line': {'across': words(['Jan']), 'points': [[0, 3]]}};
    expect(numbersOf(large), 'what,value,at\nvalue,1 to 2,\ngoal,9,\nchange,5,\nline,3,Jan\n');
  });

  test('a file is called like its card, with a name that every system can write', () {
    expect(nameOf('Cups / day: “Köln”?'), 'cups-day-köln');
    expect(nameOf(r'..\..\x'), 'x');
    expect(nameOf('???'), 'chart');
    expect(nameOf('😀 ${'é' * 90}').length, 60);
  });

  test('a card is given as a file in three ways, and says if that does not work', () async {
    final files = Kept(), chart = figure([{'is': 'bars', 'series': 0, 'points': [[day, 1]]}]);
    final Shot shot = (picture: () async => Uint8List.fromList([1]), drawing: () async => '<svg/>');
    Future<String?> saved(String way, {Json? figure, Shot? by}) => save(files, title: 'Cups', way: way, figure: figure, shot: by ?? shot);
    for (final way in saveWays) {
      expect(await saved(way.does, figure: chart), null);
    }
    expect(files.given.keys, ['cups.png', 'cups.svg', 'cups.csv']);
    expect(files.given['cups.csv']!.take(3), [0xef, 0xbb, 0xbf]);
    expect(utf8.decode(files.given['cups.csv']!), contains('day,cups\n2026-01-05,1\n'));
    expect(await saved('numbers'), 'This card has no numbers to save.');
    expect(await saved('picture', by: (picture: () async => null, drawing: shot.drawing)), contains('no picture'));
    files.error = const Refusal('trouble', 'The disk is full');
    expect(await saved('drawing'), 'The disk is full');
  });
}
