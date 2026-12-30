// In which order somebody wants to see the rows of a table, and which of them. The table itself
// stays as it is. Knows nothing of widgets.

import 'package:flutter/foundation.dart';

import '../compare/different.dart' show Cells;
import '../core/door.dart';
import '../parts/days.dart';
import '../state.dart';
import 'kinds.dart';

typedef TableColumn = ({String name, String type});

/// Some rows of a table.
extension type Rows(Json json) {
  List<TableColumn> get columns => [for (final one in json['columns'] as List) (name: (one as Json)['name'] as String, type: one['type'] as String)];
  int get moreColumns => json['more_columns'];
  List<Cells> get rows => (json['rows'] as List).cast();
  bool get hasMore => json['has_more'];

  /// Of the whole table, if somebody counted.
  int? get allRows => json['all_rows'];

  /// Of these, as many as fit the filters.
  int? get fits => json['fits'];

  /// With the next ones below. Only the first page counts them.
  Rows and(Rows next) => Rows({
    ...next.json, 'all_rows': allRows, 'fits': fits, 'rows': [...json['rows'] as List, ...next.json['rows'] as List],
  });
}

/// How heavy it is to read all of a table. The grade is not there if nobody knows.
extension type HeavyRead(Json json) {
  String get words => json['words'];
  String? get grade => json['grade'];
  String? get work => json['work'];
}

/// Which values a column has, each with how often. No list if there are too many.
typedef Counted = ({String? value, int many});
List<Counted>? countedIn(Json said) =>
    said['values'] == null ? null : [for (final one in said['values'] as List) (value: (one as List)[0] as String?, many: one[1] as int)];

typedef Sort = ({String column, bool isDown});

/// What a value of one column has to be.
@immutable
class Filter {
  const Filter(this.column, this.type, {this.among, this.from = '', this.to = '', this.has = ''});

  final String column;

  /// The type of the column.
  final String type;

  /// One of these, where nothing stands for a value that is not there. Without a list, any.
  final List<String?>? among;

  /// As it was typed.
  final String from, to, has;

  Filter copy({String? from, String? to, String? has}) =>
      Filter(column, type, among: among, from: from ?? this.from, to: to ?? this.to, has: has ?? this.has);

  @override
  bool operator ==(Object other) =>
      other is Filter && listEquals(among, other.among) &&
      (column, type, from, to, has) == (other.column, other.type, other.from, other.to, other.has);

  @override
  int get hashCode => Object.hash(column, type, from, to, has, among?.length);
}

@immutable
class Sift {
  const Sift({this.sort, this.filters = const [], this.search = ''});

  final Sort? sort;
  final List<Filter> filters;
  final String search;

  Sift sortedBy(Sort? sort) => Sift(sort: sort, filters: filters, search: search);
  Sift copy({List<Filter>? filters, String? search}) => Sift(sort: sort, filters: filters ?? this.filters, search: search ?? this.search);

  bool get isNothing => sort == null && !isPart;

  /// Whether some rows can be missing.
  bool get isPart => filters.isNotEmpty || search.trim().isNotEmpty;
}

/// What a table is called, and where it is from. Data is called like its file. A result has its
/// own name if its step has several.
({String name, String from}) tableTitle(Step step, String result) {
  final file = step.file ?? '';
  if (step.kind != 'data') return (name: step.results.length > 1 ? result : step.name, from: file.isEmpty ? '' : 'from $file');
  final parts = file.split(RegExp(r'[\\/]')), own = parts.removeLast();
  return (name: own.isEmpty ? step.name : own, from: parts.isEmpty ? '' : 'in ${parts.join('/')}');
}

/// How large a table is, or how much of it fits. Not everybody knows how many rows there are.
String sizeWords(Sift sift, Rows table) {
  final wide = count(table.columns.length + table.moreColumns, 'column'), all = table.allRows, fits = table.fits;
  if (all == null) return wide;
  return sift.isPart && fits != null ? '${inGroups(fits)} of ${count(all, 'row')}' : '${count(all, 'row')}, $wide';
}

/// With each click: the smallest first, the largest first, and as it is in the table.
Sort? nextSort(Sort? sort, String column) {
  if (sort?.column != column) return (column: column, isDown: false);
  return sort!.isDown ? null : (column: column, isDown: true);
}

/// What somebody can say about a column: from where to where for a `number` or a `day`, or else
/// which `values`.
String wayOf(String type) {
  if (kindOf(type).isNumber) return 'number';
  // Not a list of them.
  return RegExp(r'^(DATE$|TIMESTAMP)', caseSensitive: false).hasMatch(type) && !type.endsWith(']') ? 'day' : 'values';
}

