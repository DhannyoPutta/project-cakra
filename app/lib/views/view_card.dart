// One card of a view. The order is always the same, whatever the file says first. It only shows
// results that are there, and never starts anything.

import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/rendering.dart' hide Layer;
import 'package:flutter/widgets.dart';

import '../canvas/cards.dart' show hasMistake;
import '../core/door.dart';
import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/hint.dart';
import '../parts/photo.dart';
import '../state.dart';
import 'card_parts.dart';
import 'layers.dart';
import 'views.dart' hide Column;

String colourOf(Layer layer, int index) => layer.colour ?? layerColours[index % layerColours.length];

/// Of a table, if the card does not say how many.
const rowsOfCard = 5;

/// The ground of a card in a view or a story.
class CardGround extends StatelessWidget {
  const CardGround({super.key, required this.child, this.label, this.isWrong = false, this.most = widest});
  final Widget child;
  final String? label;
  final bool isWrong;

  /// It never gets wider.
  final double most;

  /// A wider chart says no more.
  static const widest = 620.0;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), round = BorderRadius.circular(Shapes.roundPanel);
    return Semantics(
      container: true, explicitChildNodes: true, label: label,
      child: Container(
        constraints: BoxConstraints(maxWidth: most), padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m),
        decoration: BoxDecoration(color: look.colours.card, borderRadius: round),
        // An edge that takes no room, so that its words stand as high as those beside it.
        foregroundDecoration: isWrong ? BoxDecoration(border: Border.all(color: look.colours.extreme, width: Shapes.line), borderRadius: round) : null,
        child: DefaultTextStyle(style: look.words(size: Fonts.calm, line: Fonts.line), child: child),
      ),
    );
  }
}

/// Stands so far below what is above it, and with less than 0, over it.
class Below extends SingleChildRenderObjectWidget {
  const Below(this.by, {super.key, required super.child});
  final double by;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderBelow(by);

  @override
  void updateRenderObject(BuildContext context, RenderObject renderObject) => (renderObject as _RenderBelow).by = by;
}

class _RenderBelow extends RenderShiftedBox {
  _RenderBelow(this._by) : super(null);
  double _by;
  set by(double by) {
    if (by == _by) return;
    _by = by;
    markNeedsLayout();
  }

  Size _around(BoxConstraints limits, Size own) => limits.constrain(Size(own.width, (own.height + _by).clamp(0, double.infinity)));

  @override
  double computeMinIntrinsicHeight(double width) => super.computeMinIntrinsicHeight(width) + _by;

  @override
  double computeMaxIntrinsicHeight(double width) => super.computeMaxIntrinsicHeight(width) + _by;

  @override
  Size computeDryLayout(BoxConstraints constraints) => _around(constraints, child!.getDryLayout(constraints.loosen().copyWith(minWidth: constraints.minWidth)));

  @override
  void performLayout() {
    final child = this.child!..layout(constraints.loosen().copyWith(minWidth: constraints.minWidth), parentUsesSize: true);
    (child.parentData! as BoxParentData).offset = Offset(0, _by);
    size = _around(constraints, child.size);
  }
}

/// The title with what stands beside it.
class TitleLine extends StatelessWidget {
  const TitleLine(this.title, {super.key, this.age, this.more, this.isSmall = false});
  final String? title;
  final Widget? age, more;
  final bool isSmall;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return ConstrainedBox(
      constraints: const BoxConstraints(minHeight: Fonts.line),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Expanded(child: Wrap(
          alignment: WrapAlignment.spaceBetween, spacing: Gaps.s,
          children: [
            Semantics(header: true, child: Text(title ?? '', style: look.words(size: Fonts.calm, line: Fonts.line, weight: isSmall ? FontWeight.w700 : Fonts.strong))),
            ?age,
          ],
        )),
        // Higher than the line that it stands in, and makes that no higher.
        if (more != null) SizedBox(width: Gaps.s + Heights.low - Gaps.xs, height: Fonts.line, child: OverflowBox(
          alignment: Alignment.centerLeft, maxWidth: double.infinity, maxHeight: Heights.low, child: Padding(padding: const EdgeInsets.only(left: Gaps.s), child: more),
        )),
      ]),
    );
  }
}

