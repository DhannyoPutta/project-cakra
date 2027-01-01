// The stage of a strip: a lane for each channel, a ruler and the marks. All of it is painted, and
// only what shows.

import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../hold.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/numbers.dart' show write;
import '../../parts/press.dart' show RingPainter;
import '../../parts/scrolled.dart' show Barred, Note;
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import '../span.dart';
import 'clock.dart';
import 'paints.dart';
import 'strip_lens.dart';
import 'told.dart';

/// Left of the lanes, for the names and the scales.
const _gutter = 104.0, _right = Gaps.m;

/// Where the lanes are. They are as high as there is room, but never so low that nobody sees a wave.
class Lanes {
  Lanes(this.channels, this.shows, Size room)
    : wide = max(1, room.width - _gutter - _right),
      each = channels.isEmpty ? 1 : max(switch (shows) { Shows.wave => 34, Shows.pitches => 72, Shows.both => 150 }, room.height / channels.length);

  final List<Channel> channels;
  final Shows shows;
  final double wide, each;
  double get high => each * channels.length;

  int laneAt(double y) => channels.isEmpty ? 0 : (y ~/ each).clamp(0, channels.length - 1);

  static const _beside = 5.0;

  /// Of the wave in a lane, and of its pitches.
  Rect? waveOf(int lane) => shows == Shows.pitches ? null
      : Rect.fromLTRB(_gutter, lane * each + _beside, _gutter + wide, lane * each + (shows == Shows.both ? each * 0.55 : each) - _beside);
  Rect? pitchesOf(int lane) => shows == Shows.wave ? null
      : Rect.fromLTRB(_gutter, lane * each + (shows == Shows.both ? each * 0.55 : 1), _gutter + wide, (lane + 1) * each - (shows == Shows.both ? _beside : 1));
}

class StripView extends StatefulWidget {
  const StripView(this.lens, {super.key});
  final StripLens lens;

  @override
  State<StripView> createState() => _StripViewState();
}

class _StripViewState extends State<StripView> {
  final _way = ScrollController(), _focus = FocusNode(), _hold = Hold(), _letters = Letters();
  Lanes _lanes = Lanes(const [], Shows.wave, Size.zero);
  double _scale = 1;
  bool _isRinged = false;

  StripLens get _lens => widget.lens;
  Span get _span => _lens.span;

  @override
  void dispose() {
    _way.dispose();
    _focus.dispose();
    _hold.dispose();
    _letters.dispose();
    super.dispose();
  }

  double _placeAt(double x) => _span.placeOf(x - _gutter, _lanes.wide).clamp(0.0, _span.all).toDouble();

  static const _still = 4.0;

  void _onDown(PointerDownEvent event, {required bool isLanes}) {
    if (event.buttons != kPrimaryButton) return;
    _focus.requestFocus();
    final at = event.localPosition, place = _placeAt(at.dx), first = _span.from, channels = _lanes.channels;
    if (channels.isEmpty) return;
    final channel = isLanes ? channels[_lanes.laneAt(at.dy)].at : _lens.chosen?.channel ?? channels.first.at;
    final isSelecting = _lens.isSelecting || HardwareKeyboard.instance.isShiftPressed;
    var isFar = false;
    Pick? stretch;
    _hold.begin(event, move: (move) {
      final by = move.position.dx - event.position.dx;
      isFar = isFar || by.abs() >= _still;
      if (!isFar) return;
      if (!isSelecting) return _span.show(first - by / _lanes.wide * _span.long, first - by / _lanes.wide * _span.long + _span.long);
      final other = _placeAt(at.dx + by);
      stretch = (from: min(place, other), to: max(place, other), mark: null, channel: channel);
      _lens.choose(stretch, isDone: false);
    }, drop: () {
      if (stretch != null) return _lens.choose(stretch);
      if (isFar) return;
      final mark = isLanes ? null : _markAt(at.dx);
      if (mark != null) return _lens.pickMark(mark);
      if (at.dx >= _gutter) _lens.choose((from: place, to: place, mark: null, channel: channel));
    });
  }

