// Around a thing in space: its groups and how large it is on the left, the chain or the heights
// below, and the picked point with what lies around it on the right.

import 'dart:async';
import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/words.dart' show numberWords;
import '../../parts/choice.dart';
import '../../parts/list.dart';
import '../../parts/press.dart' show RingPainter;
import '../../parts/scrolled.dart';
import '../../parts/slider.dart';
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import 'solid.dart';
import 'space_lens.dart';
import 'space_view.dart' show longWords, nameOf;
import 'tones.dart';
import 'turning.dart';

/// What the colours can say, as it is written in the list.
String _toneWords(String one, Sum sum) => switch (one) {
  'part' => 'part', 'chain' => 'chain', 'element' => 'kind of atom', 'colours' => 'colours of the file', 'height' => 'height', 'measure' => sum.isGuessed ? 'how sure it is' : 'how much it moves',
  _ => one,
};

class SpaceGroups extends StatelessWidget {
  const SpaceGroups(this.lens, {super.key});
  final SpaceLens lens;

  @override
  Widget build(BuildContext context) {
    final SpaceLens(:sum, :asks, :trouble, :turning) = lens;
    if (sum == null) {
      return sideOf(about: 'What is in it', [if (asks != null) MayRead(asks: asks, does: 'Read and show it', onYes: lens.sayYes), if (trouble != null) Note(sentence(large(trouble)))]);
    }
    final look = Look.of(context), grouping = lens.grouping, hidden = lens.hidden;
    final tones = [
      for (final one in sum.by) one.name, if (lens.hasMeasures) 'measure', if (sum.hasColours) 'colours', if (!sum.isAtoms) 'height', if (sum.by.isEmpty && sum.faces > 0) 'one',
    ];
    return sideOf(about: 'What is in it', [
      if (trouble != null) Note(sentence(large(trouble))),
      ..._troubles(sum),
      if (sum.title case final title?) Note(title),
      PickList(
        words: 'Colour by', isLow: true, value: lens.tonesBy, width: double.infinity, all: [for (final one in tones) Choice(one, words: one == 'one' ? 'All in one colour' : 'Colour by ${_toneWords(one, sum)}')], onPick: (next) => lens.tonesBy = next,
      ),
      const SizedBox(height: Gaps.s),
      if (grouping != null) ...[
        for (final (place, group) in grouping.groups.take(_most).indexed) SideRow(
          group.name.isEmpty ? 'without a name' : group.name, many: hidden.contains(place) ? 'hidden' : inGroups(group.many),
          colour: hidden.contains(place) ? null : toneOfGroup(grouping.name, group.name, place, look.colours), onPress: () => lens.hide(place, isHidden: !hidden.contains(place)),
        ),
        if (grouping.groups.length > _most) Note('And ${inGroups(grouping.groups.length - _most)} more.'),
        const SizedBox(height: Gaps.xs),
        if (grouping.name == 'part' && sum.folds == 'worked out') const Note('The file does not say what is a helix and what a sheet. It is worked out from where its atoms hold on to each other.'),
        if (hidden.isEmpty) const Note('A click hides one, and shows it again.', below: 0) else Align(alignment: Alignment.centerLeft, child: Button('Show all of them', isLow: true, onPress: lens.showAllGroups)),
      ],
      if (sum.models > 1) ...[
        const SideTitle('Model'),
        Slider(words: 'Model', value: lens.model + 1, from: 1, to: sum.models, width: 108, say: (value) => '$value of ${inGroups(sum.models)}', onSlide: (value) => lens.model = value.toInt() - 1),
      ],
      const SideTitle('Seen from'),
      Wrap(spacing: Gaps.xs, runSpacing: Gaps.xs, children: [
        for (final side in Turning.sides) Button(side, isLow: true, onPress: () => turning.from(side)),
        if (sum.hasFar) Button('Most of it', isLow: true, hint: 'The box that holds 98 of 100 points', onPress: () => turning.bring((sum.middle[0] + sum.middle[1]) * 0.5, around: (sum.middle[1] - sum.middle[0]).long / 2)),
      ]),
      if (sum.hasFar) const Padding(padding: EdgeInsets.only(top: Gaps.xs), child: Note('A few points lie far away from all others.', below: 0)),
      const SideTitle('Size'),
      Facts([
        for (final (axis, name) in const ['x', 'y', 'z'].indexed) Facts.one(name, longWords(sum.size.on(axis), sum.unit)),
        if (sum.area != null) Facts.one('surface', numberWords(sum.area!)),
        if (sum.inside != null) Facts.one('inside', numberWords(sum.inside!)),
        if (sum.open case final open?) Facts.one('closed', open == 0 ? 'yes, all around' : 'no, ${inGroups(open)} open ${open == 1 ? 'edge' : 'edges'}', open == 0 ? null : 'note'),
      ]),
      const SizedBox(height: Gaps.xs),
      if (sum.unit == null) Note(
        lens.thing.about.kind == 'stl' ? 'An STL file does not say in which unit. Most printers take it as millimetres.' : 'The file does not say in which unit.'),
      if ((sum.open ?? 0) > 0) const Note('To print it, its surface has to be closed all around.'),
      if (sum.open == 0 && sum.inside == null) const Note('Some of its faces look inside and others outside, so nobody can say how much fits into it.'),
    ]);
  }

