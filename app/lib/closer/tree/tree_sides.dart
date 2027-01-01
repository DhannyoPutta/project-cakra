// Around the branches: all fields on the left, which of them need the room below, and the picked
// value on the right, with what the same field has everywhere else.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/words.dart' show numberWords, percentWords;
import '../../parts/press.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups;
import '../around.dart';
import 'nodes.dart';
import 'tree_lens.dart';
import 'tree_view.dart' show wordsFor;

const _kinds = {'object': 'fields in it', 'list': 'list', 'text': 'text', 'number': 'number', 'yes_no': 'yes or no', 'null': 'nothing'};

String _kindsOf(Field field) => field.has.isEmpty ? 'nothing' : field.has.map((one) => _kinds[one]!).join(' or ');

class TreeGroups extends StatelessWidget {
  const TreeGroups(this.lens, {super.key});
  final TreeLens lens;

  static const _most = 300;

  @override
  Widget build(BuildContext context) {
    final isList = _isList(lens), look = Look.of(context);
    // What all things in the list have in front says nothing.
    final fields = [for (final one in lens.fields) if (one.way.length > (isList ? 1 : 0)) one];
    return sideOf(about: 'What is in it', [
      if (lens.brokenLines > 0) ...[
        const SideTitle('Broken'),
        SideRow('Lines that are no JSON', many: inGroups(lens.brokenLines), colour: look.colours.extreme, onPress: () => unawaited(lens.next(1, {'kind': 'broken'}))),
      ],
      if (lens.broken case final broken?) Padding(
        padding: const EdgeInsets.only(top: Gaps.s), child: Text('✕ Broken at byte ${inGroups(broken['at'])}: ${broken['why']}. What comes before it shows.', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.extreme)),
      ),
      if (fields.isNotEmpty) const SideTitle('Fields, and how many have them'),
      for (final one in fields.take(_most)) _row(one, isList ? one.way.sublist(1) : one.way),
      if (fields.length > _most) Note('${inGroups(fields.length - _most)} more fields. The search finds them.'),
      if (lens.hasMoreFields) const Padding(padding: EdgeInsets.only(top: Gaps.s), child: Note('There are more fields than can be told apart. Their names may be data themselves.')),
    ]);
  }

  /// What everybody has needs no bar, so that the others are seen.
  Widget _row(Field one, List<String?> way) {
    final share = one.times / max(1, one.of), isWhole = one.isInList || share >= 1, empty = one.kinds['null'] as int;
    return SideRow(
      fieldName(way), isCode: true, isOn: lens.field?.at == one.at, onPress: () => lens.pickField(one),
      many: one.isInList ? '${numberWords(share)} each' : isWhole ? (one.has.length > 1 ? '' : _kindsOf(one)) : percentWords(share * 100),
      share: isWhole ? null : share,
      said: isWhole && one.has.length < 2 && empty == 0 ? null : [if (!isWhole || one.has.length > 1 || one.isInList) _kindsOf(one), if (one.has.isNotEmpty && empty > 0) '${inGroups(empty)} with nothing in it'].join(', '),
    );
  }
}

/// Whether the file is one list, so that a record is one thing in it.
bool _isList(TreeLens lens) => lens.fields.isNotEmpty && lens.fields.first.kinds['list'] > lens.fields.first.kinds['object'];

class TreeOverview extends StatelessWidget {
  const TreeOverview(this.lens, {super.key});
  final TreeLens lens;