  /// The mark that is nearest to a point of the screen, if one is near.
  int? _markAt(double x) {
    const near = 5.0;
    int? best;
    var far = near;
    for (final (i, mark) in _lens.told.marks.indexed) {
      if (!_lens.isShown(mark) || mark.at > _span.to || mark.at + mark.long < _span.from) continue;
      final from = _gutter + _span.xOf(mark.at, _lanes.wide), to = _gutter + _span.xOf(mark.at + mark.long, _lanes.wide), away = x < from ? from - x : max(0.0, x - to);
      if (away < far) (best, far) = (i, away);
    }
    return best;
  }

  void _zoom(double by, double x) => _span.zoom(by, ((x - _gutter) / _lanes.wide).clamp(0, 1).toDouble());

  void _onSignal(PointerSignalEvent event, {required bool isLanes}) {
    if (event is PointerScaleEvent) return _zoom(event.scale, event.localPosition.dx);
    if (event is! PointerScrollEvent) return;
    // On the names, the lanes scroll if not all of them fit.
    if (isLanes && event.localPosition.dx < _gutter && _way.hasClients && _way.position.maxScrollExtent > 0) return;
    GestureBinding.instance.pointerSignalResolver.register(event, (_) {
      final Offset(:dx, :dy) = event.scrollDelta;
      if (HardwareKeyboard.instance.isShiftPressed || dx.abs() > dy.abs()) return _span.move((dx.abs() > dy.abs() ? dx : dy) / _lanes.wide * _span.long);
      _zoom(exp(-dy / 400), event.localPosition.dx);
    });
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final keys = HardwareKeyboard.instance, isFast = keys.isShiftPressed;
    if (event is KeyUpEvent || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final step = _span.long * (isFast ? 0.5 : 0.1);
    void scroll(double by) => _way.hasClients ? _way.jumpTo((_way.offset + by).clamp(0, _way.position.maxScrollExtent)) : null;
    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowLeft: _span.move(-step);
      case LogicalKeyboardKey.arrowRight: _span.move(step);
      case LogicalKeyboardKey.arrowUp: isFast ? _lens.stretch(1.5) : scroll(-_lanes.each);
      case LogicalKeyboardKey.arrowDown: isFast ? _lens.stretch(1 / 1.5) : scroll(_lanes.each);
      case LogicalKeyboardKey.pageUp: _span.move(-_span.long);
      case LogicalKeyboardKey.pageDown: _span.move(_span.long);
      case LogicalKeyboardKey.home: _span.move(-_span.all);
      case LogicalKeyboardKey.end: _span.move(_span.all);
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  Widget _touched(Widget child, {required bool isLanes}) => MouseRegion(
    cursor: _lens.isSelecting ? SystemMouseCursors.precise : MouseCursor.defer,
    child: Listener(
      behavior: HitTestBehavior.opaque, onPointerDown: (event) => _onDown(event, isLanes: isLanes), onPointerSignal: (event) => _onSignal(event, isLanes: isLanes),
      onPointerPanZoomStart: (_) => _scale = 1, onPointerPanZoomUpdate: (event) {
        if (event.localPanDelta.dx != 0) _span.move(-event.localPanDelta.dx / _lanes.wide * _span.long);
        if (event.scale != _scale) _zoom(event.scale / _scale, event.localPosition.dx);
        _scale = event.scale;
      },
      child: child,
    ),
  );

  String get _said {
    final chosen = _lens.chosen;
    return [
      _lens.words, 'You see ${_lens.placeWords(_span.from)} to ${_lens.placeWords(_span.to)}',
      if (chosen != null) _lens.isPlace ? 'Picked: ${_lens.placeWords(chosen.from)}' : 'Picked: ${_lens.placeWords(chosen.from)} to ${_lens.placeWords(chosen.to)}',
    ].join('. ');
  }

  @override
  Widget build(BuildContext context) {
    final lens = _lens, told = lens.told, look = Look.of(context);
    lens.wear(look);
    if (told.long <= 0) return const Padding(padding: EdgeInsets.all(Gaps.l), child: Note('There is nothing in it.'));
    final notes = [...told.notes, if (told.leftOut > 0) 'It has ${inGroups(told.leftOut)} more channels, which do not show.', if (lens.trouble case final trouble?) sentence(large(trouble))];
    final hasMarks = told.marks.isNotEmpty;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (notes.isNotEmpty) Padding(padding: const EdgeInsets.symmetric(horizontal: Gaps.m), child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        for (final note in notes) Text(note, style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft)),
      ])),
      Expanded(child: LayoutBuilder(builder: (context, box) {
        const under = Fonts.lineSmall + Gaps.xs;
        final high = under + (hasMarks ? 38 : 0), room = Size(box.maxWidth, max(0, box.maxHeight - high));
        _lanes = Lanes(lens.lanes, lens.shows, room);
        final dots = MediaQuery.devicePixelRatioOf(context), wide = _lanes.wide;
        WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? lens.seenOn(wide, dots) : null);
        return ListenableBuilder(
          listenable: _span,
          builder: (context, child) => Semantics(
            container: true, label: 'The signal', value: _said, hint: 'Arrow keys move, plus and minus go closer and further away, N goes to the next mark', child: child,
          ),
          child: Focus(
            focusNode: _focus, autofocus: true, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
            child: CustomPaint(
              foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: Shapes.roundPanel, away: -Shapes.focus) : null,
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                SizedBox(height: room.height, child: Stack(children: [
                  Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: LanesPainter(lens, _lanes, look, _way, _letters)))),
                  Positioned.fill(child: Barred(_way, child: SingleChildScrollView(controller: _way, primary: false, child: _touched(isLanes: true, SizedBox(
                    height: max(room.height, _lanes.high), width: double.infinity, child: _Scales(lens, _lanes),
                  ))))),
                  if (lens.lanes.isEmpty && lens.told.channels.isNotEmpty)
                    const Padding(padding: EdgeInsets.all(Gaps.l), child: Note('All channels are switched off. Switch one on at the left.')),
                  if (lens.isTooFar && lens.asks != null)
                    // At the right, since the start is there already.
                    Positioned(left: _gutter, right: _right + Gaps.m, top: Gaps.m, child: Align(alignment: Alignment.topRight, child: _Asks(lens))),
                ])),
                SizedBox(height: high, child: _touched(isLanes: false, RepaintBoundary(child: CustomPaint(size: Size.infinite, painter: RulerPainter(lens, _lanes, look, _letters))))),
              ]),
            ),
          ),
        );
      })),
      Padding(padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.s), child: ListenableBuilder(listenable: _span, builder: (context, _) => _Foot(lens))),
    ]);
  }
}

