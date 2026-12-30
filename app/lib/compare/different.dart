// How two versions of a file or of a result differ, as the core says it
// (`crates/cli/src/board/compared.rs`). Knows nothing of widgets.

import '../core/door.dart';
import '../state.dart';

/// One line of a file.
extension type FileLine(Json json) {
  /// `same`, `gone`, `new`, `cut` where some are left out that are the same, or `more` where others
  /// are too many to show.
  String get is_ => json['is'];
  String get text => json['text'];

  /// Stands in front of it.
  String get sign => switch (is_) { 'same' => ' ', 'gone' => '-', 'new' => '+', _ => '…' };

  /// For somebody who does not see the sign.
  String? get read => switch (is_) { 'gone' => 'Only before: ', 'new' => 'Only now: ', _ => null };
}

extension type ChangedFile(Json json) {
  String get file => json['file'];

  /// `before` or `now` if only one of the two has it.
  String? get only => json['only'];

  /// Nothing if it cannot be compared line by line.
  List<FileLine>? get lines => json['lines'] == null ? null : listOf(json['lines'], FileLine.new);

  /// What stands there instead of lines.
  String get why => switch (only) {
    'before' => 'This file is only in the first one.',
    'now' => 'This file is only in the second one.',
    _ => 'It is no text, so its lines cannot be compared.',
  };
}

extension type TwoValues(Json json) {
  String get step => json['step'];
  String get result => json['result'];
  String get before => json['before'];
  String get now => json['now'];
  bool get isSame => json['is_same'];
}

/// The values of a row, where nothing stands for an empty one.
extension type Cells(List<Object?> json) {
  int get length => json.length;
  String? operator [](int at) => json[at] as String?;
}

/// A row that differs. Without `before` or `now`, that table has no such row.
extension type TwoRows(Json json) {
  Cells? _cells(String name) => json[name] == null ? null : Cells(json[name]);
  Cells? get key => _cells('key');
  Cells? get before => _cells('before');
  Cells? get now => _cells('now');
}

/// How a result differs. Which fields there are depends on `is_`.
extension type Difference(Json json) {
  String get step => json['step'];
  String? get result => json['result'];

  /// As in `Result`.
  String? get shows => json['shows'];

  /// Such as `same`, `other`, `values`, `table`, `lines`, `files` or `not_compared`.
  String get is_ => json['is'];
  String get words => json['words'];
  List<String> get notes => (json['notes'] as List).cast();
  String? get before => json['before'];
  String? get now => json['now'];

  /// The names of the columns that say which row it is, and of the others that are shown.
  List<String> get key => (json['key'] as List? ?? const []).cast();
  List<String> get columns => (json['columns'] as List? ?? const []).cast();

  /// Those of the key first.
  List<bool> get areNumbers => (json['are_numbers'] as List? ?? const []).cast();
  List<TwoRows> get rows => listOf(json['rows'], TwoRows.new);

  /// How many rows both tables have, before and now.
  List<int> get all => (json['all'] as List? ?? const [0, 0]).cast();
  List<FileLine>? get lines => json['lines'] == null ? null : listOf(json['lines'], FileLine.new);

  /// How many other lines differ.
  int get more => json['more'] ?? 0;

  /// Whether both are shown as pictures. Some are texts too, and nobody wants to compare those by
  /// their lines.
  bool get arePictures => shows == 'picture' && const {'other', 'files', 'lines'}.contains(is_);

  String get name => resultName(step, result);
}

/// The result of a step, if it has more than one, or else the step.
String resultName(String step, String? result) => result == null || result == 'output' ? step : '$step.$result';
