// The menu on the canvas that adds a chart of a result. One press takes it, with columns that fit.

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../core/door.dart';
import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/field.dart';
import '../parts/flow.dart';
import '../parts/list.dart';
import '../parts/menu.dart';
import '../parts/message.dart';
import '../state.dart';
import '../views/choosing.dart';
import '../views/fields.dart';
import '../views/making.dart';
import '../views/view_card.dart' show Once;
import '../views/views.dart';
import 'charts.dart';

class NewChart extends StatefulWidget {
  const NewChart({super.key, required this.from, required this.chosen, required this.parts, required this.state, required this.onAdd, required this.onAsk});

  /// The result where the wire was pulled. Without it, one can choose.
  final String? from;

  /// What to begin with then: a step.
  final String? chosen;
  final List<PartKind> parts;
  final Project state;

  /// Gets the fields of the new card. Gives why it is not there, or nothing if it is.
  final Future<String?> Function(Json fields) onAdd;

  /// It needs something more, which the form asks for.
  final ValueChanged<Show> onAsk;

  @override
  State<NewChart> createState() => _NewChartState();
}

class _NewChartState extends State<NewChart> {
  late String _picked;
  String _words = '';
  String? _why;
  bool _isSending = false;
  final _fits = Once<List<Fit>>();

  @override
  void initState() {
    super.initState();
    final all = drawable(widget.state.steps ?? const []), chosen = widget.chosen;
    _picked = (all.where((one) => one.name == chosen || one.name.startsWith('$chosen.')).firstOrNull ?? all.firstOrNull)?.name ?? '';
  }

  Future<void> _send(Future<String?> sending) async {
    setState(() => _isSending = true);
    final why = await sending;
    if (!mounted) return;
    setState(() {
      _why = why;
      _isSending = false;
    });
  }

  /// Only a look at the rows tells whether they fit. If not, the form shows why.
  Future<String?> _take(Show show) async {
    try {
      final figure = await Here.of(context).figure({'part': show.part, 'settings': show.settings});
      if (figure['is'] != 'nothing') return await widget.onAdd({'show': show.json});
    } on Refusal {
      // Its form shows why.
    } on Object catch (error) {
      return wordsOf(error);
    }
    if (mounted) widget.onAsk(show);
    return null;
  }

  void _choose(Fit fit) {
    if (fit.lacks != null || _isSending) return;
    isReady(fit) ? _send(_take(fit.show)) : widget.onAsk(fit.show);
  }

  @override
  Widget build(BuildContext context) {
    final NewChart(:from, :parts, :state, :onAdd) = widget;
    final steps = state.steps ?? const <Step>[], sources = drawable(steps), look = Look.of(context), calm = look.words(size: Fonts.calm, line: Fonts.line);
    final soft = calm.copyWith(color: look.colours.soft), source = sources.where((one) => one.name == (from ?? _picked)).firstOrNull;
    final own = source == null ? null : sourceOf(source.name, steps);
    if (source == null || own == null) return Text('There is no table or image to draw yet. Add data or a step first.', style: soft);
    final step = own.step, strong = calm.copyWith(fontWeight: FontWeight.w700);
    final trouble = _why == null ? null : Message(kind: 'note', isSaid: true, child: Named(_why!));
    Widget all(List<Widget?> children) => Semantics(
      container: true, explicitChildNodes: true, label: 'Chart of ${source.name}',
      child: DefaultTextStyle(style: calm, child: widgets.Column(
        crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
          if (from == null) Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
            Text('Chart of', style: strong),
            Flexible(child: PickList(
              isCode: true, words: 'Result', value: source.name, all: [for (final one in sources) Choice(one.name)], onPick: (name) => setState(() => _picked = name),
            )),
          ]) else Text.rich(TextSpan(text: 'Chart of ', style: strong, children: [
            TextSpan(text: source.name, style: look.words(size: Fonts.calm, line: Fonts.line, isCode: true, weight: FontWeight.w700)),
          ])),
          ...children.nonNulls,
        ],
      )),
    );
    if (step.standing.is_ == 'inside') {
      return all([
        Named(
          '`${step.name}` runs inside other steps, so its columns are not known yet. Begin with a small table. Then it keeps its result, and the table can become a chart.',
          style: soft,
        ),
        Button('Add the table', kind: 'main', isOff: _isSending, onPress: () => _send(onAdd({'table': source.name, 'rows': 5}))),
        trouble,
      ]);
    }
    if (!isThere(own)) return all([Text('${noResultYet(step.kind)} Its columns are known when it ran, and then you can add a chart.', style: soft)]);
    return ColumnsIn(source.is_ == 'table' ? source.name : '', state: state, builder: (context, columns) {
      final known = source.is_ == 'images' ? const <Column>[] : columns, images = sources.where((one) => one.is_ == 'images').firstOrNull?.name ?? '';
      final rows = step.results.length == 1 ? step.rows : null;
      final fits = _fits.of((source, known, images, rows, parts), () => known == null ? const [] : fitting(parts, source, images, known, rows: rows));
      final seen = found(fits, _words);
      return all([
        TextField(
          words: 'Search all charts', hint: 'Search, for example “spread”', isSearch: true, isFirst: true, width: double.infinity, value: _words,
          onType: (words) => setState(() => _words = words),
          onEnter: () {
            // The last letters may not be drawn yet.
            final first = found(fits, _words).where((fit) => fit.lacks == null).firstOrNull;
            if (first != null) _choose(first);
          },
        ),
        // It gives way first where the board is low.
        if (seen.isNotEmpty) Flexible(child: ConstrainedBox(constraints: const BoxConstraints(maxHeight: 300), child: OwnScroll(
          padding: const EdgeInsets.only(right: Gaps.xs),
          child: InColumns(count: 3, children: [
            for (final fit in seen) Tile(
              fit.part, key: ValueKey(fit.part.name), isOff: fit.lacks != null, below: fit.lacks ?? (fit.asks == null ? null : 'Asks for: ${fit.asks!.toLowerCase()}'),
              onPress: () => _choose(fit),
            ),
          ]),
        )))
        else if (known != null && parts.isNotEmpty) Text('No chart has these words.', style: soft),
        trouble,
        Text('It takes columns that fit, so the chart shows at once.', style: look.words(size: Fonts.small, line: Fonts.line, colour: look.colours.soft)),
      ]);
    });
  }
}