class _Asks extends StatelessWidget {
  const _Asks(this.lens);
  final StripLens lens;

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours;
    return Container(
      constraints: const BoxConstraints(maxWidth: 360),
      padding: const EdgeInsets.all(Gaps.m), decoration: BoxDecoration(color: colours.card, border: Border.all(color: colours.edge), borderRadius: BorderRadius.circular(Shapes.round)),
      child: MayRead(asks: lens.asks!, does: 'Show all of it', onYes: lens.sayYes),
    );
  }
}

/// Two buttons for each lane that has the room: its waves lower and higher.
class _Scales extends StatelessWidget {
  const _Scales(this.lens, this.lanes);
  final StripLens lens;
  final Lanes lanes;

  static const _least = 88.0;

  @override
  Widget build(BuildContext context) => Stack(children: [
    if (lanes.shows != Shows.pitches && lanes.each >= _least)
      for (final (i, channel) in lanes.channels.indexed) Positioned(
        left: Gaps.s, top: lanes.waveOf(i)!.center.dy + 6,
        child: Row(children: [
          SignButton(words: 'Lower waves of ${channel.name}', sign: Signs.flatter, isLow: true, onPress: () => lens.stretch(1 / 1.5, channel.at)),
          SignButton(words: 'Higher waves of ${channel.name}', sign: Signs.taller, isLow: true, onPress: () => lens.stretch(1.5, channel.at)),
        ]),
      ),
  ]);
}

