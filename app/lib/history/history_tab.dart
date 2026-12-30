// The tab with the earlier runs: what changed from one to the next, how the values moved, and how
// much room their results take. A click shows the project as it was then.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/field.dart';
import '../parts/list.dart' show wideOf;
import '../parts/press.dart';
import '../pieces.dart';
import '../state.dart';
import 'comparing.dart';
import 'history.dart';
import 'looking.dart';

class HistoryTab extends StatefulWidget {
  const HistoryTab({super.key, required this.history, required this.state, required this.pictureOf});
  final History history;

  /// The project as it is now, also while an earlier run shows.
  final Project state;

  /// Draws a picture that is a result, for two of them next to each other.
  final PictureOf pictureOf;

  @override
  State<HistoryTab> createState() => _HistoryTabState();
}

class _HistoryTabState extends State<HistoryTab> {
  Signal _signal = Signal();

  static bool _isRunning(Project state) => state.run != null && !state.run!.isLight;

  void _refresh() {
    _signal.abort();
    widget.history.refresh(_signal = Signal());
  }

  @override
  void initState() {
    super.initState();
    _refresh();
  }

  @override
  void didUpdateWidget(HistoryTab old) {
    super.didUpdateWidget(old);
    // Also when a run begins, because it is in the list from then on.
    if (old.history != widget.history || old.state.looks != widget.state.looks || _isRunning(old.state) != _isRunning(widget.state)) _refresh();
  }

  @override
  void dispose() {
    _signal.abort();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: widget.history, builder: (context, _) {
    final HistoryTab(:history, :state, :pictureOf) = widget;
    final History(:list, :problem, :pair) = history;
    final look = Look.of(context);
    Widget soft(String text) => Text(text, style: look.words(colour: look.colours.soft));
    if (problem != null) return soft(sentence(problem));
    if (list == null) return const SizedBox();
    if (pair != null) return Compare(pair: pair, list: list, history: history, version: '${state.looks}', pictureOf: pictureOf);
    if (list.runs.isEmpty) return soft(noRunsWords(list));
    return _Runs(list: list, history: history, isRunning: _isRunning(state) || state.isRunningElsewhere);
  });
}

class _Runs extends StatelessWidget {
  const _Runs({required this.list, required this.history, required this.isRunning});
  final PastList list;
  final History history;
  final bool isRunning;

  /// With less room, how the values moved and what it cost stand below what changed.
  static const _narrow = 560.0;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, runs = list.runs, newest = runs.first.id;
    return DefaultTextStyle(style: look.words(size: Fonts.calm), child: LayoutBuilder(builder: (context, room) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m,
      children: [
        for (final (:day, runs: some) in byDay(runs))
          Semantics(
            container: true, explicitChildNodes: true, label: day,
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
              Semantics(header: true, child: Text(day, style: look.words(size: Fonts.point, colour: colours.soft))),
              _Wider(by: Gaps.l, child: _Day(
                runs: some, history: history, isNarrow: room.maxWidth < _narrow, isRunning: (run) => isRunning && run.id == newest && !run.isKept,
              )),
            ]),
          ),
        DefaultTextStyle.merge(style: TextStyle(color: colours.soft), child: Wrap(
          spacing: Gaps.m, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            _Limit(list: list, history: history),
            if (list.hasMore) Button('Show older runs', kind: 'text', isOff: history.isSending, onPress: history.more),
          ],
        )),
      ],
    )));
  }
}

