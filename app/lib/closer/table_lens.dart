// A table on the stage, the same one as in the panel. Around it: how the values of each column are
// spread, and where in the table some are missing.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../core/door.dart';
import '../core/server.dart';
import '../core/things.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../panel/kinds.dart' show kindOf;
import '../panel/sift.dart';
import '../panel/sifter.dart';
import '../parts/chart/words.dart' show numberWords, percentWords;
import '../parts/scrolled.dart';
import '../state.dart' show inGroups, large, listOf, sentence;
import 'around.dart';
import 'lens.dart';

/// Gives the widget for the table of a step, which needs more of the board than a lens has.
class TableHere extends InheritedWidget {
  const TableHere({super.key, required this.table, required super.child});
  final Widget Function(String step, String result, ValueChanged<Sifter?> onSifter) table;

  @override
  bool updateShouldNotify(TableHere old) => true;
}

/// What a column is like.
extension type Column(Json json) {
  String get name => json['name'];
  String get type => json['type'];

  /// `number`, `day`, `value` or `other`.
  String get kind => json['is'];
  int get missing => json['missing'];
  int? get different => json['different'];
  double? get low => (json['low'] as num?)?.toDouble();
  double? get high => (json['high'] as num?)?.toDouble();
  double? get mean => (json['mean'] as num?)?.toDouble();

  /// Below them is a quarter, half and three quarters of the values.
  List<double>? get quarters => json['quarters'] == null ? null : [for (final one in json['quarters'] as List) (one as num).toDouble()];
  String? get lowDay => json['low_day'];
  String? get highDay => json['high_day'];

  /// How many are NaN or infinite.
  int get odd => json['odd'];
  List<int> get bins => (json['bins'] as List).cast();

  /// How wide the part of one of them is.
  double get bin => (json['bin'] as num?)?.toDouble() ?? 0;
  List<({String text, int count})> get values => [for (final one in json['values'] as List) (text: (one as List)[0] as String, count: one[1] as int)];

  /// How many are missing in each part of the table, from its start to its end.
  List<int> get gaps => (json['gaps'] as List).cast();

  /// Whether there are only a few different values, each often enough to be shown.
  bool get isFew => values.isNotEmpty && values.first.count > 1;

  String wordOf(String word) => kind == 'day' ? word.replaceFirst(RegExp(r' 00:00:00$'), '') : word;
}

class TableLens extends Lens {
  TableLens(this._server, this.step, this.result) {
    unawaited(_load());
  }

  final Server _server;
  final String step, result;
  final _signal = Signal();

  int? rows;
  List<Column> columns = const [];
  int moreColumns = 0;
  HeavyRead? asks;
  String? trouble;
  Column? column;

  Future<void> _load({bool knows = false}) async {
    try {
      final said = await _server.spreadOf(step, result, knows: knows, signal: _signal);
      asks = said['asks'] == null ? null : HeavyRead(said['asks']);
      if (asks == null) {
        rows = said['rows'];
        moreColumns = said['more_columns'];
        columns = listOf(said['columns'], Column.new);
      }
    } on Object catch (error) {
      if (isGone || _signal.isOver) return;
      trouble = wordsOf(error);
    }
    if (!isGone) tell();
  }

  void sayYes() {
    asks = null;
    tell();
    unawaited(_load(knows: true));
  }

  /// The order and the filters of the table on the stage, while it is there.
  Sifter? _sifter;
  void _takeSifter(Sifter? next) {
    _sifter?.removeListener(tell);
    _sifter = next?..addListener(tell);
  }

  /// The core says no more of a value.
  static const _longest = 100;

  bool _isOnly(Column one, String value) => _sifter?.sift.filters.where((it) => it.column == one.name).firstOrNull?.among?.singleOrNull == value;

  /// Shows only the rows with this value, or all of them again.
  void showOnly(Column one, String value) {
    final sifter = _sifter;
    if (sifter == null) return;
    final next = Filter(one.name, one.type, among: _isOnly(one, value) ? null : [value]);
    sifter.change(sifter.sift.copy(filters: withFilter(sifter.sift.filters, next)));
  }

  void pick(Column next) {
    column = next.name == column?.name ? null : next;
    tell();
  }

  @override
  String get words => '';