/// What is wrong with a card, and where in its file.
class WrongWords extends StatelessWidget {
  const WrongWords(this.message, {super.key, this.line});
  WrongWords.of(WrongLine wrong, {super.key}) : message = wrong.message, line = wrong.line;
  final String message;
  final int? line;

  @override
  Widget build(BuildContext context) => Named(
    line == null ? large(sentence(message)) : 'Line $line: ${sentence(message)}',
    style: TextStyle(color: Look.of(context).colours.extreme),
  );
}

/// Quiet words of a card, where names are in `these`.
class SoftWords extends StatelessWidget {
  const SoftWords(this.words, {super.key, this.isSmall = false});
  final String words;
  final bool isSmall;

  @override
  Widget build(BuildContext context) =>
      Named(words, style: TextStyle(color: Look.of(context).colours.soft, fontSize: isSmall ? Fonts.small : null, height: isSmall ? Fonts.line / Fonts.small : null));
}

/// Steps of a database cannot have `save`.
const _keeps = 'Add a chart of it on the canvas. Then it keeps its result, and this card can show it too.';

/// `why` is what is in the way now.
String _soonWords(String name, [String? why]) => why == null
    ? '`${stepIn(name)}` comes with this proposal, and has a result after the next run.'
    : '${large(sentence(why))} This proposal changes `${stepIn(name)}`, so that can be different after the next run.';

class ViewCard extends StatelessWidget {
  const ViewCard({
    super.key, required this.shows, required this.state, required this.parts, this.card, this.more, this.coming = const {}, this.isSmall = false, this.isFar = false,
  });

  final Shows shows;
  final Project state;
  final CardParts parts;

  /// Hears which chart shows, for whoever saves it.
  final CardNow? card;

  /// The dots of its menu.
  final Widget? more;

  /// The steps that a proposal changes. What is not there or wrong now can be there after it.
  final Set<String> coming;

  /// On the canvas, and with the canvas far away. Then its title is on the card of the canvas.
  final bool isSmall, isFar;

  @override
  Widget build(BuildContext context) {
    final steps = state.steps ?? const <Step>[], look = Look.of(context), gap = isSmall ? 6.0 : Gaps.s;
    final Shows(:title, :value, :note, :across, :show, :picture, :table, :rows, :text, :style) = shows;
    final layers = [for (final layer in shows.draw) if (isWhole(layer)) layer];
    final about = _About(
      title: title ?? 'without a title',
      // With a large value, the note says what that is.
      hasNote: note != null && value == null, isShared: style is String, isSmall: isSmall, isFar: isFar, gap: gap, state: state, coming: coming, parts: parts, card: card,
    );
    Widget below(Widget child) => Below(gap, child: child);
    Widget words(Widget child) => Seen(isFar: isFar, child: child);
    Widget from(String name, Widget Function(Source source) builder) {
      final source = sourceOf(name, steps);
      if (source == null) return words(coming.contains(stepIn(name)) ? SoftWords(_soonWords(name)) : WrongWords('there is no step `$name`'));
      return isThere(source) ? builder(source) : words(_None(names: [name], steps: steps, coming: coming));
    }

    final hasChart = (layers.isNotEmpty && across != null) || show != null;
    if (!hasChart) card?.charted = null;
    return DefaultTextStyle.merge(
      style: look.words(size: Fonts.calm, line: Fonts.line),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        words(TitleLine(title, age: _ageOf(context, steps), more: more, isSmall: isSmall)),
        if (value != null) below(from(value, (source) => _Large(source: source, name: value, note: note, coming: coming, isFar: isFar)))
        // As close to the title as a second line of it.
        else if (note != null && note.isNotEmpty) Below(gap - Gaps.s, child: words(Text(note, style: TextStyle(color: look.colours.soft)))),
        _Style(style: style, state: state, coming: coming, gap: gap, builder: (own, isSoon) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          if (isSoon) below(const _NoChart())
          else ...[
            if (layers.isNotEmpty && across != null) _Layers(layers: layers, across: across, look: own, about: about),
            if (show != null) _Part(show: show, look: own, about: about),
          ],
        ])),
        if (picture != null) below(from(picture, (source) => _Moved(isFar: isFar, child: _Picture(source: source, state: state, parts: parts)))),
        if (table != null) below(from(table, (source) => _Moved(isFar: isFar, child: _Few(source: source, most: rows ?? rowsOfCard, state: state, parts: parts)))),
        if (text != null && text.isNotEmpty) below(words(Text(text, style: TextStyle(color: look.colours.soft)))),
      ]),
    );
  }

  /// Whether something on it is not what the project would give now.
  Widget? _ageOf(BuildContext context, List<Step> steps) {
    final old = [for (final name in usedBy(shows)) if (sourceOf(name, steps)?.step case final step? when step.old != null) step];
    if (old.isEmpty) return null;
    final isSure = old.any((step) => step.old != 'maybe'), look = Look.of(context);
    return Hint(
      words: 'From an earlier run: ${{for (final step in old) step.name}.join(', ')}',
      child: Text(isSure ? 'Out of date' : 'May be out of date', style: look.words(size: Fonts.small, line: Fonts.line, colour: look.colours.note)),
    );
  }
}