  static const _most = 200;

  /// What could not be read. Each has its own sentence.
  List<Widget> _troubles(Sum sum) {
    final trouble = sum.trouble, what = sum.what, lost = trouble['lost'] as int, again = trouble['again'] as int;
    return [
      if (lost > 0) Note('${lost == 1 ? 'One line or row makes' : '${inGroups(lost)} lines or rows make'} no sense and ${lost == 1 ? 'is' : 'are'} left out${trouble['first'] == null ? '' : ', the first at ${inGroups(trouble['first'] as int)}'}.'),
      if (trouble['promised'] case final int promised) Note('The file ends early: it says that it has ${inGroups(promised)}, and not all of them are there.'),
      if (trouble['is_cut'] == true) Note('There are more $what in the file than fit here. These are the first ${inGroups(sum.kept)}.'),
      if (trouble['has_no_faces'] == true) const Note('There are too many faces to show them, so only their corners show.'),
      if (trouble['behind'] case final int behind when behind > 0) Note('Behind its last face, the file has ${inGroups(behind)} more bytes that belong to nothing.'),
      if (again > 0) Note('${again == 1 ? 'One atom has' : '${inGroups(again)} atoms have'} a second place, and only the first one shows.'),
    ];
  }
}

/// Along the chain, or how much there is at each height.
class SpaceOverview extends StatelessWidget {
  const SpaceOverview(this.lens, {super.key});
  final SpaceLens lens;

  @override
  Widget build(BuildContext context) {
    final SpaceLens(:sum, :asks) = lens;
    if (sum == null) return asks == null ? const SizedBox() : Padding(padding: const EdgeInsets.all(Gaps.m), child: MayRead(asks: asks, does: 'Read and show it', onYes: lens.sayYes));
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: sum.chains.isNotEmpty ? _Along(lens) : _Heights(lens),
    );
  }
}

/// One part of one chain.
typedef _Spot = ({int chain, int part});

class _Along extends StatefulWidget {
  const _Along(this.lens);
  final SpaceLens lens;

  @override
  State<_Along> createState() => _AlongState();
}

class _AlongState extends State<_Along> {
  final _focus = FocusNode();
  bool _isRinged = false;
  _Spot? _over;

  List<Chain> get _chains => widget.lens.sum!.chains;

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  /// Where the picked atom is, if it belongs to a part.
  _Spot? get _chosen {
    final id = widget.lens.chosen?.id;
    if (id == null) return null;
    for (final (chain, one) in _chains.indexed) {
      // The names of atoms grow along a chain, and `first` is one in the middle of its part.
      var best = -1;
      for (final (part, first) in one.first.indexed) {
        if (best < 0 || (first - id).abs() < (one.first[best] - id).abs()) best = part;
      }
      final words = widget.lens.chosen!.words;
      if (best < 0) continue;
      for (final part in [best, best - 1, best + 1]) {
        if (part >= 0 && part < one.first.length && (one.first[part] == id || (words?.endsWith(' ${one.numbers[part]}${one.name.isEmpty ? '' : ' in ${one.name}'}') ?? false) && (one.first[part] - id).abs() < 40)) {
          return (chain: chain, part: part);
        }
      }
    }
    return null;
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final by = switch (event.logicalKey) { LogicalKeyboardKey.arrowLeft => -1, LogicalKeyboardKey.arrowRight => 1, _ => 0 }, chosen = _chosen;
    if (by == 0) return KeyEventResult.ignored;
    final chain = chosen?.chain ?? 0, part = chosen == null ? 0 : (chosen.part + by).clamp(0, _chains[chain].first.length - 1);
    unawaited(widget.lens.goToPart(_chains[chain], part));
    return KeyEventResult.handled;
  }

