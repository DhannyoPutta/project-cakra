// What stands above a table and in its first line: the search, the filters, and the order.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/here.dart';
import '../giving/give_buttons.dart';
import '../look/path.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/calendar.dart';
import '../parts/choice.dart';
import '../parts/days.dart';
import '../parts/field.dart';
import '../parts/hint.dart';
import '../parts/menu.dart';
import '../parts/message.dart';
import '../parts/on_line.dart';
import '../parts/popup.dart';
import '../parts/tag.dart';
import '../state.dart';
import 'sift.dart';
import 'sifter.dart';

/// From here on, a panel has room for words that another place says too.
const roomy = 620.0;

/// What the table is, and the search and the filters.
class SiftBar extends StatefulWidget {
  const SiftBar({super.key, required this.title, required this.canSift, required this.sifter, required this.table, this.give});
  final ({String name, String from}) title;

  /// Nobody searches one row.
  final bool canSift;
  final Sifter sifter;
  final Rows table;
  final Give? give;

  static const height = Heights.row + 2 * Gaps.s;

  @override
  State<SiftBar> createState() => _SiftBarState();
}

class _SiftBarState extends State<SiftBar> {
  final _search = FocusNode();

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final SiftBar(:title, :canSift, :sifter, :table, :give) = widget;
    final look = Look.of(context), colours = look.colours, sift = sifter.sift, filters = sift.filters;
    Widget words(String words, TextStyle style) =>
        Hint(words: words, child: Text(words, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: style));
    return Container(
      height: SiftBar.height, padding: const EdgeInsets.symmetric(horizontal: Gaps.l), color: colours.panel,
      child: CustomMultiChildLayout(delegate: _InBar(), children: [
        LayoutId(id: 'sign', child: CustomPaint(size: const Size.square(18), painter: _TableSign(colours.main, colours.panel))),
        LayoutId(id: 'name', child: Semantics(header: true, child: words(title.name, look.words(size: Fonts.title, line: 22, weight: Fonts.strong)))),
        if (title.from.isNotEmpty) LayoutId(id: 'from', child: words(title.from, look.words(size: Fonts.calm, line: 22, colour: colours.soft))),
        if (canSift) LayoutId(id: 'search', child: TextField(
          words: 'Search all columns', hint: 'Search all columns', isSearch: true, width: double.infinity, value: sift.search, focus: _search,
          onType: (search) => sifter.change(sift.copy(search: search), isTyped: true),
        )),
        if (filters.isNotEmpty) LayoutId(id: 'chips',
            child: Semantics(container: true, explicitChildNodes: true, label: 'Filters', child: SingleChildScrollView(
          scrollDirection: Axis.horizontal, primary: false,
          child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
            for (final filter in filters)
              Chip(key: ValueKey(filter.column), filterWords(filter), remove: 'Remove the filter of ${filter.column}', onRemove: () {
                // The button goes away.
                _search.requestFocus();
                sifter.change(sift.copy(filters: [for (final one in filters) if (one != filter) one]));
              }),
          ]),
        ))),
        LayoutId(id: 'many', child: OrNothing(child: Semantics(liveRegion: true, child: Text(
          sifter.isSlow ? 'Reading all rows…' : sizeWords(sift, table), maxLines: 1, softWrap: false,
          style: look.words(size: Fonts.small, line: 22, colour: colours.soft),
        )))),
        if (give != null) LayoutId(id: 'give', child: OnLine(child: GiveButtons(give))),
        if (sifter.isSlow) LayoutId(id: 'stop', child: Button('Stop', isLow: true, onPress: sifter.stop)),
      ]),
    );
  }
}

/// In one line. Where it is narrow, first the place of the file gets shorter, then the filters and
/// the search, and then the name. If that is not enough, it does not say how large the table is, and
/// then not how it is called.
class _InBar extends MultiChildLayoutDelegate {
  _InBar();
  static const _search = 200.0, _least = 120.0, _called = 0.45, _leastName = 48.0;

