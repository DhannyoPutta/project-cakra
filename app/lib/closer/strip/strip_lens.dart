// Anything that was measured one after the other: a sound, a heart, a machine that shakes. From far
// away, each line on the screen goes from the lowest to the highest value of its place. Up close,
// one sees each value.

import 'dart:async';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../../parts/button.dart';
import '../../parts/choice.dart' show OneOf;
import '../../state.dart' show inGroups;
import '../lens.dart';
import '../span.dart';
import 'clock.dart';
import 'paints.dart';
import 'strip_picked.dart';
import 'strip_sides.dart';
import 'strip_view.dart';
import 'told.dart';

/// What somebody picked: a moment, or all between two of them. It can be one of the marks, and it
/// was clicked in one of the channels.
typedef Pick = ({double from, double to, int? mark, int channel});

/// What the lanes show.
enum Shows { wave, pitches, both }

/// The pitches of one channel, as a picture.
typedef Painted = ({Strengths said, ui.Image image});

class StripLens extends Lens {
  StripLens(this.thing) : told = StripAbout(thing.about.more, isSound: thing.about.kind == 'wav') {
    final fastest = told.channels.map((one) => one.rate ?? 1).fold(1.0, max);
    span = Span(max(told.long, 1e-9), least: _least / (told.hasTime ? fastest : 1));
    span.addListener(_onSpan);
    shown = {for (final one in told.channels.take(_mostAtFirst)) one.at};
    shows = isSound && shown.length <= 2 && hasPitches ? Shows.both : Shows.wave;
    if (told.long > 0 && shown.isNotEmpty) unawaited(_loadAll());
  }

  final OneThing thing;
  final StripAbout told;
  late final Span span;

  /// So many values show at least.
  static const _least = 8;

  /// With more of them, one switches on what one wants to see.
  static const _mostAtFirst = 32;

  bool get isSound => thing.about.kind == 'wav';
  bool get hasPitches => told.hasTime && told.channels.any((one) => one.full != null);

  // What shows.

  /// The channels that show, by their places in the list.
  late Set<int> shown;
  List<Channel> get lanes => [for (final one in told.channels) if (shown.contains(one.at)) one];

  void show(Iterable<int> channels) {
    shown = {...channels};
    _load();
    if (_chosen != null) _loadPicked();
    tell();
  }

  void turn(int channel, bool isOn) => show(isOn ? {...shown, channel} : shown.difference({channel}));

  late Shows shows;
  void showAs(Shows next) {
    shows = next;
    _load();
    tell();
  }

  /// Only the marks of one kind, or all.
  int? onlyKind;
  void showKind(int? kind) {
    onlyKind = kind;
    tell();
  }

  bool isShown(Mark mark) => onlyKind == null || mark.kind == onlyKind;

  // How high the waves are. It stays the same while somebody moves on, so that two places can be compared.

  final _times = <int, double>{};
  static const _mostTimes = 4096.0;

  /// Makes the waves of a channel, or of all that show, so many times as high.
  void stretch(double by, [int? channel]) {
    for (final one in channel == null ? shown : {channel}) {
      _times[one] = ((_times[one] ?? 1) * by).clamp(1 / 64, _mostTimes);
    }
    tell();
  }

  /// The lowest and highest value of a channel, as far as it was read.
  ({double low, double high})? endsOf(int channel) => (all ?? window)?.channels[channel]?.ends;

  /// Which values fit into the lane of a channel, or all of them for the strip below.
  ({double low, double high}) scaleOf(Channel channel, {bool isWhole = false}) {
    final times = isWhole ? 1 : _times[channel.at] ?? 1;
    if (isSound) {
      // Both ears have the same scale, or one could not tell which one is louder.
      final most = told.channels.map((one) => endsOf(one.at)).nonNulls.fold(0.0, (most, one) => max(most, max(one.low.abs(), one.high.abs())));
      final size = (most == 0 ? 1.0 : most) / times;
      return (low: -size, high: size);
    }
    final ends = endsOf(channel.at) ?? (low: -1.0, high: 1.0);
    var (:low, :high) = ends;
    if (low == high) (low, high) = (low - 1, high + 1);
    // What is 0 stays where it is, if there is such a place.
    final still = low <= 0 && high >= 0 ? 0.0 : (low + high) / 2;
    return (low: still + (low - still) / times, high: still + (high - still) / times);
  }

