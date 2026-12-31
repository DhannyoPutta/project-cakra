// What the user chose for all projects on this computer. The core keeps it in `settings.toml`, and only the
// program that started the core can change it (`docs/DOOR.md`). Knows nothing of widgets.

import 'dart:async';

import '../core/door.dart';
import '../core/teller.dart';

extension type Settings(Json json) {
  /// `light`, `medium`, `heavy`, `extreme` or `never`.
  String get askFrom => json['ask_from'];

  /// Of `time`, `memory` or `disk`: such as `2 h`, `none`, or nothing for as usual.
  String? limitOf(String name) => json[name];
  bool get hasTerminal => json['terminal'];

  /// Where all of it is.
  String get file => json['file'];
  String get version => json['version'];
}

/// Each choice counts at once.
class Choosing extends Teller {
  Choosing(this._ask);

  /// Sends what changed, and gives all of it as it is then.
  final Future<Json> Function(Json changed) _ask;

  /// Nothing until the core said it, or if the file has a mistake.
  Settings? get now => _now;
  Settings? _now;

  /// Why the last change did not count.
  String? get problem => _problem;
  String? _problem;

  /// Without a change, it only looks again, because the file can be changed by hand too. Gives whether it worked.
  Future<bool> change([Json changed = const {}]) async {
    try {
      _now = Settings(await _ask(changed));
      _problem = null;
    } on Object catch (error) {
      _problem = wordsOf(error);
    }
    tell();
    return _problem == null;
  }
}

/// What one step may take at most: a number and its unit.
typedef Most = ({String number, String unit});

final _most = RegExp(r'^\s*(\d+(?:\.\d+)?)\s*([A-Za-z]+)\s*$');
const _short = {'hour': 'h', 'minute': 'min', 'second': 's'};

/// Reads such as `2 hours`. Nothing if it is no amount.
Most? readMost(String? text) {
  final found = _most.firstMatch(text ?? '');
  if (found == null) return null;
  final unit = found[2]!, one = unit.endsWith('s') && unit.length > 2 ? unit.substring(0, unit.length - 1) : unit;
  return (number: found[1]!, unit: _short[one] ?? unit);
}

/// Whether the core takes this number. A time has no parts of an hour.
bool isAmount(String number, {required bool isWhole}) =>
    RegExp(isWhole ? r'^\d{1,9}$' : r'^\d{1,9}(\.\d{1,3})?$').hasMatch(number.trim()) && (double.tryParse(number.trim()) ?? 0) > 0;
