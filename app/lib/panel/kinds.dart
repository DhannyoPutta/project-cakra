// The kinds of columns in plain words, and how their values are shown.

import '../state.dart';

final _whole = RegExp(r'^U?(TINY|SMALL|BIG|HUGE)?INT(EGER)?$');
final _number = RegExp(r'^(DOUBLE|FLOAT|REAL|DECIMAL\(.*\))$');

const _words = {'VARCHAR': 'text', 'DATE': 'date', 'TIME': 'time', 'BOOLEAN': 'yes or no', 'BLOB': 'bytes', 'UUID': 'id', 'JSON': 'json'};

({String word, bool isNumber}) kindOf(String type) {
  final large = type.toUpperCase();
  if (_whole.hasMatch(large)) return (word: 'whole number', isNumber: true);
  if (_number.hasMatch(large)) return (word: 'number', isNumber: true);
  if (large.endsWith(']')) return (word: 'list', isNumber: false);
  if (large.startsWith('TIMESTAMP')) return (word: 'date and time', isNumber: false);
  return (word: _words[large] ?? type.toLowerCase(), isNumber: false);
}

/// Numbers that are the name of something, such as 10001.
bool _isName(String column) => RegExp(r'(^|[_\s-])id$', caseSensitive: false).hasMatch(column) || RegExp(r'[a-z]I[dD]$').hasMatch(column);

/// A value as somebody reads it, such as 1,284,003.
String cellWords(String value, {required String name, required String type}) => cellWordsOf(name: name, type: type)(value);

/// The same for many values of one column, which is looked at only once.
String Function(String value) cellWordsOf({required String name, required String type}) => kindOf(type).isNumber && !_isName(name) ? separated
    : (value) => value;