  /// All lanes as one, for where there is no room for each: how far any of them is from its middle, as a share of its scale.
  Drawn? get together {
    final from = all;
    if (from == null) return null;
    if (_togetherOf == (from, shown)) return _together;
    _togetherOf = (from, shown);
    final low = Float32List(from.places)..fillRange(0, from.places, double.nan), high = Float32List(from.places)..fillRange(0, from.places, double.nan);
    for (final channel in lanes) {
      final drawn = from.channels[channel.at], scale = scaleOf(channel, isWhole: true), still = scale.low <= 0 && scale.high >= 0 ? 0.0 : (scale.low + scale.high) / 2;
      final most = max(scale.high - still, still - scale.low), least = drawn?.low, highest = drawn?.high;
      if (least == null || highest == null) continue;
      for (var i = 0; i < from.places; i++) {
        final down = (least[i] - still) / most, up = (highest[i] - still) / most;
        if (!(down >= low[i])) low[i] = down;
        if (!(up <= high[i])) high[i] = up;
      }
    }
    return _together = Drawn.of(low, high);
  }

  Drawn? _together;
  (StripWindow, Set<int>)? _togetherOf;

  // What was read.

  /// All of the file, for the strip below and for what is not there yet.
  StripWindow? all;

  /// What shows, and as much again beside it.
  StripWindow? window;
  final painted = <int, Painted>{};

  /// Before somebody said yes to reading all of a large file.
  HeavyRead? asks;

  /// More shows than can be read without that yes.
  bool isTooFar = false;
  String? trouble;
  bool _knows = false;

  final _newest = Newest(), _newestPitches = Newest(), _signal = Signal();
  double _wide = 0, _dots = 1;
  static const _placesOfAll = 1600;

  Future<void> _loadAll() async {
    try {
      final said = await thing.ask({
        'is': 'window', 'channels': [for (final one in told.channels) one.at], 'from': 0, 'to': told.long, 'places': _placesOfAll,
      }, knows: _knows, signal: _signal);
      if (isGone) return;
      if (said['asks'] case final Json heavy) {
        asks = HeavyRead(heavy);
        // The start is there at once.
        span.show(0, max(told.quick * 0.99, 1e-9));
      } else {
        asks = null;
        isTooFar = false;
        all = StripWindow(said);
      }
      _load();
    } on Object catch (error) {
      if (_signal.isOver) return;
      trouble = wordsOf(error);
    }
    tell();
  }

  void sayYes() {
    _knows = true;
    unawaited(_loadAll());
    if (chosen != null) _loadPicked();
  }

  /// The stage says how wide it is, and how many dots of the screen one of its points has.
  void seenOn(double wide, double dots) {
    if (wide == _wide && dots == _dots) return;
    _wide = wide;
    _dots = min(2, dots);
    _load();
  }

  void _onSpan() {
    if (!_isEnough) _load();
  }

  /// So much more is read at each side, for whoever moves on. Of a large file, not so much that it asks.
  double get _beside {
    final wanted = span.long * 0.5;
    return all != null || asks == null || _knows ? wanted : min(wanted, max(0, (told.quick - span.long) / 2));
  }

  /// Whether what was read last has all that shows, as fine as it can be, and a little more.
  bool get _isEnough {
    final last = window;
    if (last == null || last.channels.length != shown.length) return false;
    final spare = _beside * 0.4, fine = span.long / (_wide * _dots);
    return last.from <= max(0, span.from - spare) && last.to >= min(span.all, span.to + spare) && (last.wide / fine - 1).abs() < 0.01;
  }

  void _load() {
    if (_wide <= 0 || told.long <= 0 || shown.isEmpty) return;
    unawaited(_newest.ask((signal) async {
      // As it is now, and not when it was asked for.
      final channels = shown.toList()..sort(), beside = _beside;
      final from = max(0.0, span.from - beside), to = min(span.all, span.to + beside), places = ((to - from) / span.long * _wide * _dots).round();
      try {
        final said = await thing.ask({'is': 'window', 'channels': channels, 'from': from, 'to': to, 'places': max(1, places)}, knows: _knows, signal: signal);
        if (isGone) return;
        if (said['asks'] case final Json heavy) {
          asks = HeavyRead(heavy);
          isTooFar = true;
        } else {
          window = StripWindow(said);
          isTooFar = false;
        }
        trouble = null;
      } on Object catch (error) {
        if (signal.isOver) return;
        trouble = wordsOf(error);
      }
      tell();
    }));
    if (shows != Shows.wave && hasPitches) _loadPitches();
  }