/// The runs of a day. Their times and what they cost have one width each, so that all begins at
/// one edge.
class _Day extends StatelessWidget {
  const _Day({required this.runs, required this.history, required this.isNarrow, required this.isRunning});
  final List<PastRow> runs;
  final History history;
  final bool isNarrow;
  final bool Function(PastRow run) isRunning;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), scaler = MediaQuery.textScalerOf(context);
    final time = look.words(size: Fonts.calm).copyWith(fontFeatures: const [FontFeature.tabularFigures()]),
          small = time.copyWith(fontSize: Fonts.point, color: look.colours.soft);
    final costs = [for (final run in runs) costOf(run, isRunning: isRunning(run))];
    double widest(Iterable<String> all, TextStyle style) => all.map((one) => wideOf(one, style, scaler)).fold(0.0, max).ceilToDouble();
    final wideTime = widest(runs.map((run) => whenOf(run.at).time), time);
    final wideCost = widest(costs.nonNulls.map((cost) => '${cost.words}${cost.grade == null ? '' : ', ${cost.grade}'}'), small);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      for (final (i, run) in runs.indexed)
        _One(
          key: ValueKey(run.id), run: run, history: history, cost: costs[i], isNarrow: isNarrow, time: time,
          small: small, wideTime: wideTime, wideCost: wideCost,
        ),
    ]);
  }
}

class _One extends StatelessWidget {
  const _One({
    super.key, required this.run, required this.history, required this.cost, required this.isNarrow, required this.time,
    required this.small, required this.wideTime,
    required this.wideCost,
  });

  final PastRow run;
  final History history;
  final ({String words, String? tone, String? grade})? cost;
  final bool isNarrow;
  final TextStyle time, small;
  final double wideTime, wideCost;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, when = whenOf(run.at).time, isShown = history.then?.past.id == run.id, cost = this.cost;
    final words = run.hasStar ? 'Do not keep this run for good' : 'Keep this run for good', bad = run.bad, changes = run.changes;
    TextStyle? tone(String? tone) => tone == null ? null : TextStyle(color: look.tone(tone));
    final what = Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      if (changes.isNotEmpty || bad.isEmpty)
        Text.rich(TextSpan(children: [
          for (final (i, change) in changes.indexed) ...[if (i > 0) const TextSpan(text: ', '), ...pieceSpans(change, look, hasNames: true)],
        ])),
      if (bad.isNotEmpty) Text(apart(bad.join(', ')), style: tone('extreme')),
    ]);
    final moved = Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      for (final value in run.values)
        Text.rich(style: small, TextSpan(children: [
          apartSpan(value.name), const TextSpan(text: ' '),
          if (value.before case final before?) ...[apartSpan(before), const TextSpan(text: ' → ')],
          apartSpan(value.now, value.before == null ? null : TextStyle(color: colours.note, fontWeight: Fonts.strong)),
        ])),
    ]);
    final took = cost == null ? null : Text.rich(style: small, TextSpan(children: [
      TextSpan(text: cost.words, style: tone(cost.tone)),
      if (cost.grade != null) ...[const TextSpan(text: ', '), TextSpan(text: cost.grade, style: tone(cost.grade))],
    ]));
    const half = EdgeInsets.symmetric(horizontal: Gaps.s);
    return Semantics(container: true, explicitChildNodes: true, child: Container(
      decoration: BoxDecoration(color: isShown ? colours.card : null, border: Border(bottom: BorderSide(color: colours.gridStrong, width: Shapes.line))),
      // It marks the run that shows, and takes no room.
      foregroundDecoration: isShown ? BoxDecoration(border: Border(left: BorderSide(color: colours.main, width: Shapes.lineChosen))) : null,
      padding: const EdgeInsets.only(bottom: Shapes.line),
      child: Stack(children: [
        Padding(
          padding: const EdgeInsets.only(left: Gaps.m + Heights.low + Gaps.xs),
          child: Press(
            onPress: () => history.look(run.id), round: 0, ring: -Shapes.focus,
            builder: (context, now) => Semantics(selected: isShown ? true : null, child: Container(
              color: now.isOver ? colours.hover : null, constraints: const BoxConstraints(minHeight: Heights.low + Gaps.xs),
              padding: const EdgeInsets.fromLTRB(Gaps.xs, Gaps.s, Gaps.l, Gaps.s),
              child: Row(crossAxisAlignment: CrossAxisAlignment.baseline, textBaseline: TextBaseline.alphabetic, children: [
                SizedBox(width: wideTime, child: Text(when, style: time)), const SizedBox(width: Gaps.s),
                if (isNarrow)
                  Expanded(child: Padding(padding: half.copyWith(right: 0), child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [what, moved, ?took],
                  )))
                else ...[
                  Expanded(flex: 13, child: Padding(padding: half, child: what)), Expanded(flex: 10, child: Padding(padding: half, child: moved)),
                  const SizedBox(width: Gaps.s), SizedBox(width: wideCost, child: took),
                ],
              ]),
            )),
          ),
        ),
        Positioned(left: Gaps.m, top: Gaps.xs, child: SignButton(
          words: words, about: '$words: $when', sign: Signs.star, isLow: true, isOn: run.hasStar, onPress: () => history.star(run.id, !run.hasStar),
        )),
      ]),
    ));
  }
}