/// What a line on the screen stands for, so that nobody takes it for a single value.
class _Foot extends StatelessWidget {
  const _Foot(this.lens);
  final StripLens lens;

  String get _wave {
    final drawn = [for (final one in lens.lanes) ?lens.window?.channels[one.at]], each = drawn.fold(0.0, (most, one) => max(most, one.low == null ? 0 : one.each));
    if (drawn.isEmpty) return '';
    return each == 0 ? 'Every single value.' : 'Each line goes from the lowest to the highest of ${inGroups(max(2, each.round()))} values, so no peak is lost.';
  }

  String _pitches(bool isDark) {
    final said = lens.lanes.map((one) => lens.painted[one.at]?.said).nonNulls.firstOrNull;
    if (said == null) return '';
    return [
      'Pitches: ${isDark ? 'lighter' : 'darker'} is stronger.',
      if (!said.isExact && said.parts == 1) 'From this far, each place shows the pitches of 1 of its ${inGroups(said.allParts)} moments.',
      if (!said.isExact && said.parts > 1) 'From this far, each place shows the strongest of ${inGroups(said.parts)} of its ${inGroups(said.allParts)} moments.',
    ].join(' ');
  }

  /// Whether a value that shows reaches the end of what the file can hold.
  bool get _isFull {
    final window = lens.window, span = lens.span;
    if (window == null || lens.shows == Shows.pitches) return false;
    for (final channel in lens.lanes) {
      final drawn = window.channels[channel.at], full = channel.full;
      if (drawn == null || full == null) continue;
      if (drawn.ends case final ends? when ends.low > full.low && ends.high < full.high) continue;
      final low = drawn.low, high = drawn.high;
      if (low != null && high != null) {
        final from = max(0, (span.from - window.from) ~/ window.wide), to = min(low.length, (span.to - window.from) ~/ window.wide + 1);
        for (var i = from; i < to; i++) {
          if (low[i] <= full.low || high[i] >= full.high) return true;
        }
      }
      for (final piece in drawn.pieces) {
        for (final (i, value) in piece.values.indexed) {
          final at = piece.at + i * piece.every;
          if (at >= span.from && at <= span.to && (value <= full.low || value >= full.high)) return true;
        }
      }
    }
    return false;
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    // Whatever can be said has its room all the time, or the lanes would jump while somebody moves.
    final canBeFull = lens.shows != Shows.pitches && lens.lanes.any((one) => switch ((lens.endsOf(one.at), one.full)) {
      (final ends?, final full?) => ends.low <= full.low || ends.high >= full.high, _ => false,
    });
    Widget line(String words, [Color? colour]) => SizedBox(height: Fonts.lineSmall, child: Text(words, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft.copyWith(color: colour)));
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      if (lens.shows != Shows.pitches) line(_wave),
      if (lens.shows != Shows.wave) line(_pitches(look.theme.isDark)),
      if (canBeFull) line(_isFull ? 'Orange edge: as high as the file can hold, so the top was probably cut off.' : '', look.colours.heavy),
    ]);
  }
}

/// Words that are painted again and again while somebody moves.
class Letters {
  final _all = <(String, Color, FontWeight, double), TextPainter>{};

  TextPainter of(String words, Look look, {Color? colour, FontWeight weight = Fonts.plain, double wide = double.infinity}) {
    final own = colour ?? look.colours.soft;
    if (_all.length > 600) dispose();
    return _all[(words, own, weight, wide)] ??= TextPainter(
      text: TextSpan(text: words, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: own, weight: weight)), textDirection: TextDirection.ltr, maxLines: 1, ellipsis: '…',
    )..layout(maxWidth: wide);
  }

  void dispose() {
    for (final one in _all.values) {
      one.dispose();
    }
    _all.clear();
  }
}

