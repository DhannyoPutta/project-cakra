// What somebody picked in a strip: the values at one moment, or what is known about a stretch.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/words.dart' show numberWords, timeWords;
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import 'paints.dart';
import 'strip_lens.dart';
import 'told.dart';

class StripPicked extends StatelessWidget {
  const StripPicked(this.lens, {super.key});
  final StripLens lens;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: lens.span, builder: (context, _) {
    final chosen = lens.chosen, told = lens.told, look = Look.of(context);
    if (chosen == null) {
      return sideOf(about: 'Picked', [
        const Note('Click a place to see its values here. Drag with Shift to pick a stretch.'),
        if (told.marks.isNotEmpty) _marks(),
      ]);
    }
    final isPlace = lens.isPlace, mark = chosen.mark == null ? null : told.marks[chosen.mark!];
    final title = mark != null ? told.kinds[mark.kind] : isPlace ? lens.placeWords(chosen.from) : 'A stretch';
    return sideOf(about: 'Picked: $title', [
      if (lens.pickedWindow case final window?) Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: CustomPaint(size: const Size(double.infinity, 96), painter: _SmallPainter(lens, window, chosen, look))),
      Text(title, style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong)),
      const SizedBox(height: Gaps.xs),
      if (!lens.isChosenSeen) Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: Row(spacing: Gaps.s, children: [
        Flexible(child: Text('It is not where you look now.', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft))),
        Button('Go there', isLow: true, onPress: () => lens.span.bring((chosen.from + chosen.to) / 2)),
      ])),
      Facts([
        if (mark != null || !isPlace) Facts.one('begins', lens.placeWords(chosen.from)),
        if (_clock(chosen.from) case final clock?) Facts.one(isPlace ? 'was at' : 'that was at', clock),
        if (!isPlace) ...[Facts.one('ends', lens.placeWords(chosen.to)), Facts.one('lasts', lens.lengthWords(chosen.to - chosen.from))],
      ]),
      if (lens.pickedAsks case final asks?) MayRead(asks: asks, does: 'Read this stretch', onYes: lens.sayYes),
      if (lens.pickedTrouble case final trouble?) Note(sentence(large(trouble))),
      if (lens.facts case final facts?) isPlace ? _Values(lens, facts) : _Stretch(lens, facts, chosen),
      const SizedBox(height: Gaps.m),
      Wrap(spacing: Gaps.s, runSpacing: Gaps.s, children: [
        if (!isPlace) Button('Show only this', isLow: true, onPress: () => lens.span.show(chosen.from, chosen.to)),
        if (told.marks.isNotEmpty) _marks(),
      ]),
    ]);
  });

  Widget _marks() => Wrap(spacing: Gaps.s, runSpacing: Gaps.s, children: [
    Button('Mark before', isLow: true, hint: 'Shift and N', onPress: () => lens.toMark(-1)),
    Button('Next mark', isLow: true, hint: 'N', onPress: () => lens.toMark(1)),
  ]);

  /// Which day and time that was, if the file says when it began.
  String? _clock(double at) {
    final begins = lens.told.begins == null ? null : DateTime.tryParse('${lens.told.begins!.replaceFirst(' ', 'T')}Z');
    return begins == null ? null : timeWords(begins.millisecondsSinceEpoch + (at * 1000).roundToDouble(), false, isFine: true);
  }
}

double? _number(Object? said) => (said as num?)?.toDouble();

/// The value of each channel at that moment.
class _Values extends StatelessWidget {
  const _Values(this.lens, this.facts);
  final StripLens lens;
  final Json facts;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
    const SideTitle('Values there'),
    Facts([for (final one in (facts['channels'] as List).cast<Json>()) _of(lens.told.channels[one['channel']], one)]),
  ]);

  ({String name, String words, String? tone}) _of(Channel channel, Json one) {
    final value = _number(one['value']);
    if (value == null) return Facts.one(channel.name, one['at'] == null ? 'nothing measured' : 'no number');
    final full = channel.full, isFull = full != null && (value <= full.low || value >= full.high);
    return Facts.one(channel.name, '${lens.sayValue(channel, value)}${isFull ? ', the most that the file can hold' : ''}', isFull ? 'heavy' : null);
  }
}

/// All about the channel in which somebody picked, and the ends of the others.
class _Stretch extends StatelessWidget {
  const _Stretch(this.lens, this.facts, this.chosen);
  final StripLens lens;
  final Json facts;
  final Pick chosen;

  @override
  Widget build(BuildContext context) {
    final all = (facts['channels'] as List).cast<Json>(), told = lens.told;
    final own = all.where((one) => one['channel'] == chosen.channel).firstOrNull ?? all.firstOrNull;
    if (own == null) return const SizedBox();
    final channel = told.channels[own['channel']], low = _number(own['low']), high = _number(own['high']), none = own['none'] as int;
    String at(Object? place) => place == null ? '' : ' at ${lens.placeWords(_number(place)!)}';
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      SideTitle(channel.name),
      if (low == null || high == null) const Note('Nothing was measured there.')
      else Facts([
        Facts.one('lowest', '${lens.sayValue(channel, low)}${at(own['low_at'])}'), Facts.one('highest', '${lens.sayValue(channel, high)}${at(own['high_at'])}'), Facts.one('mean', lens.sayValue(channel, _number(own['mean'])!)),
        if (channel.isSound) Facts.one('loudness', _loud(_number(own['loud'])!)) else Facts.one('varies by', '± ${lens.sayValue(channel, _number(own['spread'])!)}'),
        Facts.one('values', inGroups(own['many'])), if (none > 0) Facts.one('no numbers', inGroups(none)),
      ]),
      if (all.length > 1) ...[
        const SideTitle('The other channels'),
        Facts([
          for (final one in all) if (one != own) Facts.one(told.channels[one['channel']].name, switch ((_number(one['low']), _number(one['high']))) {
            (final low?, final high?) => told.channels[one['channel']].sayBoth(low, high), _ => 'nothing measured',
          }),
        ]),
      ],
    ]);
  }

  /// As a share of the loudest sound that fits, and in decibels below it, as programs for sound write it.
  static String _loud(double loud) => loud <= 0 ? 'silent' : '${numberWords(loud * 100)}%, ${numberWords((200 * log(loud) / ln10).round() / 10)} dB';
}

/// The stretch itself, with a little around it.
class _SmallPainter extends CustomPainter {
  _SmallPainter(this.lens, this.window, this.chosen, this.look);
  final StripLens lens;
  final StripWindow window;
  final Pick chosen;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final colours = look.colours, drawn = window.channels[chosen.channel], ends = drawn?.ends, box = Offset.zero & size;
    canvas
      ..clipRRect(RRect.fromRectAndRadius(box, const Radius.circular(Shapes.roundWell)))
      ..drawRect(box, Paint()..color = colours.card);
    if (drawn == null || ends == null) return;
    // Its own scale, so that a small wave can be seen too.
    final room = max(ends.high - ends.low, 1e-12) * 0.08;
    double xOf(double place) => (place - window.from) / (window.to - window.from) * size.width;
    canvas.drawRect(Rect.fromLTRB(xOf(chosen.from), 0, xOf(chosen.to), size.height), Paint()..color = colours.picked);
    paintWave(canvas, Lane(box, ends.low - room, ends.high + room), drawn, window, (from: window.from, to: window.to), colours.seriesBlue);
  }

  @override
  bool shouldRepaint(_SmallPainter old) => old.window != window || old.look != look;
}
