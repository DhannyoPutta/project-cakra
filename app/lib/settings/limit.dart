// What a run asks about, and how much one step may take.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../look/theme.dart';
import '../parts/field.dart';
import '../parts/list.dart';
import 'settings.dart';
import 'settings_window.dart' show SettingRow;

const _from = [
  Choice('light', words: 'Light and heavier'), Choice('medium', words: 'Medium and heavier'), Choice('heavy', words: 'Heavy and extreme'),
  Choice('extreme', words: 'Only extreme'), Choice('never', words: 'Never ask'),
];

/// They count from the next run on.
List<Widget> running(Settings now, void Function(Json changed) change) => [
  SettingRow('Ask before a step runs', about: 'From this weight on, in every project', child: PickList(
    words: 'Ask before a step runs', value: now.askFrom, all: _from, width: 176, onPick: (from) => change({'ask_from': from}),
  )),
  Limit(
    'Longest time for a step', about: 'After that it is stopped, and what is done stays', value: now.limitOf('time'), units: const ['h', 'min'], first: '2 h', isWhole: true,
    ways: const {'usual': 'No limit', 'own': 'Stop after'}, onSet: (most) => change({'time': most}),
  ),
  Limit(
    'Most memory for a program', about: 'As usual is 80% of the memory of this computer', value: now.limitOf('memory'), units: const ['GB', 'MB'], first: '8 GB',
    ways: const {'usual': 'As usual', 'own': 'Stop above', 'none': 'No limit'}, onSet: (most) => change({'memory': most}),
  ),
  Limit(
    'Most disk for a step', about: 'Every step stops anyway before the disk is full', value: now.limitOf('disk'), units: const ['GB', 'MB'], first: '20 GB', isLast: true,
    ways: const {'usual': 'No limit', 'own': 'Stop above'}, onSet: (most) => change({'disk': most}),
  ),
];

class Limit extends StatefulWidget {
  const Limit(this.words, {
    super.key, required this.about, required this.value, required this.units, required this.first, required this.ways, required this.onSet, this.isWhole = false,
    this.isLast = false,
  });

  final String words, about;

  /// Such as `2 h`, `none`, or nothing for as usual.
  final String? value;
  final List<String> units;

  /// What is there as soon as somebody wants an own one.
  final String first;

  /// `usual`, `own`, and `none` where that is not the same as usual, with their words.
  final Map<String, String> ways;
  final ValueChanged<String?> onSet;
  final bool isWhole, isLast;

  @override
  State<Limit> createState() => _LimitState();
}

class _LimitState extends State<Limit> {
  /// While somebody types, and until the core has it.
  String? _typed;
  Timer? _timer;

  static const _pause = Duration(milliseconds: 600);

  Most? get _now => readMost(widget.value);

  @override
  void didUpdateWidget(Limit old) {
    super.didUpdateWidget(old);
    if (old.value != widget.value && _now?.number == _typed?.trim()) _typed = null;
  }

  @override
  void dispose() {
    // It was typed, and the window closes. The core still hears it.
    if (_timer?.isActive ?? false) _set();
    super.dispose();
  }

  bool get _isGood => _typed == null || isAmount(_typed!, isWhole: widget.isWhole);

  void _type(String text) {
    setState(() => _typed = text);
    _timer?.cancel();
    if (_isGood) _timer = Timer(_pause, _set);
  }

  void _set() {
    _timer?.cancel();
    final now = _now;
    if (now != null && _typed != null && _isGood) widget.onSet('${_typed!.trim()} ${now.unit}');
  }

  void _way(String way) {
    _timer?.cancel();
    _typed = null;
    widget.onSet(switch (way) { 'own' => widget.first, 'none' => 'none', _ => null });
  }

  @override
  Widget build(BuildContext context) {
    final Limit(:words, :ways, :units, :value) = widget;
    final now = _now, way = now != null ? 'own' : value == 'none' && ways.containsKey('none') ? 'none' : 'usual', number = _typed ?? now?.number ?? '';
    return SettingRow(
      words, about: _isGood ? widget.about : 'Write a ${widget.isWhole ? 'whole ' : ''}number above 0', isWrong: !_isGood, isLast: widget.isLast,
      child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
        PickList(words: words, value: way, all: [for (final MapEntry(:key, value: said) in ways.entries) Choice(key, words: said)], onPick: _way),
        if (now != null) ...[
          TextField(words: '$words, how much', value: number, letters: 5, isWrong: !_isGood, onType: _type, onEnter: _set, onLeave: () => _timer?.isActive ?? false ? _set() : null),
          PickList(
            words: '$words, the unit', value: now.unit, all: [for (final unit in {...units, now.unit}) Choice(unit)],
            // Without a good number, the one that counts now stays.
            onPick: (unit) => widget.onSet('${_isGood ? number.trim() : now.number} $unit'),
          ),
        ],
      ]),
    );
  }
}