  String _wordsOf(_Spot spot) {
    final lens = widget.lens, chain = _chains[spot.chain], measure = chain.measures[spot.part];
    final how = lens.sum!.isGuessed ? '${numberWords(measure)}% sure' : 'moves ${numberWords(measure)}';
    return '${chain.letters[spot.part]} ${chain.numbers[spot.part]}${chain.name.isEmpty ? '' : ' in ${chain.name}'}, $how';
  }

  @override
  Widget build(BuildContext context) {
    final lens = widget.lens, look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), chosen = _chosen, sum = lens.sum!;
    final said = _over ?? chosen, unsure = _chains.fold(0, (all, one) => all + one.measures.where((one) => one < sureEnough).length);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
      Row(spacing: Gaps.m, children: [
        Expanded(child: Text(
          _chains.length == 1 ? 'Along the chain: how ${sum.isGuessed ? 'sure the model is' : 'much each part moves'}' : 'Along the chains: how ${sum.isGuessed ? 'sure the model is' : 'much each part moves'}',
          maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
        Text(
          said != null ? _wordsOf(said) : sum.isGuessed ? (unsure == 0 ? 'nowhere less than 70% sure' : 'orange: less than 70% sure') : 'the higher, the more',
          style: said == null ? soft : soft.copyWith(color: look.colours.text)),
      ]),
      Expanded(child: LayoutBuilder(builder: (context, box) {
        final plan = _Plan(_chains, box.maxWidth);
        return Semantics(
          container: true, slider: true, label: sum.isGuessed ? 'How sure the model is along the chain' : 'How much each part of the chain moves', value: chosen == null ? 'Nothing is picked' : _wordsOf(chosen),
          child: Focus(
            focusNode: _focus, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
            child: MouseRegion(
              cursor: SystemMouseCursors.click, onHover: (event) => setState(() => _over = plan.at(event.localPosition.dx)), onExit: (_) => setState(() => _over = null),
              child: Listener(
                behavior: HitTestBehavior.opaque,
                onPointerDown: (event) {
                  _focus.requestFocus();
                  if (plan.at(event.localPosition.dx) case final at?) unawaited(lens.goToPart(_chains[at.chain], at.part));
                },
                child: CustomPaint(
                  size: Size.infinite, painter: _AlongPainter(lens, look, plan, chosen: chosen, over: _over),
                  foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: Shapes.roundWell, away: -Shapes.focus) : null,
                ),
              ),
            ),
          ),
        );
      })),
    ]);
  }
}

/// Where each part of each chain is in the strip.
class _Plan {
  _Plan(this.chains, double wide) : gap = min(6, wide / 4 / max(1, chains.length)) {
    final all = chains.fold(0, (all, one) => all + one.first.length);
    each = max(0, wide - gap * (chains.length - 1)) / max(1, all);
    var left = 0.0;
    for (final one in chains) {
      lefts.add(left);
      left += one.first.length * each + gap;
    }
  }

  final List<Chain> chains;
  final double gap;
  late final double each;
  final lefts = <double>[];

  double xOf(_Spot spot) => lefts[spot.chain] + (spot.part + 0.5) * each;

  _Spot? at(double x) {
    for (final (chain, left) in lefts.indexed) {
      final part = ((x - left) / max(1e-9, each)).floor();
      if (part >= 0 && part < chains[chain].first.length) return (chain: chain, part: part);
    }
    return null;
  }
}

/// Where the name of a chain starts between its first and its last number, all of them in one line
/// that is `room` wide. It is in the middle of the chain if it can be, and nothing if it does not fit.
double? nameBetween(double room, double first, double name, double last) {
  final from = first + Gaps.s, to = room - last - Gaps.s - name;
  return to < from ? null : ((room - name) / 2).clamp(from, to);
}

class _AlongPainter extends CustomPainter {
  const _AlongPainter(this.lens, this.look, this.plan, {required this.chosen, required this.over});
  final SpaceLens lens;
  final Look look;
  final _Plan plan;
  final _Spot? chosen, over;