  @override
  void performLayout(Size size) {
    double lay(String id, double most, {double least = 0}) =>
        hasChild(id) ? layoutChild(id, BoxConstraints(minWidth: least, maxWidth: max(least, most), maxHeight: size.height)).width : 0;
    void put(String id, double x, double high) => positionChild(id, Offset(x, ((size.height - high) / 2).roundToDouble()));
    var x = lay('sign', size.width) + Gaps.s, end = size.width;
    put('sign', 0, 18);
    void atEnd(String id, double high, [double most = double.infinity]) {
      final wide = lay(id, most);
      if (wide == 0) return;
      put(id, end -= wide, high);
      end -= Gaps.s;
    }

    atEnd('give', Fonts.line);
    atEnd('stop', Heights.low);
    // What the search needs, with what is around it.
    final others = hasChild('search') ? _least + 2 * Gaps.s : 0.0;
    atEnd('many', 22, max(0, end - x - _leastName - others));
    final rest = max(0.0, end - x - others);
    // A letter or two of it say nothing, and the panel says above what is open.
    final most = rest < _leastName ? 0.0 : min(_called * size.width, rest), name = lay('name', most);
    put('name', x, 22);
    if (name > 0) x += name + Gaps.s;
    if (hasChild('from')) {
      // Without the name, a few letters say nothing.
      final room = size.width + 2 * Gaps.xl < roomy ? 0.0 : most - name - Gaps.s, from = lay('from', room < Gaps.xl ? 0 : room);
      put('from', x, 22);
      if (from > 0) x += from + Gaps.s;
    }
    if (!hasChild('search')) return;
    if (name > 0) x += Gaps.s;
    final room = max(0.0, end - x), hasChips = hasChild('chips');
    // The search gets narrower ten times as easily.
    final chips = hasChips ? lay('chips', max(0, room - Gaps.s - _least)) : 0.0;
    final search = lay('search', _searchIn(room - (hasChips ? chips + Gaps.s : 0)), least: _searchIn(room - (hasChips ? chips + Gaps.s : 0)));
    put('search', x, Heights.row);
    if (hasChips) put('chips', x + search + Gaps.s, Heights.item);
  }

  static double _searchIn(double room) => max(0, min(room, _search));

  @override
  bool shouldRelayout(_InBar old) => false;
}

class _TableSign extends CustomPainter {
  const _TableSign(this.solid, this.line);
  final Color solid, line;

  @override
  void paint(Canvas canvas, Size size) {
    final sign = icons['table']!;
    canvas
      ..scale(size.width / 14)
      ..drawPath(pathOf(sign.solid), Paint()..color = solid)
      ..drawPath(pathOf(sign.line), Paint()
        ..color = line
        ..style = PaintingStyle.stroke
        ..strokeWidth = Shapes.lineSign);
  }

  @override
  bool shouldRepaint(_TableSign old) => old.solid != solid || old.line != line;
}

/// What somebody wants to do with a table, before all of it is read.
class AskFirst extends StatelessWidget {
  const AskFirst({super.key, required this.before, required this.name, required this.onLeave});
  final Before before;

  /// What the table is called.
  final String name;
  final VoidCallback onLeave;

  @override
  Widget build(BuildContext context) {
    final (:asks, :deed, :go) = before;
    final look = Look.of(context), style = look.words(size: Fonts.calm);
    return Semantics(container: true, explicitChildNodes: true, label: 'Before the whole table is read', child: Container(
      width: double.infinity, color: look.colours.panel, padding: const EdgeInsets.fromLTRB(Gaps.l, 0, Gaps.l, Gaps.s),
      child: Wrap(spacing: Gaps.s, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
        Semantics(liveRegion: true, child: Text.rich(TextSpan(style: style, children: [
          TextSpan(text: '${deed.words} '),
          if (deed.column case final column?) TextSpan(text: '$column ', style: const TextStyle(fontWeight: Fonts.strong)),
          const TextSpan(text: 'reads all of '),
          TextSpan(text: name, style: look.words(size: Fonts.calm, isCode: true)),
          const TextSpan(text: ': '),
          if (asks.grade == null)
            TextSpan(text: 'nobody knows how heavy that is', style: TextStyle(color: look.colours.note))
          else ...[
            TextSpan(text: large(asks.words), style: TextStyle(color: look.tone(asks.grade))),
            TextSpan(text: ', ${asks.work}'),
          ],
          const TextSpan(text: '.'),
        ]))),
        Button(deed.button, kind: 'main', onPress: go),
        Button('Leave it', onPress: onLeave),
      ]),
    ));
  }
}

/// Why the rows did not come, and what one can do then.
class SiftTrouble extends StatelessWidget {
  const SiftTrouble({super.key, required this.problem, required this.sifter});
  final String problem;
  final Sifter sifter;

  @override
  Widget build(BuildContext context) => Container(
    width: double.infinity, color: Look.of(context).colours.panel, padding: const EdgeInsets.fromLTRB(Gaps.l, 0, Gaps.l, Gaps.s),
    child: Message(
      kind: 'note', acts: [if (!sifter.sift.isNothing) Button('Show the table as it is', isLow: true, onPress: () => sifter.change(const Sift()))],
      child: Text(sentence(problem)),
    ),
  );
}

/// What one column has to be. `onAsk` comes instead of its values, if it is heavy to find them.
class FilterOf extends StatefulWidget {
  const FilterOf({
    super.key, required this.column, required this.near, required this.opener, required this.sifter, required this.step, required this.result,
    required this.version,
    required this.onAsk, required this.onClose,
  });

  final TableColumn column;

  /// A day that it has.
  final String near;
  final FocusNode opener;
  final Sifter sifter;
  final String step, result, version;
  final ValueChanged<HeavyRead> onAsk;
  final VoidCallback onClose;

  @override
  State<FilterOf> createState() => _FilterOfState();
}

class _FilterOfState extends State<FilterOf> {
  Filter get _none => Filter(widget.column.name, widget.column.type);
  Filter get _own => widget.sifter.sift.filters.where((one) => one.column == widget.column.name).firstOrNull ?? _none;

