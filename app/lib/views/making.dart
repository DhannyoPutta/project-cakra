// A ready-made part that somebody chooses for a card, and what it takes. Which parts there are,
// and their settings, comes from the engine (`crates/engine/src/parts.rs`).

import 'dart:convert';

import '../core/door.dart';
import '../state.dart' show large, listOf;
import 'views.dart';

/// `is_` is `table`, `images`, `numbers`, `column`, `number`, `yes`, `text`, `whole` with its ends, or
/// `one_of` with its words.
extension type Takes(Json json) {
  String get is_ => json['is'];
  int get from => json['from'];
  int get to => json['to'];
  List<String> get words => (json['words'] as List).cast();
}

extension type PartSetting(Json json) {
  String get name => json['name'];
  String get about => json['about'];
  Takes get takes => Takes(json['takes']);
  bool get isNeeded => json['is_needed'];
}

extension type PartKind(Json json) {
  String get name => json['name'];
  String get title => json['title'];
  String get group => json['group'];
  String get about => json['about'];
  List<PartSetting> get settings => listOf(json['settings'], PartSetting.new);
}

bool _isColumn(PartSetting setting) => setting.takes.is_ == 'numbers' || setting.takes.is_ == 'column';
bool _isEmpty(Object? value) => value == null || value == '';

/// All that have these words, and first those with them in their name.
List<T> withWords<T>(List<T> all, String words, PartKind Function(T one) partOf) {
  final wanted = words.toLowerCase().split(RegExp(r'\s+')).where((word) => word.isNotEmpty).toList();
  bool has(String text) => wanted.every(text.toLowerCase().contains);
  bool isNamed(T one) => has('${partOf(one).title} ${partOf(one).name}');
  final found = [for (final one in all) if (partOf(one) case final part when has('${part.title} ${part.name} ${part.group} ${part.about}')) one];
  return [...found.where(isNamed), ...found.where((one) => !isNamed(one))];
}

/// The parts that have all these words, by group. Those with the words in their name come first.
Map<String, List<PartKind>> search(List<PartKind> parts, String words) {
  final groups = <String, List<PartKind>>{};
  for (final part in withWords(parts, words, (part) => part)) {
    (groups[part.group] ??= []).add(part);
  }
  return groups;
}

/// What a setting is called in the form. In the file it has its short name.
const _words = {'from': 'Result', 'of': 'Numbers', 'by': 'Groups', 'with': 'Other result', 'bins': 'Bars', 'nth': 'Which one', 'most': 'How many'};

String wordsFor(PartSetting setting) => _words[setting.name] ?? spoken(setting.name);

/// Such as `False alarms` for `false_alarms`.
String spoken(String name) => large(name).replaceAll('_', ' ');

/// A part with nothing but its table. What is needed and not chosen yet is empty. What was said
/// for the part before it stays if this one takes the same.
Show begin(PartKind part, ({String table, String images}) firsts, [Show? before, PartKind? old]) {
  final settings = <String, dynamic>{}, olds = old?.settings ?? const <PartSetting>[];
  for (final setting in part.settings) {
    final name = setting.name, takes = setting.takes;
    final same = olds.where((one) => one.name == name).firstOrNull;
    final said = same != null && jsonEncode(same.takes) == jsonEncode(takes) ? before?.settings[name] : null;
    if (said != null) {
      settings[name] = said;
    } else if (setting.isNeeded) {
      settings[name] = switch (takes.is_) { 'table' => firsts.table, 'images' => firsts.images, 'one_of' => takes.words.first, _ => '' };
    }
  }
  return Show({'part': part.name, 'settings': settings});
}

/// With this value for a setting. Nothing takes it out of the file, unless it is needed.
Show withSetting(Show show, PartSetting setting, Object? value) => show.withSettings({
  for (final MapEntry(:key, :value) in show.settings.entries) if (key != setting.name) key: value,
  if (!_isEmpty(value)) setting.name: value else if (setting.isNeeded) setting.name: '',
});

/// Gives the columns that are needed and that nobody chose, each another one. What somebody wrote
/// stays, also if it is not there now, unless they chose another table.
Show fillSettings(Show show, PartKind part, List<Column> known, {required bool isOther}) {
  // As in SQL, capital letters do not matter.
  bool isKnown(Object? value) => known.any((column) => column.name.toLowerCase() == '$value'.toLowerCase());
  final settings = {...show.settings}, columns = part.settings.where(_isColumn).toList();
  if (isOther) settings.removeWhere((name, value) => columns.any((column) => column.name == name) && !isKnown(value));
  final used = {for (final column in columns) settings[column.name]};
  String take(String own, List<bool Function(Column column)> likes) {
    // Whoever calls a column `start` means that one.
    for (final like in [(Column column) => likes.first(column) && column.name.toLowerCase() == own, ...likes]) {
      final found = known.where((column) => like(column) && !used.contains(column.name)).firstOrNull;
      if (found != null) return found.name;
    }
    return '';
  }

  // First those with fewer columns to choose from.
  for (final kind in const ['numbers', 'column']) {
    for (final column in columns) {
      if (!column.isNeeded || column.takes.is_ != kind || !_isEmpty(settings[column.name])) continue;
      final found = take(column.name, kind == 'numbers' ? [isNumber] : [isTime, (one) => !isNumber(one), (_) => true]);
      settings[column.name] = found;
      used.add(found);
    }
  }
  return show.withSettings(settings);
}

/// Whether it has all that it needs.
bool isWholeShow(Show show) => show.settings.values.every((value) => value != '');