  @override
  void paint(Canvas canvas, Size size) {
    final colours = look.colours, isGuessed = lens.sum!.isGuessed, most = isGuessed ? 100.0 : lens.mostMeasure, tall = size.height - Fonts.lineSmall;
    TextPainter words(String said, [Color? colour]) => TextPainter(
      text: TextSpan(text: said, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: colour ?? colours.soft)), textDirection: TextDirection.ltr, maxLines: 1)..layout();
    for (final (at, chain) in plan.chains.indexed) {
      final left = plan.lefts[at], many = chain.measures.length, wide = max(1.0, plan.each), isApart = plan.each >= 3;
      // Where several parts share a point of the screen, the one shows that one has to know of: the
      // least sure, or the one that moves most.
      final step = max(1, (1 / max(1e-9, plan.each)).ceil());
      for (var part = 0; part < many; part += step) {
        final some = chain.measures.sublist(part, min(many, part + step)), own = some.reduce(isGuessed ? min : max);
        final high = max(1.0, own.clamp(0, most) / most * tall);
        canvas.drawRect(Rect.fromLTWH(left + part * plan.each, tall - high, wide * (step > 1 ? 1 : isApart ? 0.8 : 1), high), Paint()..color = isGuessed ? (own < sureEnough ? colours.seriesOrange : colours.seriesBlue) : colours.seriesBlue);
      }
      if (many == 0) continue;
      final room = many * plan.each;
      // No letter fits there.
      if (room < 5) continue;
      final from = words('${chain.numbers.first}'), to = words('${chain.numbers.last}'), name = words(plan.chains.length > 1 ? 'chain ${chain.name}' : '');
      if (nameBetween(room, from.width, name.width, to.width) case final at?) {
        from.paint(canvas, Offset(left, tall));
        to.paint(canvas, Offset(left + room - to.width, tall));
        name.paint(canvas, Offset(left + at, tall));
      } else if (words(chain.name) case final short when short.width + Gaps.xs < room) {
        short.paint(canvas, Offset(left + (room - short.width) / 2, tall));
      }
    }
    void mark(_Spot? spot, Color colour) {
      if (spot == null) return;
      final x = plan.xOf(spot), wide = max(2.0, plan.each);
      canvas.drawRect(Rect.fromCenter(center: Offset(x, tall / 2), width: wide + 3, height: tall), Paint()
        ..color = colour
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5);
    }

    mark(over, colours.soft);
    mark(chosen, colours.main);
  }

  @override
  bool shouldRepaint(_AlongPainter old) => true;
}

/// How much there is at each height, and the part of it that shows.
class _Heights extends StatelessWidget {
  const _Heights(this.lens);
  final SpaceLens lens;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), sum = lens.sum!, span = lens.span, axis = lens.cutAxis;
    String at(num step) => longWords(lens.heightAt(step.toDouble()), sum.unit);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
      Row(spacing: Gaps.m, children: [
        Expanded(child: Text('How much is where along ${'xyz'[axis]}${sum.faces > 0 ? ', by its surface' : ''}', maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
        // Nothing can be cut off along a direction in which it is flat.
        if (sum.size.on(axis) > 0) Range(
          words: 'Show only', value: (from: span.from.round(), to: span.to.round()), from: 0, to: SpaceLens.steps.toInt(), width: 140, say: at,
          onSlide: (ends) => ends.to > ends.from ? span.show(ends.from.toDouble(), ends.to.toDouble()) : null,
        ),
        OneOf<int>(words: 'Along', isLow: true, value: axis, all: const [(0, 'x'), (1, 'y'), (2, 'z')], onPick: lens.cutAlong),
      ]),
      Expanded(child: Ribbon(
        span: span, about: 'The part that shows', said: (span) => '${at(span.from)} to ${at(span.to)}',
        paint: (canvas, size, look) {
          final bars = sum.heights[axis], most = bars.fold(0.0, max), wide = size.width / bars.length;
          for (final (i, much) in bars.indexed) {
            if (much <= 0 || most <= 0) continue;
            // The root of it, because a floor or a wall would hide all others.
            final high = max(1.5, sqrt(much / most) * (size.height - 2));
            final tone = lens.tonesBy == 'height' && axis == (lens.turning.up ?? 2) ? toneOfShare((i + 0.5) / bars.length, look.colours) : look.colours.seriesBlue;
            canvas.drawRect(Rect.fromLTWH(i * wide, size.height - high, max(1, wide - 1), high), Paint()..color = tone);
          }
        },
      )),
      Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [Text(at(0), style: soft), Text(at(SpaceLens.steps), style: soft)]),
    ]);
  }
}