  @override
  Widget stage(BuildContext context) => context.dependOnInheritedWidgetOfExactType<TableHere>()!.table(step, result, _takeSifter);

  @override
  Widget groups(BuildContext context) => sideOf(about: 'What is in it', [
    const SideTitle('Columns'),
    if (trouble != null) Note(sentence(large(trouble!)))
    else if (asks != null) MayRead(asks: asks!, does: 'Look at all of it', onYes: sayYes)
    else if (rows == null) const Note('Looking how the values are spread…')
    else for (final one in columns) _row(Look.of(context), one),
    if (moreColumns > 0) Note('${inGroups(moreColumns)} more columns, which nobody looked at.'),
  ]);

  Widget _row(Look look, Column one) {
    final all = max(1, rows!), first = one.isFew ? one.values.first : null;
    return SideRow(
      one.name, isCode: true, isOn: column?.name == one.name, onPress: () => pick(one),
      many: one.kind == 'value' ? (one.different == null ? '' : '${one.isFew ? '' : 'about '}${inGroups(one.different!)} different') : one.kind == 'other' ? kindOf(one.type).word : '',
      share: first == null ? null : first.count / all,
      below: one.bins.isEmpty ? null : Padding(padding: const EdgeInsets.symmetric(vertical: 2), child: CustomPaint(size: const Size(double.infinity, 22), painter: _Bins(one.bins, look))),
      said: [
        if (first != null) 'most often ${first.text.isEmpty ? '(empty)' : first.text}'
        else if (one.kind == 'number' && one.low != null) '${numberWords(one.low!)} to ${numberWords(one.high!)}'
        else if (one.lowDay != null) '${one.wordOf(one.lowDay!)} to ${one.wordOf(one.highDay!)}',
        if (one.missing > 0) '${percentWords(one.missing / all * 100)} missing',
      ].join(', '),
    );
  }

  @override
  Widget overview(BuildContext context) {
    if (rows == null) return const SizedBox();
    final gaps = [for (final one in columns) if (one.missing > 0) one]..sort((a, b) => b.missing - a.missing);
    if (gaps.isEmpty) return sideOf([Note(rows == 0 ? 'The table is empty.' : 'No value is missing in all ${inGroups(rows!)} rows.')]);
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        Row(children: [
          Expanded(child: Text('Where values are missing, from the first row to the last', maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
          Means(look.colours.seriesOrange, 'missing in ${inGroups(gaps.length)} of ${inGroups(columns.length)} columns'),
        ]),
        Expanded(child: ListView.builder(padding: EdgeInsets.zero, itemExtent: 20, itemCount: gaps.length, itemBuilder: (context, i) => Row(spacing: Gaps.s, children: [
          SizedBox(width: 120, child: Text(gaps[i].name, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.small, isCode: true))),
          Expanded(child: Semantics(
            label: '${gaps[i].name}: ${inGroups(gaps[i].missing)} missing', image: true,
            child: CustomPaint(size: const Size(double.infinity, 14), painter: _GapsPainter(gaps[i].gaps, rows!, look)),
          )),
          SizedBox(width: 56, child: Text(percentWords(gaps[i].missing / rows! * 100), textAlign: TextAlign.right, style: soft)),
        ]))),
      ]),
    );
  }

  @override
  Widget picked(BuildContext context) {
    final one = column;
    if (one == null) return sideOf(const [Note('Click a column on the left to see how its values are spread.')], about: 'Picked');
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), all = max(1, rows!);
    final low = one.lowDay == null ? (one.low == null ? null : numberWords(one.low!)) : one.wordOf(one.lowDay!);
    final high = one.highDay == null ? (one.high == null ? null : numberWords(one.high!)) : one.wordOf(one.highDay!);
    final isNumber = one.kind == 'number';
    return sideOf(about: 'Picked: ${one.name}', [
      Text(one.name, style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong, isCode: true)),
      const SizedBox(height: Gaps.s),
      if (one.bins.isNotEmpty) ...[
        Semantics(label: 'How many values are in each part from $low to $high', image: true, child: CustomPaint(size: const Size(double.infinity, 120), painter: _Bins(one.bins, look, isLarge: true, quarters: one.quarters, low: one.low, bin: one.bin))),
        Padding(padding: const EdgeInsets.only(top: 2, bottom: Gaps.s), child: Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [Text(low!, style: soft), Text(high!, style: soft)])),
        if (one.quarters != null) const Padding(padding: EdgeInsets.only(bottom: Gaps.s), child: Note('The bar below: half of the values lie in it, and the line is the middle one.')),
      ],
      Facts([
        Facts.one('type', kindOf(one.type).word),
        if (low != null && one.bins.isEmpty) Facts.one('all are', low),
        if (isNumber && one.mean != null) Facts.one('mean', numberWords(one.mean!)),
        if (isNumber && one.quarters != null) Facts.one('middle', 'about ${numberWords(one.quarters![1])}'),
        if (one.different case final many?) Facts.one('different', '${one.isFew ? '' : 'about '}${inGroups(many)}'),
        Facts.one('missing', one.missing == 0 ? 'none' : '${inGroups(one.missing)}, ${percentWords(one.missing / all * 100)}', one.missing == 0 ? null : 'heavy'),
        if (one.odd > 0) Facts.one('no number', '${inGroups(one.odd)} are NaN or infinite', 'heavy'),
      ]),
      if (one.isFew) ...[
        const SideTitle('Most frequent'),
        for (final value in one.values) SideRow(
          value.text.isEmpty ? '(empty)' : value.text, many: inGroups(value.count), share: value.count / all, isOn: _isOnly(one, value.text),
          onPress: value.text.length < _longest && wayOf(one.type) == 'values' ? () => showOnly(one, value.text) : null,
        ),
        if (one.different! > one.values.length) Note('${inGroups(one.different! - one.values.length)} others.'),
      ],
    ]);
  }

  @override
  void dispose() {
    _signal.abort();
    super.dispose();
  }
}