/// What nobody can read from far away keeps its room and does not show. Of a mistake, a few large
/// words say that there is one.
class Seen extends StatelessWidget {
  const Seen({super.key, required this.isFar, required this.child});
  final bool isFar;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final kept = Visibility(visible: !isFar, maintainState: true, maintainAnimation: true, maintainSize: true, child: child), look = Look.of(context);
    if (child is! WrongWords) return kept;
    return Stack(clipBehavior: Clip.none, children: [
      kept,
      if (isFar) Positioned(top: 12, left: 0, child: Text(hasMistake, style: look.words(size: simple.word, line: 1.2 * simple.word, colour: look.colours.wrong))),
    ]);
  }
}

/// Far away, the title is larger, and there is no line between it and this.
class _Moved extends StatelessWidget {
  const _Moved({required this.isFar, required this.child});
  final bool isFar;
  final Widget child;

  @override
  Widget build(BuildContext context) => Transform.translate(offset: Offset(0, isFar ? 12 : 0), child: child);
}

/// So that nothing moves when the chart comes.
class _NoChart extends StatelessWidget {
  const _NoChart();

  @override
  Widget build(BuildContext context) => const SizedBox(height: 190);
}

class _None extends StatelessWidget {
  const _None({required this.names, required this.steps, required this.coming});
  final List<String> names;
  final List<Step> steps;
  final Set<String> coming;

  @override
  Widget build(BuildContext context) {
    final next = names.where((name) => sourceOf(name, steps) == null && coming.contains(stepIn(name))).firstOrNull;
    if (next != null) return SoftWords(_soonWords(next));
    final inner = [for (final name in names) if (sourceOf(name, steps)?.step.standing.is_ == 'inside') name];
    final isOfDatabase = inner.any((name) => sourceOf(name, steps)!.step.kind == 'database');
    final all = inner.isNotEmpty ? inner : names, listed = [for (final name in all) '`$name`'].join(' and ');
    final (has, runs, its, it) = all.length > 1 ? ('have', 'run', 'their', 'them') : ('has', 'runs', 'its', 'it');
    if (inner.isEmpty) return SoftWords('$listed $has no result yet.');
    // No run ever gives it one.
    final how = isOfDatabase ? _keeps : 'To show $it here, add `save = true` to $it in `cakrawala.toml`.';
    return SoftWords('$listed $runs inside other steps and $has no result of $its own. $how');
  }
}

class _Large extends StatelessWidget {
  const _Large({required this.source, required this.name, required this.note, required this.coming, required this.isFar});
  final Source source;
  final String name;
  final String? note;
  final Set<String> coming;
  final bool isFar;