/// The lines of the ruler, with their words.
List<({double x, String words})> _ruler(StripLens lens, double wide) {
  const room = 110.0;
  final span = lens.span, most = max(1, wide ~/ room), step = lens.told.hasTime ? timeStep(span.long, most) : max(1.0, stepFor(span.long, most));
  return [
    for (var i = (span.from / step - 1e-6).ceil(); i * step <= span.to; i++)
      if (span.xOf(i * step, wide) case final x when x >= -0.5) (x: _gutter + x, words: lens.placeWords(i * step, step: step)),
  ];
}

/// What was picked, across the lanes or the ruler: a soft ground behind everything, and its two ends in front.
void _paintChosen(Canvas canvas, StripLens lens, double wide, double high, Look look, {required bool isBehind}) {
  final chosen = lens.chosen, span = lens.span;
  if (chosen == null || !lens.isChosenSeen) return;
  final from = _gutter + span.xOf(chosen.from, wide).clamp(0, wide), to = _gutter + span.xOf(chosen.to, wide).clamp(0, wide), line = Paint()..color = look.colours.main;
  if (isBehind) return canvas.drawRect(Rect.fromLTRB(from, 0, to, high), Paint()..color = look.colours.target);
  for (final x in {if (chosen.from >= span.from) from, if (chosen.to <= span.to) to}) {
    canvas.drawRect(Rect.fromLTWH(x - 0.75, 0, 1.5, high), line);
  }
}

class LanesPainter extends CustomPainter {
  LanesPainter(this.lens, this.lanes, this.look, this.way, this.letters) : super(repaint: Listenable.merge([lens, lens.span, way]));
  final StripLens lens;
  final Lanes lanes;
  final Look look;
  final ScrollController way;
  final Letters letters;

  @override
  void paint(Canvas canvas, Size size) {
    final top = way.hasClients ? way.offset : 0.0, colours = look.colours, wide = lanes.wide, span = lens.span;
    canvas.clipRect(Offset.zero & size);
    final grid = Paint()..color = colours.gridStrong;
    for (final (:x, words: _) in _ruler(lens, wide)) {
      canvas.drawRect(Rect.fromLTWH(x.roundToDouble(), 0, 1, size.height), grid);
    }
    _paintChosen(canvas, lens, wide, size.height, look, isBehind: true);
    canvas
      ..save()
      ..translate(0, -top);
    for (var i = max(0, top ~/ lanes.each); i < lanes.channels.length && i * lanes.each < top + size.height; i++) {
      final channel = lanes.channels[i];
      final (:low, :high) = lens.scaleOf(channel);
      if (lanes.pitchesOf(i) case final box?) _paintPitches(canvas, channel, box);
      if (lanes.waveOf(i) case final box?) _paintLane(canvas, channel, Lane(box, low, high), span);
      _paintName(canvas, channel, i, low, high);
    }
    canvas.restore();
    _paintGaps(canvas, size);
    _paintChosen(canvas, lens, wide, size.height, look, isBehind: false);
    _paintValues(canvas, top);
  }

  /// Where nothing was measured, and that it is so.
  void _paintGaps(Canvas canvas, Size size) {
    final span = lens.span, back = Paint()..color = look.colours.card;
    for (final (:from, :to) in lens.told.gaps) {
      if (to < span.from || from > span.to) continue;
      final box = Rect.fromLTRB(_gutter + max(0, span.xOf(from, lanes.wide)), 0, _gutter + min(lanes.wide, span.xOf(to, lanes.wide)), size.height);
      canvas.drawRect(box, back);
      final words = letters.of('nothing measured', look);
      if (box.width > words.width + Gaps.s) words.paint(canvas, Offset(box.center.dx - words.width / 2, box.center.dy - words.height / 2));
    }
  }

