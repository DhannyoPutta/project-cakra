// Around a strip: its channels, marks and gaps on the left, and all of it as one strip below.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/choice.dart' show Tick;
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups;
import '../around.dart';
import 'paints.dart';
import 'strip_lens.dart';
import 'told.dart';

class StripGroups extends StatelessWidget {
  const StripGroups(this.lens, {super.key});
  final StripLens lens;

  /// More rows than that help nobody.
  static const _most = 200;

  @override
  Widget build(BuildContext context) {
    final told = lens.told, counts = List.filled(told.kinds.length, 0), channels = told.channels;
    for (final mark in told.marks) {
      counts[mark.kind]++;
    }
    return sideOf(about: 'What is in it', [
      if (channels.isNotEmpty) const SideTitle('Channels'),
      if (channels.length > 3) Padding(padding: const EdgeInsets.only(bottom: Gaps.xs), child: Row(spacing: Gaps.m, children: [
        Button('All', isLow: true, kind: 'text', about: 'Show all channels', isOff: lens.shown.length == channels.length, onPress: () => lens.show([for (final one in channels) one.at])),
        Button('None', isLow: true, kind: 'text', about: 'Show no channel', isOff: lens.shown.isEmpty, onPress: () => lens.show(const [])),
      ])),
      for (final one in channels) _ChannelRow(lens, one),
      if (told.marks.isNotEmpty) ...[
        const SideTitle('Marks'),
        for (final (kind, name) in told.kinds.indexed.take(_most)) SideRow(
          name, many: inGroups(counts[kind]), colour: colourOf(kind, Look.of(context)), isOn: lens.onlyKind == kind, onPress: () => lens.showKind(lens.onlyKind == kind ? null : kind),
        ),
        if (told.kinds.length > _most) Note('${inGroups(told.kinds.length - _most)} more kinds. N goes from one mark to the next.'),
        if (told.hasMoreMarks) Note('It has more marks. These are the first ${inGroups(told.marks.length)}.'),
      ],
      if (told.gaps.isNotEmpty) ...[
        const SideTitle('Nothing was measured'),
        for (final (:from, :to) in told.gaps.take(_most)) SideRow('at ${lens.placeWords(from, step: 1)}', many: lens.lengthWords(to - from), onPress: () {
          final beside = max((to - from) * 0.25, lens.span.least);
          lens.span.show(from - beside, to + beside);
        }),
        if (told.gaps.length > _most) Note('${inGroups(told.gaps.length - _most)} more gaps.'),
      ],
    ]);
  }
}

/// A channel that can be switched off, with its lowest and highest value.
class _ChannelRow extends StatelessWidget {
  const _ChannelRow(this.lens, this.channel);
  final StripLens lens;
  final Channel channel;
  static const _few = 4;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), ends = lens.endsOf(channel.at), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    final said = ends == null ? channel.unit : '${channel.sayBoth(ends.low, ends.high)}${lens.all == null ? ', as far as it was read' : ''}';
    // Of many, each gets one line, so that the marks do not end up far below.
    final isTight = lens.told.channels.length > _few;
    final name = Text(channel.name, maxLines: 1, overflow: TextOverflow.ellipsis);
    return Padding(
      padding: EdgeInsets.symmetric(horizontal: Gaps.s, vertical: isTight ? 0 : 2),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Tick(
          channel.name, isWide: true, isOn: lens.shown.contains(channel.at), onTurn: (isOn) => lens.turn(channel.at, isOn),
          child: !isTight ? name : Row(spacing: Gaps.s, children: [
            Expanded(flex: 2, child: name), Flexible(flex: 5, child: Text(said, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
          ]),
        ),
        if (!isTight && said.isNotEmpty) Padding(padding: const EdgeInsets.only(left: 16 + Gaps.s), child: Text(said, maxLines: 2, overflow: TextOverflow.ellipsis, style: soft)),
      ]),
    );
  }
}

/// The whole recording. A few channels have a line each. More of them share one, which goes as far as
/// the one that goes farthest.
class StripOverview extends StatelessWidget {
  const StripOverview(this.lens, {super.key});
  final StripLens lens;

  String get _seen {
    final span = lens.span;
    if (span.isAll) return 'You see all of it, ${lens.lengthWords(lens.told.long)}';
    return 'You see ${lens.placeWords(span.from, step: span.long / 100)} to ${lens.placeWords(span.to, step: span.long / 100)} of ${lens.told.hasTime ? lens.placeWords(lens.told.long, step: 1) : inGroups(lens.told.long.round())}';
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), marks = lens.told.marks.where(lens.isShown).length;
    if (lens.told.long <= 0) return const SizedBox();
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        if (lens.asks != null && lens.all == null) MayRead(asks: lens.asks!, does: 'Show all of it', onYes: lens.sayYes)
        else ListenableBuilder(listenable: lens.span, builder: (_, _) => Row(children: [
          Expanded(child: Text(_seen, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
          if (marks > 0) Text('${inGroups(marks)} ${marks == 1 ? 'mark' : 'marks'}, in colour below the line', style: soft),
        ])),
        Expanded(child: Ribbon(span: lens.span, about: 'All of it as one strip', said: (_) => _seen, repaint: lens, paint: _paint)),
      ]),
    );
  }

  static const _least = 9.0;

  void _paint(Canvas canvas, Size size, Look look) {
    final told = lens.told, colours = look.colours, window = lens.all ?? lens.window, lanes = lens.lanes, marks = told.marks;
    final high = size.height - (marks.isEmpty ? 0 : 8), whole = (from: 0.0, to: told.long);
    canvas.drawRect(Offset.zero & size, Paint()..color = colours.well);
    if (window != null && lanes.isNotEmpty) {
      final hasRoom = high / lanes.length >= _least, each = hasRoom ? high / lanes.length : high, together = hasRoom ? null : lens.together;
      if (together != null) paintWave(canvas, Lane(Rect.fromLTRB(0, 1, size.width, high - 1), -1, 1), together, window, whole, colours.soft);
      for (final (i, channel) in (together == null ? lanes : const <Channel>[]).indexed) {
        final drawn = window.channels[channel.at], ends = drawn?.ends;
        if (drawn == null || ends == null) continue;
        final scale = lens.scaleOf(channel, isWhole: true), box = Rect.fromLTWH(0, hasRoom ? i * each : 0, size.width, each).deflate(1);
        paintWave(canvas, Lane(Rect.fromLTRB(0, box.top, size.width, box.bottom), scale.low, scale.high), drawn, window, whole, colours.soft);
      }
    }
    final wide = size.width / told.long;
    for (final mark in marks) {
      if (!lens.isShown(mark)) continue;
      canvas.drawRect(Rect.fromLTWH(mark.at * wide, size.height - 6, max(2, mark.long * wide), 6), Paint()..color = colourOf(mark.kind, look));
    }
  }
}
