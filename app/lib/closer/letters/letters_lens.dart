// Letters of life: DNA, RNA and proteins, and what lies on them. Which lens shows them depends on
// what the file has, which is known once all of it was counted.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../look/theme.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../../parts/choice.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show large, sentence;
import '../around.dart';
import '../lens.dart';
import 'genome_lens.dart';
import 'reads_lens.dart';
import 'rows_lens.dart';

class LettersLens extends Lens {
  LettersLens(this.thing) {
    unawaited(_load());
  }

  final OneThing thing;
  final _signal = Signal();
  Json? _sum;
  HeavyRead? _asks;
  String? _trouble;

  /// What shows the file. Nothing until it was counted.
  Lens? get inner => _inner;
  Lens? _inner;

  Future<void> _load({bool knows = false}) async {
    _asks = null;
    try {
      final sum = await thing.ask({'is': 'sum'}, knows: knows, signal: _signal);
      if (isGone) return;
      if (sum['asks'] != null) {
        _asks = HeavyRead(sum['asks']);
        return tell();
      }
      _sum = sum;
      _show(isBelow: sum['is_aligned'] == true);
    } on Object catch (error) {
      if (!_signal.isOver) _trouble = wordsOf(error);
    }
    tell();
  }

  void _show({required bool isBelow}) {
    _inner
      ?..removeListener(tell)
      ..dispose();
    _inner = (thing.about.kind == 'fastq' ? ReadsLens(thing, _sum!) : isBelow ? RowsLens(thing, _sum!) : GenomeLens(thing, _sum!))..addListener(tell);
  }

  @override
  String get words => _inner?.words ?? sizeWords(thing.about.bytes);
  @override
  String? get name => thing.thing.name;

  @override
  List<Widget> tools(BuildContext context) => [
    if (_sum?['is_aligned'] == true) OneOf<bool>(
      words: 'How they stand', isLow: true, value: _inner is RowsLens, all: const [(true, 'Below each other'), (false, 'One by one')],
      onPick: (isBelow) {
        _show(isBelow: isBelow);
        tell();
      },
    ),
    ...?_inner?.tools(context),
  ];

  @override
  Widget stage(BuildContext context) => _inner?.stage(context) ?? Padding(padding: const EdgeInsets.all(Gaps.l), child: switch ((_trouble, _asks)) {
    (final trouble?, _) => Note(sentence(large(trouble))),
    (_, final asks?) => Align(alignment: Alignment.topLeft, child: MayRead(asks: asks, does: 'Read it', onYes: () => unawaited(_load(knows: true)))),
    _ => const Note('Reading it…'),
  });

  Widget _side(Widget? inner) => inner ?? const SizedBox();
  @override
  Widget groups(BuildContext context) => _side(_inner?.groups(context));
  @override
  Widget overview(BuildContext context) => _side(_inner?.overview(context));
  @override
  Widget picked(BuildContext context) => _side(_inner?.picked(context));

  @override
  bool onKey(KeyEvent event) => _inner?.onKey(event) ?? false;

  @override
  void dispose() {
    _signal.abort();
    _inner
      ?..removeListener(tell)
      ..dispose();
    super.dispose();
  }
}