  void _paintLane(Canvas canvas, Channel channel, Lane lane, Span span) {
    final sight = (from: span.from, to: span.to);
    final window = lens.window, all = lens.all, own = window?.channels[channel.at], far = all?.channels[channel.at], colours = look.colours, box = lane.box;
    if (lane.low < 0 && lane.high > 0) canvas.drawRect(Rect.fromLTWH(box.left, lane.yOf(0).roundToDouble(), box.width, 1), Paint()..color = colours.gridStrong);
    void wave(Drawn drawn, StripWindow of, double from, double to) {
      final edges = paintWave(canvas, lane, drawn, of, sight, colours.seriesBlue, full: channel.full, from: from, to: to);
      paintEdges(canvas, box, edges, full: colours.seriesOrange, cut: colours.soft);
    }

    if (own == null || window == null) {
      if (far != null) wave(far, all!, 0, box.width);
      return;
    }
    // What is not read yet comes from the strip below, which is less fine.
    final from = span.xOf(window.from, box.width).clamp(0.0, box.width), to = span.xOf(window.to, box.width).clamp(0.0, box.width);
    if (far != null) {
      wave(far, all!, 0, from);
      wave(far, all, to, box.width);
    }
    wave(own, window, from, to);
  }

  void _paintPitches(Canvas canvas, Channel channel, Rect box) {
    final painted = lens.painted[channel.at], span = lens.span;
    if (painted == null) return;
    final (:said, :image) = painted;
    final from = box.left + span.xOf(said.from, box.width), to = box.left + span.xOf(said.to, box.width);
    canvas
      ..save()
      ..clipRect(box)
      ..drawImageRect(image, Rect.fromLTWH(0, 0, image.width.toDouble(), image.height.toDouble()), Rect.fromLTRB(from, box.top, to, box.bottom), Paint()..filterQuality = FilterQuality.medium)
      ..restore();
    final taken = <double>[];
    for (final step in const [1, 5, 2]) {
      for (var ten = 1; ten <= 1000000; ten *= 10) {
        final pitch = step * ten;
        if (pitch < said.lowest || pitch > said.highest) continue;
        final y = box.top + said.shareOf(pitch.toDouble()) * box.height;
        if (taken.any((one) => (one - y).abs() < Fonts.lineSmall + 2) || y < box.top + 8 || y > box.bottom - 8) continue;
        taken.add(y);
        final words = letters.of(pitch >= 1000 ? '${pitch ~/ 1000} kHz' : '$pitch Hz', look);
        words.paint(canvas, Offset(_gutter - Gaps.s - words.width, y - words.height / 2));
        canvas.drawRect(Rect.fromLTWH(_gutter - Gaps.xs - 1, y, Gaps.xs, 1), Paint()..color = look.colours.soft);
      }
    }
  }

  static String _short(double value, Channel channel) {
    final own = channel.isSound ? value * 100 : value, words = write(own, significant: own.abs() >= 1000 ? 4 : 2);
    return channel.isSound ? '$words%' : words;
  }

  /// Its name at the left, and the ends of its scale beside the lane, where there is room for them.
  void _paintName(Canvas canvas, Channel channel, int lane, double low, double high) {
    final box = lanes.waveOf(lane) ?? lanes.pitchesOf(lane)!, hasScale = lanes.shows != Shows.pitches && box.height >= 60, unit = channel.unit;
    const wide = _gutter - Gaps.m - Gaps.s;
    final name = letters.of(channel.name, look, colour: look.colours.text, weight: Fonts.strong, wide: hasScale && unit.isEmpty ? 60 : wide);
    final hasButtons = lanes.each >= _Scales._least && lanes.shows != Shows.pitches, y = box.center.dy - (hasButtons ? name.height - 2 : name.height / 2);
    name.paint(canvas, Offset(Gaps.m, y));
    if (name.width + Gaps.xs < wide && unit.isNotEmpty) letters.of(unit, look, wide: wide - name.width - Gaps.xs).paint(canvas, Offset(Gaps.m + name.width + Gaps.xs, y));
    if (!hasScale) return;
    for (final (value, at) in [(high, box.top - 3), (low, box.bottom - Fonts.lineSmall + 3)]) {
      final words = letters.of(_short(value, channel), look);
      words.paint(canvas, Offset(_gutter - Gaps.s - words.width, at));
    }
  }