class SpacePicked extends StatelessWidget {
  const SpacePicked(this.lens, {super.key});
  final SpaceLens lens;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), chosen = lens.chosen, sum = lens.sum, second = lens.second;
    final what = sum == null || sum.isAtoms ? 'an atom' : sum.faces > 0 ? 'a corner' : 'a point';
    if (sum == null || chosen == null) return sideOf([Note('Click $what to see what it is and what lies around it. With Shift, a click on a second one says how far it is between them.')], about: 'Picked');
    final soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft);
    final reach = sum.isAtoms ? (from: 2.0, to: 12.0, step: 0.5) : (from: sum.size.long / 500, to: sum.size.long / 5, step: sum.size.long / 500);
    return sideOf(about: 'Picked', [
      Text(large(nameOf(chosen, sum)), style: look.words(size: Fonts.heading, weight: Fonts.strong)),
      const SizedBox(height: Gaps.s),
      ListenableBuilder(listenable: lens.turning, builder: (_, _) => lens.isShown(chosen) ? const SizedBox() : Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: Row(spacing: Gaps.s, children: [
        Expanded(child: Text(chosen.model != lens.model ? 'It is in model ${chosen.model + 1}.' : lens.isHidden(chosen) ? 'It is hidden now.' : 'It is out of sight now.', style: soft)),
        Button('Show it', isLow: true, onPress: () => lens.show(chosen)),
      ]))),
      if (second != null) ...[
        Container(
          padding: const EdgeInsets.all(Gaps.s), margin: const EdgeInsets.only(bottom: Gaps.s),
          decoration: BoxDecoration(color: look.colours.card, borderRadius: BorderRadius.circular(Shapes.round)),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text(longWords(lens.between!, sum.unit), style: look.words(size: Fonts.heading, weight: Fonts.strong)),
            Text('to ${nameOf(second, sum)}', style: soft),
            Text([for (var axis = 0; axis < 3; axis++) '${'xyz'[axis]} ${longWords((second.at - chosen.at).on(axis), null)}'].join(', '), style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft)),
          ]),
        ),
      ],
      if (!chosen.isKnown) Note(lens.trouble == null ? 'Looking what is around it…' : sentence(large(lens.trouble!))) else ...[
        Facts([
          for (final (name, words) in chosen.facts) Facts.one(name, name == 'how sure' ? '$words%' : words, name == 'how sure' && (double.tryParse(words) ?? 100) < sureEnough ? 'note' : null),
          for (var axis = 0; axis < 3; axis++) Facts.one('xyz'[axis], placeWordsOf(chosen.place!.on(axis))),
        ]),
        if (chosen.colour case final colour?) Padding(padding: const EdgeInsets.only(top: Gaps.xs), child: Row(spacing: Gaps.s, children: [
          Container(width: Gaps.l, height: Gaps.l, decoration: BoxDecoration(color: colour, borderRadius: BorderRadius.circular(Shapes.roundWell), border: Border.all(color: look.colours.edge))),
          Expanded(child: Text('colour ${(colour.r * 255).round()}, ${(colour.g * 255).round()}, ${(colour.b * 255).round()}', style: soft)),
        ])),
        const SideTitle('Around it'),
        Slider(words: 'Up to so far away', value: lens.near, from: reach.from, to: reach.to, step: reach.step, width: 108, say: (value) => sum.isAtoms ? '$value Å' : numberWords(value.toDouble()), onSlide: (value) => lens.near = value.toDouble()),
        const SizedBox(height: Gaps.xs),
        if (chosen.near.isEmpty) const Note('There is nothing so near to it.'),
        for (final one in chosen.near) SideRow(
          one.words ?? '${sum.faces > 0 ? 'corner' : 'point'} ${inGroups(one.id + 1)}', many: longWords(one.away, sum.unit), isOn: second?.id == one.id, onPress: () => lens.pick(one.id, lens.from(one.place), isSecond: true)),
        if ((chosen.nearAll ?? 0) > chosen.near.length) Note('The nearest ${chosen.near.length} of ${inGroups(chosen.nearAll!)}.'),
      ],
    ]);
  }

  /// With all digits that the core gave it, because somebody may look for it in the file.
  static String placeWordsOf(double value) => value == value.roundToDouble() && value.abs() < 1e15 ? '${value.toInt()}' : '$value';
}