  /// One channel after the other, and only for what still shows.
  void _loadPitches() => unawaited(_newestPitches.ask((signal) async {
    final from = span.from, to = span.to, beside = span.long * 0.1;
    for (final channel in lanes) {
      if (channel.full == null) continue;
      if (from != span.from || to != span.to || shows == Shows.wave) return;
      try {
        final said = await thing.ask({
          'is': 'pitches', 'channel': channel.at, 'from': max(0.0, from - beside), 'to': min(span.all, to + beside), 'places': (_wide / 1.5).round().clamp(1, 1200), 'rows': _rows,
        }, knows: _knows, signal: signal);
        if (isGone) return;
        if (said['asks'] != null) continue;
        await _paint(channel, Strengths(said));
      } on Object catch (error) {
        if (signal.isOver) return;
        trouble = wordsOf(error);
      }
      tell();
    }
  }));

  static const _rows = 144;

  Look? _look;

  /// In which colours the pitches are drawn.
  void wear(Look look) {
    if (identical(look, _look)) return;
    _look = look;
    for (final MapEntry(:key, :value) in {...painted}.entries) {
      unawaited(_paint(told.channels[key], value.said));
    }
  }

  Future<void> _paint(Channel channel, Strengths said) async {
    final look = _look;
    if (look == null) return;
    final ends = endsOf(channel.at), full = channel.full!;
    final loudest = ends == null ? 1.0 : max(1e-6, max(ends.low.abs(), ends.high.abs()) / ((full.high - full.low) / 2));
    final image = await pictureOf(said, look, loudest: loudest);
    if (isGone) return image.dispose();
    painted[channel.at]?.image.dispose();
    painted[channel.at] = (said: said, image: image);
    tell();
  }

  // What is picked.

  Pick? get chosen => _chosen;
  Pick? _chosen;

  /// What the core says about it: `at` or `stretch`. And the picture of a stretch.
  Json? facts;
  StripWindow? pickedWindow;
  HeavyRead? pickedAsks;
  String? pickedTrouble;
  final _newestPicked = Newest();

  /// While somebody still drags, only its length is known.
  void choose(Pick? next, {bool isDone = true}) {
    _chosen = next;
    facts = pickedWindow = pickedAsks = pickedTrouble = null;
    if (next != null && isDone) _loadPicked();
    tell();
  }

  bool get isPlace => _chosen!.from == _chosen!.to;
  bool get isChosenSeen => _chosen!.to >= span.from && _chosen!.from <= span.to;

  void pickMark(int mark) {
    final one = told.marks[mark];
    // Its middle, if it is longer than what shows.
    if (one.at + one.long < span.from || one.at > span.to) span.bring(one.at + min(one.long, span.long) / 2);
    choose((from: one.at, to: one.at + one.long, mark: mark, channel: _chosen?.channel ?? lanes.firstOrNull?.at ?? 0));
  }

  void _loadPicked() => unawaited(_newestPicked.ask((signal) async {
    final it = _chosen;
    if (it == null) return;
    final channels = [for (final one in lanes) one.at], beside = (it.to - it.from) * 0.15;
    if (channels.isEmpty) return;
    try {
      final said = await thing.ask(
        it.from == it.to ? {'is': 'at', 'channels': channels, 'at': it.from} : {'is': 'stretch', 'channels': channels, 'from': it.from, 'to': it.to}, knows: _knows, signal: signal,
      );
      final small = it.from == it.to ? null : await thing.ask({
        'is': 'window', 'channels': [it.channel], 'from': max(0.0, it.from - beside), 'to': min(span.all, it.to + beside), 'places': 520,
      }, knows: _knows, signal: signal);
      if (isGone || it != _chosen) return;
      pickedAsks = said['asks'] == null ? null : HeavyRead(said['asks']);
      facts = said['asks'] == null ? said : null;
      pickedWindow = small == null || small['asks'] != null ? null : StripWindow(small);
    } on Object catch (error) {
      if (signal.isOver || it != _chosen) return;
      pickedTrouble = wordsOf(error);
    }
    tell();
  }));