  /// A dot at each value of the moment that was picked.
  void _paintValues(Canvas canvas, double top) {
    final chosen = lens.chosen, span = lens.span, facts = lens.facts;
    if (chosen == null || facts == null || !lens.isPlace) return;
    for (final one in (facts['channels'] as List).cast<Map<String, dynamic>>()) {
      final lane = lanes.channels.indexWhere((channel) => channel.at == one['channel']), value = one['value'] as num?, at = one['at'] as num?;
      final box = lane < 0 ? null : lanes.waveOf(lane);
      if (box == null || value == null || at == null || at < span.from || at > span.to) continue;
      final (:low, :high) = lens.scaleOf(lanes.channels[lane]);
      final y = Lane(box, low, high).yOf(value.toDouble()).clamp(box.top, box.bottom) - top;
      final spot = Offset(_gutter + span.xOf(at.toDouble(), lanes.wide), y);
      canvas
        ..drawCircle(spot, 5, Paint()..color = look.colours.panel)
        ..drawCircle(spot, 3.5, Paint()..color = look.colours.main);
    }
  }

  @override
  bool shouldRepaint(LanesPainter old) => old.lens != lens || old.lanes != lanes || old.look != look;
}

/// The words of the ruler, and below them the marks with what they say.
class RulerPainter extends CustomPainter {
  RulerPainter(this.lens, this.lanes, this.look, this.letters) : super(repaint: Listenable.merge([lens, lens.span]));
  final StripLens lens;
  final Lanes lanes;
  final Look look;
  final Letters letters;

  @override
  void paint(Canvas canvas, Size size) {
    final wide = lanes.wide, span = lens.span, told = lens.told, grid = Paint()..color = look.colours.gridStrong;
    canvas.clipRect(Offset.zero & size);
    for (final (:x, words: said) in _ruler(lens, wide)) {
      final words = letters.of(said, look);
      canvas.drawRect(Rect.fromLTWH(x.roundToDouble(), 0, 1, Gaps.xs + 2), grid);
      if (x + Gaps.xs + words.width <= size.width) words.paint(canvas, Offset(x + Gaps.xs, 1));
    }
    _paintChosen(canvas, lens, wide, size.height, look, isBehind: true);
    _paintChosen(canvas, lens, wide, size.height, look, isBehind: false);
    if (told.marks.isEmpty) return;
    const top = Fonts.lineSmall + Gaps.xs + 2, high = 11.0;
    letters.of('marks', look).paint(canvas, const Offset(Gaps.m, top - 4));
    canvas
      ..save()
      ..clipRect(Rect.fromLTRB(_gutter - 2, 0, _gutter + wide + _right, size.height));
    var free = _gutter - Gaps.s;
    for (final (i, mark) in told.marks.indexed) {
      if (mark.at > span.to) break;
      if (!lens.isShown(mark) || mark.at + mark.long < span.from) continue;
      final from = max(_gutter, _gutter + span.xOf(mark.at, wide)), to = _gutter + min(wide, span.xOf(mark.at + mark.long, wide)), isChosen = lens.chosen?.mark == i;
      final box = Rect.fromLTRB(from, top, max(from + 3, to), top + high);
      canvas.drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(Shapes.roundBar)), Paint()..color = isChosen ? look.colours.main : colourOf(mark.kind, look));
      final words = letters.of(told.kinds[mark.kind], look, colour: isChosen ? look.colours.medium : look.colours.text, wide: 160);
      if (from < free + Gaps.s || from + words.width > size.width) continue;
      words.paint(canvas, Offset(from, top + high));
      free = from + words.width;
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(RulerPainter old) => old.lens != lens || old.lanes != lanes || old.look != look;
}