  @override
  Widget build(BuildContext context) {
    final found = valueOf(source);
    if (found.is_ == 'soon') return const SizedBox();
    if (found.is_ == 'wrong') {
      final why = '`$name` ${found.words}';
      return Seen(isFar: isFar, child: coming.contains(stepIn(name)) ? SoftWords(_soonWords(name, why)) : WrongWords(why));
    }
    final look = Look.of(context), value = found.words ?? 'empty', style = look.words(size: Fonts.look, line: Fonts.line, weight: Fonts.strong);
    final all = Text.rich(TextSpan(style: TextStyle(color: look.colours.soft), children: [
      TextSpan(text: value, style: style),
      if (note case final note?) ...[const WidgetSpan(child: SizedBox(width: Gaps.xs)), TextSpan(text: ' $note')],
    ]));
    if (!isFar) return all;
    return Stack(children: [
      Seen(isFar: true, child: all),
      Transform(transform: Matrix4.translationValues(0, 24, 0)..scaleByDouble(1.75, 1.75, 1, 1), child: Text(value, maxLines: 1, style: style)),
    ]);
  }
}

/// How the chart looks, if the card says it itself or names a result. Without that result, the
/// chart is there and looks as usual, and below it stands why.
class _Style extends StatefulWidget {
  const _Style({required this.style, required this.state, required this.coming, required this.gap, required this.builder});
  final Object? style;
  final Project state;
  final Set<String> coming;
  final double gap;
  final Widget Function(Json? look, bool isSoon) builder;

  @override
  State<_Style> createState() => _StyleState();
}

class _StyleState extends State<_Style> {
  /// The same as long as it says the same, or each chart would be drawn again whenever a step runs.
  final _own = Once<Json?>();

  @override
  Widget build(BuildContext context) {
    final _Style(:style, :state, :coming, :builder) = widget;
    if (style is! String) return builder(_own.of(jsonEncode(style), () => style as Json?), false);
    final steps = state.steps ?? const <Step>[], source = sourceOf(style, steps), isComing = coming.contains(stepIn(style));
    Widget with_(Json? look, Widget? says) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      builder(look, false), if (says != null) Below(widget.gap, child: says),
    ]);
    if (source == null && !isComing) return with_(null, WrongWords('there is no step `$style`'));
    if (source == null || !isThere(source)) return with_(null, _None(names: [style], steps: steps, coming: coming));
    final (:step, :result) = source;
    return Load<Json>(
      what: jsonEncode([style, versionOf(step, state.looks)]), load: (server, signal) => server.read(step.name, 'style', about: {'result': result}, signal: signal),
      builder: (context, value, problem) {
        // Not first with other colours.
        if (value == null && problem == null) return builder(null, true);
        return with_(value, problem == null ? null : isComing ? SoftWords(_soonWords(style, problem)) : WrongWords(problem));
      },
    );
  }
}

/// What all charts of a card have in common.
class _About {
  const _About({
    required this.title, required this.hasNote, required this.isShared, required this.isSmall, required this.isFar, required this.gap, required this.state, required this.coming,
    required this.parts, required this.card,
  });
  final String title;
  final bool hasNote, isShared, isSmall, isFar;
  final double gap;
  final Project state;
  final Set<String> coming;
  final CardParts parts;
  final CardNow? card;

  /// Something instead of the chart.
  Widget words(Widget child) {
    card?.charted = null;
    return Below(gap, child: Seen(isFar: isFar, child: child));
  }
}

/// Remembers what it made, as long as it is of the same.
class Once<T> {
  Object? _of;
  T? _made;
  bool _isMade = false;

  T of(Object? what, T Function() make) {
    if (!_isMade || what != _of) {
      _made = make();
      _of = what;
      _isMade = true;
    }
    return _made as T;
  }
}

/// A figure on the card. It is a new one only if something about it is different.
class _Drawn extends StatefulWidget {
  const _Drawn({required this.figure, required this.look, required this.about, this.ask, this.askImage});
  final Json figure;
  final Json? look;
  final _About about;
  final AskRow? ask;
  final AskImage? askImage;

  @override
  State<_Drawn> createState() => _DrawnState();
}

class _DrawnState extends State<_Drawn> {
  final _once = Once<(Charted, Widget)>();