  void _change(Filter next, {bool isTyped = false}) {
    final sift = widget.sifter.sift;
    widget.sifter.change(sift.copy(filters: withFilter(sift.filters, next)), isTyped: isTyped);
  }

  @override
  Widget build(BuildContext context) {
    final FilterOf(:column, :near, :opener, :onClose) = widget;
    final own = _own, way = wayOf(column.type), isThere = own != _none;
    return Popup(title: 'Filter ${column.name}', opener: opener, onClose: onClose, children: [
      Padding(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
        child: way == 'values' ? _values(own) : Wrap(runSpacing: Gaps.s, children: [
          // The gap is part of the first, because a `Wrap` leaves its own gaps out of its natural width.
          Padding(padding: EdgeInsets.only(right: way == 'day' ? Gaps.l : 0), child: _Ends([
            ('From', TextField(
              words: 'From', isFirst: true, isWrong: own.from.trim().isNotEmpty && endOf(own.from, way) == null,
              hint: way == 'day' ? 'such as 2026-03-31' : 'any',
              width: double.infinity, value: own.from, onType: (text) => _change(own.copy(from: text), isTyped: true),
            )),
            ('Up to', TextField(
              words: 'Up to', isWrong: own.to.trim().isNotEmpty && endOf(own.to, way) == null, hint: way == 'day' ? 'such as 2026-03-31' : 'any',
              width: double.infinity, value: own.to, onType: (text) => _change(own.copy(to: text), isTyped: true),
            )),
          ])),
          if (way == 'day') Days(from: dayIn(own.from), to: dayIn(own.to), near: near, onPick: (days) => _change(withDays(own, days))),
        ]),
      ),
      if (isThere) Item('Remove this filter', isApart: true, onPress: () {
        opener.requestFocus();
        _change(_none);
        onClose();
      }),
    ]);
  }

  Widget _values(Filter own) {
    final FilterOf(:column, :step, :result, :version, :sifter, :onAsk) = widget;
    return Load<({List<Counted>? all})>(
      what: (column.name, version),
      load: (server, signal) async {
        final found = await server.values(step, {'result': result, 'column': column.name, 'knows': sifter.knows}, signal: signal);
        if (found.containsKey('values')) {
          sifter.know();
          return (all: countedIn(found));
        }
        if (!signal.isOver) onAsk(HeavyRead(found['asks']));
        // This window goes away.
        await signal.over;
        throw const Aborted();
      },
      builder: (context, found, problem) => _OfValues(own: own, found: found, problem: problem, onChange: _change),
    );
  }
}

/// Fields with their names on the left.
class _Ends extends StatelessWidget {
  const _Ends(this.all);
  final List<(String, Widget)> all;

  @override
  Widget build(BuildContext context) => SizedBox(width: 216, child: Column(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
    for (final (words, field) in all)
      Row(children: [ExcludeSemantics(child: SizedBox(width: 48, child: Text(words, maxLines: 1, softWrap: false))), Expanded(child: field)]),
  ]));
}

/// `found` has no list if there are too many of them.
class _OfValues extends StatelessWidget {
  const _OfValues({required this.own, required this.found, required this.problem, required this.onChange});
  final Filter own;
  final ({List<Counted>? all})? found;
  final String? problem;
  final void Function(Filter next, {bool isTyped}) onChange;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, soft = look.words(size: Fonts.calm, line: Fonts.line, colour: colours.soft);
    final problem = this.problem, found = this.found, among = own.among;
    if (problem != null) return Text(sentence(problem), style: soft);
    if (found == null) return Text('Looking at its values…', style: soft);
    final all = found.all;
    if (all == null) {
      return _Ends([('Has', TextField(
        words: 'Text that it has', hint: 'part of the text', width: double.infinity, value: own.has,
        onType: (has) => onChange(own.copy(has: has), isTyped: true),
      ))]);
    }
    final values = [for (final one in all) one.value];
    void keep(List<String?>? among) => onChange(Filter(own.column, own.type, among: among));
    return SizedBox(width: 216, child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      Container(
        margin: const EdgeInsets.only(bottom: Gaps.xs), decoration: BoxDecoration(border: Border(bottom: BorderSide(color: colours.edge, width: Shapes.line))),
        child: Tick('All', isWide: true, isOn: among == null, isSome: among != null && among.isNotEmpty, onTurn: (_) => keep(among == null ? const [] : null)),
      ),
      for (final (:value, :many) in all)
        Tick(
          '${seenAs(value)}, ${inGroups(many)}', isWide: true, isOn: among == null || among.contains(value), onTurn: (_) => keep(toggled(values, among, value)),
          child: Row(spacing: Gaps.s, children: [
            Expanded(child: Text(
              seenAs(value), maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis,
              style: value == null || value.trim().isEmpty ? TextStyle(color: colours.soft) : null,
            )),
            Text(inGroups(many), style: TextStyle(color: colours.soft)),
          ]),
        ),
    ]));
  }
}