/// How many values are in each part between the lowest and the highest. Even one of them shows.
class _Bins extends CustomPainter {
  _Bins(this.bins, this.look, {this.isLarge = false, this.quarters, this.low, this.bin = 0});
  final List<int> bins;
  final bool isLarge;
  final List<double>? quarters;
  final double? low;
  final double bin;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final most = bins.fold(1, max), wide = size.width / bins.length, box = isLarge && quarters != null ? 14.0 : 0.0, high = size.height - box;
    final bar = Paint()..color = look.colours.seriesBlue;
    for (final (i, many) in bins.indexed) {
      if (many == 0) continue;
      final tall = max(1.5, many / most * high);
      canvas.drawRect(Rect.fromLTWH(i * wide, high - tall, max(1, wide - 1), tall), bar);
    }
    if (box == 0 || low == null || bin <= 0) return;
    double x(double value) => ((value - low!) / (bin * bins.length)).clamp(0, 1) * size.width;
    final from = x(quarters![0]), to = x(quarters![2]), middle = x(quarters![1]);
    canvas
      ..drawRect(Rect.fromLTRB(0, size.height - 5, size.width, size.height - 4), Paint()..color = look.colours.soft)
      ..drawRect(Rect.fromLTRB(from, size.height - 9, max(from + 1, to), size.height), Paint()..color = look.colours.soft)
      ..drawRect(Rect.fromLTWH(middle - 1, size.height - 10, 2, 11), Paint()..color = look.colours.text);
  }

  @override
  bool shouldRepaint(_Bins old) => old.bins != bins || old.look != look;
}

/// In each part of the table, orange as high as many are missing there.
class _GapsPainter extends CustomPainter {
  _GapsPainter(this.gaps, this.rows, this.look);
  final List<int> gaps;
  final int rows;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = look.colours.seriesCalm);
    // A short table has fewer rows than there are places.
    final many = min(gaps.length, rows), wide = size.width / many, orange = Paint()..color = look.colours.seriesOrange;
    for (var i = 0; i < many; i++) {
      final from = (i * gaps.length / many).ceil(), to = max(from + 1, ((i + 1) * gaps.length / many).ceil());
      final missing = gaps.sublist(min(from, gaps.length - 1), min(to, gaps.length)).fold(0, (all, one) => all + one);
      if (missing == 0) continue;
      final high = max(2.0, min(1, missing / (rows / many)) * size.height);
      canvas.drawRect(Rect.fromLTWH(i * wide, size.height - high, max(1, wide + 0.5), high), orange);
    }
  }

  @override
  bool shouldRepaint(_GapsPainter old) => old.gaps != gaps || old.look != look;
}