  /// The next mark, or the one before, from what is picked. Without that, from what shows.
  void toMark(int by) {
    final marks = told.marks, from = _chosen?.mark, place = _chosen?.from ?? (by > 0 ? span.from : span.to);
    var at = from ?? (by > 0 ? marks.indexWhere((one) => one.at >= place) : marks.lastIndexWhere((one) => one.at <= place));
    if (at < 0) return;
    if (from != null) at += by;
    while (at >= 0 && at < marks.length) {
      if (isShown(marks[at])) return pickMark(at);
      at += by;
    }
  }

  /// Dragging selects a stretch instead of moving. With the key Shift it always does.
  bool isSelecting = false;

  // How it is written.

  /// A moment, as fine as the values are. Or the number of a value.
  String placeWords(double at, {double? step}) {
    if (!told.hasTime) return inGroups(at.round());
    final fastest = told.channels.map((one) => one.rate ?? 1).fold(1.0, max);
    return clockWords(at, digits: min(digitsFor(step ?? 1 / fastest), 6), hasHours: told.long >= 3600);
  }

  /// A value with as many digits as say something beside the others of its channel.
  String sayValue(Channel channel, double value) {
    final ends = endsOf(channel.at), far = ends == null ? 0.0 : ends.high - ends.low;
    return channel.say(far <= 0 || channel.isSound ? value : double.parse(value.toStringAsFixed((4 - (log(far) / ln10).floor()).clamp(0, 12))));
  }

  String lengthWords(double long) => told.hasTime ? longWords(long) : '${inGroups(long.round())} values';

  @override
  String get words {
    final channels = told.channels.length + told.leftOut, one = told.channels.firstOrNull, rate = one?.rate;
    return [
      told.hasTime ? '${longWords(told.long)}${isSound ? ' of sound' : ''}' : '${inGroups(told.long.round())} numbers',
      if (channels > 1) '${inGroups(channels)} channels',
      if (rate != null && (channels == 1 || isSound)) '${inGroups(rate.round())} values in a second',
    ].join(', ');
  }

  @override
  Widget stage(BuildContext context) => StripView(this);
  @override
  Widget groups(BuildContext context) => StripGroups(this);
  @override
  Widget overview(BuildContext context) => StripOverview(this);
  @override
  Widget picked(BuildContext context) => StripPicked(this);

  @override
  List<Widget> tools(BuildContext context) => told.long <= 0 ? const [] : [
    if (hasPitches) OneOf<Shows>(
      words: 'What the lanes show', isLow: true, value: shows, onPick: showAs, all: const [(Shows.wave, 'Wave'), (Shows.pitches, 'Pitches'), (Shows.both, 'Both')],
    ),
    Button('Select', isLow: true, isOn: isSelecting, hint: 'Dragging selects a stretch. With Shift it always does', onPress: () {
      isSelecting = !isSelecting;
      tell();
    }),
    SignButton(words: 'Lower waves (Shift and down)', sign: Signs.flatter, isLow: true, onPress: () => stretch(1 / 1.5)),
    SignButton(words: 'Higher waves (Shift and up)', sign: Signs.taller, isLow: true, onPress: () => stretch(1.5)),
    ListenableBuilder(listenable: span, builder: (context, _) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
      SignButton(words: 'Further away (-)', sign: 'm3 8h10', isLow: true, isOff: span.isAll, onPress: () => span.zoom(1 / 2)),
      SignButton(words: 'Closer (+)', sign: Signs.add, isLow: true, isOff: span.long <= span.least * 1.001, onPress: () => span.zoom(2)),
    ])),
  ];

  @override
  bool onKey(KeyEvent event) {
    switch (event.character) {
      case '+' || '=': span.zoom(1.5);
      case '-': span.zoom(1 / 1.5);
      case '0': span.showAll();
      case 'n': toMark(1);
      case 'N': toMark(-1);
      default: return false;
    }
    return true;
  }

  @override
  void dispose() {
    _signal.abort();
    _newest.dispose();
    _newestPitches.dispose();
    _newestPicked.dispose();
    for (final one in painted.values) {
      one.image.dispose();
    }
    span.dispose();
    super.dispose();
  }
}