/// How much room the results may take, and a field to change that.
class _Limit extends StatefulWidget {
  const _Limit({required this.list, required this.history});
  final PastList list;
  final History history;

  @override
  State<_Limit> createState() => _LimitState();
}

class _LimitState extends State<_Limit> {
  String? _text, _why;
  final _change = FocusNode();

  @override
  void dispose() {
    _change.dispose();
    super.dispose();
  }

  void _close() {
    setState(() => _text = _why = null);
    // The field goes away, and whoever uses the keyboard should not get lost.
    WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _change.requestFocus() : null);
  }

  Future<void> _send() async {
    final why = await widget.history.limit(_text!);
    if (!mounted || _text == null) return;
    why == null ? _close() : setState(() => _why = why);
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
    _close();
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final list = widget.list, room = list.room, look = Look.of(context), text = _text;
    if (text == null) {
      return Wrap(spacing: Gaps.m, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
        Text(roomWords(list), style: room.isOver ? TextStyle(color: look.colours.note) : null),
        Button('Change the limit', kind: 'text', focus: _change, onPress: () => setState(() => _text = room.limit ?? 'none')),
      ]);
    }
    const words = 'Results of earlier runs may take';
    final wrong = _why == null ? null : sentence(_why!);
    // Why it is wrong is longer than the letters of a limit.
    final wide = wrong == null ? null : wideOf(wrong, look.words(size: Fonts.small), MediaQuery.textScalerOf(context)).ceilToDouble() + 1;
    return Focus(canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey, child: SizedBox(width: double.infinity, child: Column(
      crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.s,
      children: [
        Wrap(spacing: Gaps.m, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
          const ExcludeSemantics(child: Text(words)),
          TextField(
            words: words, letters: 10, width: wide, isFirst: true, value: text, wrong: wrong, onType: (text) => setState(() => _text = text), onEnter: _send,
          ),
          Buttons(children: [Button('Set the limit', kind: 'main', onPress: _send), Button('Cancel', onPress: _close)]),
        ]),
        Text('Such as 20 GB, or none. When it is full, what is quick to make again goes first. Runs with a star stay.',
          style: look.words(size: Fonts.point, colour: look.colours.soft)),
      ],
    )));
  }
}

/// Goes over both sides by so much, into the room that the tab leaves at its edges.
class _Wider extends SingleChildRenderObjectWidget {
  const _Wider({required this.by, required Widget super.child});
  final double by;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderWider(by);
  @override
  void updateRenderObject(BuildContext context, _RenderWider wider) => wider.by = by;
}

class _RenderWider extends RenderShiftedBox {
  _RenderWider(this._by) : super(null);
  double _by;
  set by(double by) {
    if (_by == by) return;
    _by = by;
    markNeedsLayout();
  }

  BoxConstraints _inner(BoxConstraints room) => BoxConstraints.tightFor(width: room.maxWidth + 2 * _by);

  @override
  Size computeDryLayout(BoxConstraints constraints) => constraints.constrain(Size(constraints.maxWidth, child!.getDryLayout(_inner(constraints)).height));

  @override
  void performLayout() {
    child!.layout(_inner(constraints), parentUsesSize: true);
    size = constraints.constrain(Size(constraints.maxWidth, child!.size.height));
    (child!.parentData! as BoxParentData).offset = Offset(-_by, 0);
  }

  @override
  bool hitTest(BoxHitTestResult result, {required Offset position}) =>
      position.dy >= 0 && position.dy < size.height && hitTestChildren(result, position: position);
}