  @override
  Widget build(BuildContext context) {
    final _Drawn(:figure, :look, :about, :ask, :askImage) = widget;
    final _About(:title, :hasNote, :isShared, :isSmall, :isFar) = about;
    // The project can say something new in each moment, and most of it is not about this chart.
    final (charted, drawn) = _once.of((_Same(figure), _Same(look), _Same(ask), title, hasNote, isShared, isSmall, isFar), () {
      final charted = Charted(
        figure: figure, title: title, hasNote: hasNote, look: look, isShared: isShared, isSmall: isSmall, isFar: isFar, ask: ask, askImage: askImage,
      );
      return (charted, Builder(builder: (context) => about.parts.figure(context, charted)));
    });
    about.card?.charted = charted;
    return Below(charted.hasAbout ? about.gap - Gaps.s : about.gap, child: drawn);
  }
}

/// Is equal only to the same object.
class _Same {
  const _Same(this.one);
  final Object? one;

  @override
  bool operator ==(Object other) => other is _Same && identical(other.one, one);
  @override
  int get hashCode => identityHashCode(one);
}

/// The name in the file, or what tells it from the others.
String _nameOf(Layer layer, List<Layer> all) {
  if (layer.name case final name? when name.isNotEmpty) return name;
  final column = layer.columns.join(' to '), isOnly = all.where((other) => other.columns.join(' to ') == column).length == 1;
  return isOnly ? column : '$column of ${layer.from}';
}

typedef _Read = ({String key, Layer layer, Drawn? drawn, String? problem});

/// All layers come together, because they share one scale.
class _Layers extends StatefulWidget {
  const _Layers({required this.layers, required this.across, required this.look, required this.about});
  final List<Layer> layers;
  final String across;
  final Json? look;
  final _About about;

  @override
  State<_Layers> createState() => _LayersState();
}

class _LayersState extends State<_Layers> {
  final _figure = Once<Json>();

  String _keyOf(Layer layer) => jsonEncode([layer.way, layer.columns, layer.from, widget.across]);

  @override
  Widget build(BuildContext context) {
    final _Layers(:layers, :across, :look, :about) = widget;
    final _About(:state, :coming) = about;
    final steps = state.steps ?? const <Step>[], sources = [for (final layer in layers) sourceOf(layer.from, steps)];
    final missing = [for (final (i, layer) in layers.indexed) if (sources[i] == null || !isThere(sources[i]!)) layer.from];
    if (missing.isNotEmpty) return about.words(_None(names: missing.toSet().toList(), steps: steps, coming: coming));
    return Load<List<_Read>>(
      what: jsonEncode([layers.map(_keyOf).toList(), [for (final source in sources) versionOf(source!.step, state.looks)]]),
      load: (server, signal) => Future.wait([
        for (final (i, layer) in layers.indexed)
          () async {
            final (:step, :result) = sources[i]!;
            final key = _keyOf(layer);
            try {
              final about = {'way': layer.way, 'across': across, 'column': layer.columns[0], 'upper': layer.columns.elementAtOrNull(1), 'result': result};
              return (key: key, layer: layer, drawn: Drawn(await server.read(step.name, 'drawn', about: about, signal: signal)), problem: null);
            } on Object catch (error) {
              if (signal.isOver) rethrow;
              return (key: key, layer: layer, drawn: null, problem: wordsOf(error));
            }
          }(),
      ]),
      builder: (context, value, problem) {
        if (value == null) return about.words(const _NoChart());
        final wrong = value.indexWhere((one) => one.problem != null);
        if (wrong >= 0) {
          // The line of now. Something above it in the file can be longer since then.
          final layer = layers.elementAtOrNull(wrong) ?? value[wrong].layer, why = value[wrong].problem!;
          // It can need a column that only the new code gives.
          return about.words(coming.contains(stepIn(layer.from)) ? SoftWords(_soonWords(layer.from, why)) : WrongWords(why, line: layer.json['line']));
        }
        // What is typed into a form changes no numbers, so nothing is read again for it.
        final figure = _figure.of((_Same(value), jsonEncode([for (final layer in layers) [layer.name, layer.colour]])), () => figureOf([
          for (final (i, one) in value.indexed)
            if (i < layers.length && _keyOf(layers[i]) == one.key ? layers[i] : one.layer case final now)
              (way: now.way, name: _nameOf(now, layers), colour: colourOf(now, i), drawn: one.drawn!),
        ], across));
        return _Drawn(figure: figure, look: look, about: about);
      },
    );
  }
}

