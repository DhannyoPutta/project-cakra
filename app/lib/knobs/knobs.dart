// What a step can be given besides its data, such as the parameters of its function, and what an
// arrow makes of a number. Knows nothing of widgets.

import 'dart:math';

import '../state.dart';

/// Gives a step another value for one of them, or without one, what its code says.
typedef Turn = void Function(String step, String name, String? value);

/// So many a card shows. The Setup tab has all of them.
const _most = 10;

/// What a card shows, and how many more there are.
({List<Knob> shown, int more}) shownOf(List<Knob> knobs) => (shown: knobs.take(_most).toList(), more: max(0, knobs.length - _most));

/// A number as JavaScript and the project file read one. Nothing if it is none.
double? _numberOf(String text) => RegExp(r'^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$', caseSensitive: false).hasMatch(text.trim()) ? double.parse(text.trim()) : null;

/// Whether two texts are the same value. `7` and `7.0` are.
bool isSame(String takes, String? one, String? other) {
  if (one == other) return true;
  if (one == null || other == null || (takes != 'whole' && takes != 'number')) return false;
  final number = _numberOf(one);
  return number != null && number == _numberOf(other);
}

/// With another value, as it will be once the project file has it.
Knob withValue(Knob knob, String? value) {
  final isUsual = knob.canGoBack && (value == null || isSame(knob.takes, value, knob.usual));
  return Knob({...knob.json, 'value': isUsual ? knob.usual : value, 'is_set': !isUsual});
}

/// Such as 2 for `0.25`.
int _decimalsOf(String text) {
  final found = RegExp(r'^[-+]?\d*(?:\.(\d*))?(?:e([-+]?\d+))?$', caseSensitive: false).firstMatch(text.trim());
  // A whole number stays one if somebody wrote a point behind it.
  final digits = (found?[1] ?? '').replaceAll(RegExp(r'0+$'), '');
  return (digits.length - int.parse(found?[2] ?? '0')).clamp(0, 15);
}

/// The next value up or down. It goes by the last digit of what the code says: from 0.25 by 0.01,
/// and from 7 by 1.
String stepped(Knob knob, int steps) {
  final said = (knob.value ?? '').trim(), now = said.isEmpty ? '0' : said;
  if (knob.takes == 'whole' && RegExp(r'^[-+]?\d+$').hasMatch(now)) return '${BigInt.parse(now) + BigInt.from(steps)}';
  final by = _decimalsOf(knob.usual ?? now), number = _numberOf(now);
  if (number == null || !number.isFinite) return now;
  final next = (number + steps * pow(10, -by)).toStringAsFixed(max(by, _decimalsOf(now)));
  // There is no zero with a minus for people.
  return RegExp(r'^-0(\.0*)?$').hasMatch(next) ? next.substring(1) : next;
}

/// What a line says under the pointer.
String hintOf(Knob knob) {
  final usual = knob.usual;
  if (!knob.isSet) return '${knob.name}: as the code says';
  if (usual == null) return knob.name;
  return '${knob.name}: the code says ${knob.takes == 'switch' ? wordOf(usual) : usual.isEmpty ? 'an empty text' : usual}';
}

String wordOf(String? value) => value == 'true' ? 'on' : 'off';

/// What stands there while only the code knows the value.
const noValue = 'not set';