  /// The fields of one record: of the things in the list, or of the only thing.
  List<Field> get _record {
    final all = lens.fields, isList = _isList(lens), deep = isList ? 2 : 1;
    return [for (final one in all) if (one.way.length == deep && one.way.last != null && (!isList || one.way.first == null)) one]..sort((a, b) => b.bytes - a.bytes);
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), fields = _record;
    if (fields.isEmpty) return const Padding(padding: EdgeInsets.all(Gaps.m), child: Note('There are no fields in it.'));
    final all = fields.fold<int>(0, (all, one) => all + one.bytes), shown = fields.take(8).where((one) => one.bytes / all > 0.01).toList();
    final rest = all - shown.fold<int>(0, (all, one) => all + one.bytes);
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        Text('Which field needs the room: ${sizeWords(all)} together', maxLines: 1, overflow: TextOverflow.ellipsis, style: soft),
        Expanded(child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: 2, children: [
          for (final one in shown) Expanded(flex: max(1, one.bytes * 1000 ~/ all), child: _part(look, one, all)),
          if (rest > 0) Expanded(flex: max(1, rest * 1000 ~/ all), child: ColoredBox(color: look.colours.track, child: _words(look, rest / all > 0.06 ? 'others' : '', rest, all))),
        ])),
      ]),
    );
  }

  Widget _part(Look look, Field one, int all) => Press(
    onPress: () => lens.pickField(one), isOn: lens.field?.at == one.at, ring: -Shapes.focus,
    builder: (context, now) => DecoratedBox(
      decoration: BoxDecoration(
        color: now.isOver ? look.colours.hover : look.colours.seriesCalm,
        border: lens.field?.at == one.at ? Border.all(color: look.colours.main, width: 1.5) : null,
      ),
      child: _words(look, one.way.last!, one.bytes, all),
    ),
  );

  Widget _words(Look look, String name, int bytes, int all) => LayoutBuilder(builder: (context, room) => room.maxWidth < 44 ? const SizedBox.expand() : Padding(
    padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
    child: Wrap(spacing: Gaps.s, clipBehavior: Clip.hardEdge, children: [
      Text(name, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.small, isCode: true)),
      Text(percentWords(bytes / all * 100), maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.small, colour: look.colours.soft)),
    ]),
  ));
}

class TreePicked extends StatelessWidget {
  const TreePicked(this.lens, {super.key});
  final TreeLens lens;

  @override
  Widget build(BuildContext context) {
    final TreeLens(:node, :field, :whole) = lens;
    final look = Look.of(context), own = field ?? (node == null || !node.isKnown ? null : lens.fieldOf(node));
    if (node == null && own == null) return sideOf(const [Note('Click a value to see all of it here, or a field on the left.')], about: 'Picked');
    return sideOf(about: 'Picked', [
      if (node != null) ...[
        Text(node.path.isEmpty ? 'All of it' : node.path, style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong, isCode: true)),
        const SizedBox(height: Gaps.s),
        if (node.kind == 'broken') Text('✕ ${wordsFor(node)}', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.extreme)),
        if (whole != null) ...[
          Text(asPrinted(whole.text), style: look.words(size: Fonts.point, line: Fonts.line, isCode: true), maxLines: 200),
          if (whole.isCut) const Padding(padding: EdgeInsets.only(top: Gaps.s), child: Note('This is only its start.')),
        ],
      ],
      if (own != null && own.way.isNotEmpty) ...[
        SideTitle(node == null || field != null ? fieldName(own.way) : 'The same field everywhere'),
        Facts([
          Facts.one('kind', _kindsOf(own)),
          Facts.one(own.isInList ? 'in all lists' : 'have it', own.isInList ? inGroups(own.times) : '${inGroups(own.times)} of ${inGroups(own.of)}'),
          if (own.kinds['null'] > 0) Facts.one('with nothing in it', inGroups(own.kinds['null'])),
          if (own.different > 0) Facts.one('different values', '${own.hasMoreValues ? 'more than ' : ''}${inGroups(own.different)}'),
          if (own.low case final low?) Facts.one('lowest', numberWords(low.toDouble())),
          if (own.high case final high?) Facts.one('highest', numberWords(high.toDouble())),
          if (own.mean case final mean?) Facts.one('mean', numberWords(mean.toDouble())),
        ]),
        const SizedBox(height: Gaps.s),
        Wrap(spacing: Gaps.s, runSpacing: Gaps.s, children: [
          if (own.times < own.of) Button('Next without it', isLow: true, onPress: () => unawaited(lens.next(1, {'field': own.at, 'is_missing': true}))),
          if (own.kinds['null'] > 0) Button('Next with nothing in it', isLow: true, onPress: () => unawaited(lens.next(1, {'field': own.at, 'kind': 'null'}))),
          if (own.has.length > 1) Button('Next that is ${_kinds[own.has.last]}', isLow: true, onPress: () => unawaited(lens.next(1, {'field': own.at, 'kind': own.has.last}))),
        ]),
        if (own.values.isNotEmpty && own.values.first.count > 1) ...[
          const SideTitle('Most frequent'),
          for (final one in own.values) SideRow(
            one.text.isEmpty ? '(an empty text)' : one.text, many: inGroups(one.count), share: one.count / max(1, own.times), isCode: true,
            onPress: one.text.isEmpty ? null : () => unawaited(lens.next(1, {'field': own.at, 'words': one.text})),
          ),
        ],
      ],
    ]);
  }
}