/// A ready-made part. The engine knows what it needs, and gives something that can be drawn.
class _Part extends StatefulWidget {
  const _Part({required this.show, required this.look, required this.about});
  final Show show;
  final Json? look;
  final _About about;

  @override
  State<_Part> createState() => _PartState();
}

class _PartState extends State<_Part> {
  final _asks = Once<(AskRow, AskImage)>();

  @override
  Widget build(BuildContext context) {
    final _Part(:show, :look, :about) = widget;
    final _About(:state, :coming) = about;
    final steps = state.steps ?? const <Step>[], names = resultsOf(show), server = Here.of(context), sources = [for (final name in names) sourceOf(name, steps)];
    final missing = [for (final (i, name) in names.indexed) if (sources[i] == null || !isThere(sources[i]!)) name];
    if (missing.isNotEmpty) return about.words(_None(names: missing, steps: steps, coming: coming));
    final what = jsonEncode([show.part, show.settings, [for (final source in sources) versionOf(source!.step, state.looks)]]);
    final asked = {'part': show.part, 'settings': show.settings};
    final (ask, askImage) = _asks.of(what, () => (
      (at, signal) => server.rowOf(asked, at, signal: signal),
      (what: what, load: (of, file, signal) {
        final (:step, :result) = sourceOf(of, steps)!;
        return server.fetchImage(step.name, result, file, signal: signal);
      }),
    ));
    return Load<Json>(
      what: what, load: (server, signal) => server.figure(asked, signal: signal),
      builder: (context, figure, problem) {
        if (problem != null) {
          final next = names.where((name) => coming.contains(stepIn(name))).firstOrNull;
          return about.words(next != null ? SoftWords(_soonWords(next, problem)) : WrongWords(problem, line: show.json['line']));
        }
        return figure == null ? about.words(const _NoChart()) : _Drawn(figure: figure, look: look, about: about, ask: ask, askImage: askImage);
      },
    );
  }
}

class _Picture extends StatelessWidget {
  const _Picture({required this.source, required this.state, required this.parts});
  final Source source;
  final Project state;
  final CardParts parts;

  @override
  Widget build(BuildContext context) {
    final (:step, :result) = source;
    final own = step.results.where((one) => result == null || one.name == result).first, name = own.name;
    return Load<Uint8List>(
      what: '$name ${versionOf(step, state.looks)}', load: (server, signal) => server.fetchFile(step.name, name, signal: signal),
      builder: (context, bytes, problem) {
        if (problem != null) return SoftWords(sentence(problem));
        if (bytes == null) return const SizedBox();
        if (own.type == 'svg') return parts.page(context, (step: step.name, result: name, type: own.type, bytes: bytes));
        return OwnPicture(bytes, words: '$name of ${step.name}');
      },
    );
  }
}

/// A picture in its own size, as long as there is room.
class OwnPicture extends StatelessWidget {
  const OwnPicture(this.bytes, {super.key, required this.words});
  final Uint8List bytes;
  final String words;

  @override
  Widget build(BuildContext context) => Align(alignment: Alignment.topLeft, widthFactor: 1, heightFactor: 1, child: ConstrainedBox(
    constraints: const BoxConstraints(maxHeight: 420),
    child: ClipRRect(borderRadius: BorderRadius.circular(Shapes.roundWell), child: Photo(bytes, words: words)),
  ));
}

class _Few extends StatelessWidget {
  const _Few({required this.source, required this.most, required this.state, required this.parts});
  final Source source;
  final int most;
  final Project state;
  final CardParts parts;

  @override
  Widget build(BuildContext context) {
    final (:step, :result) = source;
    return Load<Json>(
      what: '$result $most ${versionOf(step, state.looks)}', load: (server, signal) => server.read(step.name, 'rows', about: {'most': most, 'result': result}, signal: signal),
      builder: (context, table, problem) {
        if (problem != null) return SoftWords(sentence(problem));
        if (table == null) return const SizedBox();
        final shown = (table['rows'] as List).length, all = table['all_rows'] as int?;
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
          parts.table(context, table),
          if (table['has_more'] == true) SoftWords(all == null ? 'The first $shown rows' : '$shown of ${inGroups(all)} rows', isSmall: true),
        ]);
      },
    );
  }
}