final _number = RegExp(r'^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$', caseSensitive: false);
final _day = RegExp(r'^\d{4}(-\d\d(-\d\d( \d\d:\d\d(:\d\d)?)?)?)?$');

/// As the core reads it. Nothing if it is no number or day, such as while one types it.
String? endOf(String text, String way) {
  final plain = way == 'number' ? text.replaceAll(RegExp(r'[,\s]'), '') : text.trim().replaceFirst('T', ' ');
  return way != 'values' && (way == 'number' ? _number : _day).hasMatch(plain) ? plain : null;
}

/// The filters with this one, which can say nothing any more.
List<Filter> withFilter(List<Filter> filters, Filter filter) {
  final isEmpty = filter.among == null && filter.from.trim().isEmpty && filter.to.trim().isEmpty && filter.has.trim().isEmpty;
  final isThere = filters.any((one) => one.column == filter.column);
  return [
    for (final one in filters) if (one.column != filter.column) one else if (!isEmpty) filter,
    if (!isThere && !isEmpty) filter,
  ];
}

/// With the days of the calendar. An end that means the same day as before stays as it was typed.
Filter withDays(Filter filter, Span days) {
  String endAs(String? day, String typed) => day == dayIn(typed) ? typed : day ?? '';
  return filter.copy(from: endAs(days.from, filter.from), to: endAs(days.to, filter.to));
}

/// The values that stay after a click on one of them. Nothing if it is all of them.
List<String?>? toggled(List<String?> all, List<String?>? among, String? value) {
  final now = {...among ?? all};
  if (!now.remove(value)) now.add(value);
  return all.every(now.contains) ? null : [for (final one in all) if (now.contains(one)) one];
}

/// What the core is asked. An end that is only half typed does not count yet.
Json questionOf(Sift sift) => {
  'sort': sift.sort == null ? null : {'column': sift.sort!.column, 'down': sift.sort!.isDown},
  'search': sift.search.trim(),
  'filters': [for (final filter in sift.filters) if (_asked(filter) case final asked when asked.length > 1) asked],
};

Json _asked(Filter filter) {
  final way = wayOf(filter.type), has = filter.has.trim();
  return {
    'column': filter.column,
    'among': ?filter.among,
    'from': ?endOf(filter.from, way),
    'to': ?endOf(filter.to, way),
    if (has.isNotEmpty) 'has': has,
  };
}

/// What somebody does with a table, and what the button for it says.
typedef Deed = ({String words, String? column, String button});

Deed filtering(String column) => (words: 'Filtering by', column: column, button: 'Filter');

/// The change from one to the next.
Deed deedOf(Sift before, Sift now) {
  final sort = now.sort;
  if (sort != null && sort != before.sort) return (words: 'Sorting by', column: sort.column, button: 'Sort');
  if (now.search.trim() != before.search.trim()) return (words: 'Searching', column: null, button: 'Search');
  final changed = now.filters.where((filter) => !before.filters.contains(filter)).firstOrNull ?? now.filters.firstOrNull;
  return changed == null ? (words: 'This', column: null, button: 'Go on') : filtering(changed.column);
}

/// How a value is called that nobody could see.
String seenAs(String? value) => value == null ? 'empty' : value.trim().isEmpty ? 'blank text' : value;

/// More than these would not fit in a line.
const _most = 2;

/// Such as `visitors: from 4,000,000`.
String filterWords(Filter filter) {
  final way = wayOf(filter.type), among = filter.among, has = filter.has.trim();
  String? words(String text) => switch (endOf(text, way)) { null => null, final end => cellWords(end, name: filter.column, type: filter.type) };
  final from = words(filter.from), to = words(filter.to);
  final parts = [
    if (among != null) among.isEmpty ? 'none' : '${among.take(_most).map(seenAs).join(', ')}${among.length > _most ? ' and ${among.length - _most} more' : ''}',
    if (has.isNotEmpty) 'with “$has”',
    if (from != null && to != null) '$from to $to' else if (from != null) 'from $from' else if (to != null) 'up to $to',
  ];
  return '${filter.column}: ${parts.isEmpty ? '…' : parts.join(', ')}';
}

/// A day that a column has, so that the calendar opens near it. Without one, today.
String dayNear(Rows table, String column) {
  final at = table.columns.indexWhere((one) => one.name == column);
  final found = at < 0 ? null : table.rows.map((row) => dayIn(row[at] ?? '')).nonNulls.firstOrNull;
  return found ?? DateTime.now().toIso8601String().substring(0, 10);
}
