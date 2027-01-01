// One sequence, such as a chromosome, with all that the files beside each other say about it: its
// letters, the reads on it, its genes and its variants. Each file is a `Layer`.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../core/things.dart';
import '../../parts/choice.dart' show OneOf;
import '../../state.dart' show inGroups;
import '../lens.dart';
import '../span.dart';
import 'along.dart';
import 'genome_sides.dart';
import 'genome_view.dart';
import 'ink.dart' show leastCell;
import 'layer.dart';
import 'searching.dart';
import 'told.dart';

/// What somebody picked. It stays so while they move on, also to another sequence.
typedef Picked = ({String name, int at, int? read, int? readTo, Mark? mark, Layer? from});

class GenomeLens extends Lens with Searching {
  GenomeLens(OneThing thing, Json sum) {
    main = Layer(thing, sum, tell);
    layers.add(main);
    span.addListener(_want);
    if (main.sequence == null && sequencesOf(sum).isNotEmpty) {
      // The first one can be empty, such as a chromosome without any reads.
      final all = sequencesOf(sum);
      unawaited(show(all.where((one) => one.many != 0 && one.long > 0).firstOrNull ?? all.first));
    }
    unawaited(_findOthers());
  }

  /// The file that somebody looks at. It says which sequences there are.
  late final Layer main;
  final layers = <Layer>[];
  Layer? layerOf(String kind) => layers.where((one) => one.kind == kind && one.isOn && one.sequence != null).firstOrNull;
  Layer? get letters => layerOf('fasta');
  Layer? get reads => layerOf('sam');

  Sequence? get sequence => main.sequence;

  /// Less than that never shows.
  static const _least = 10.0;
  Span span = Span(1);
  final down = Down();
  double _wide = 0;
  double get wide => _wide;
  double get cell => span.long == 0 ? 0 : _wide / span.long;
  bool get isNear => cell >= leastCell;

  void sees(double wide) {
    _wide = wide;
    _want();
    tell();
  }

  void _want() {
    for (final one in layers) {
      one.want(span, _wide);
    }
  }

  Future<void> show(Sequence next, {int? from, int? to}) async {
    final isSame = sequence?.of == next.of;
    if (!isSame) {
      span.removeListener(_want);
      span.dispose();
      span = Span(max(1, next.long).toDouble(), least: min(_least, max(1, next.long).toDouble()));
      span.addListener(_want);
      down.value = 0;
      for (final one in layers) {
        unawaited(one == main ? main.goTo(next) : one.goToName(next.name));
      }
      if (layerOf('sam') case final reads? when reads.thing.about.bytes < _light) unawaited(reads.findDiffers());
    }
    if (from != null) _bring(from, to ?? from + 1);
    _want();
    tell();
  }

  /// Shows this part with room beside it. One place shows with its letters, if it does not show already.
  void _bring(int from, int to) {
    if (to - from <= 1 && from >= span.from && to <= span.to && isNear) return;
    final long = to - from <= 1 ? (_wide <= 0 ? 80.0 : _wide / (leastCell + 2)) : max((to - from) * 1.0, _least), middle = (from + to) / 2;
    span.show(middle - long / 2, middle + long / 2);
  }

  // Files beside this one.

  /// Files that could lie on it, and how large they are: those of the same result, and then those of
  /// other steps.
  final others = <({ThingOf thing, int bytes})>[];

  /// Up to so many bytes are read without a question.
  static const _light = 300000000;
  static final _known = RegExp(r'\.(fa|fasta|fna|sam|gff|gff3|gtf|bed|vcf)$', caseSensitive: false);

  Future<void> _findOthers() async {
    final OneThing(:server, :thing) = main.thing;
    final (:step, :result, :name, readAs: _) = thing;
    Future<void> take(Future<List<({ThingOf thing, int bytes})>> Function() find) async {
      try {
        final all = await find();
        if (isGone) return;
        others.addAll(all);
        tell();
        for (final one in all) {
          // One of each kind comes by itself, if it knows the same sequences.
          if (one.bytes <= _light && layers.length < 5) await add(one.thing, isAsked: false);
        }
      } on Object {
        // Without them, the file itself still shows.
      }
    }
    if (name != null) {
      await take(() async {
        final all = await server.things(step, result);
        return [
          for (final (i, one) in all.names.indexed) if (one != name && _known.hasMatch(one))
            (thing: (step: step, result: result, name: one, readAs: null), bytes: all.bytes[i]),
        ].take(20).toList();
      });
    }
    await take(() async => [for (final one in await server.besideOf(thing)) (thing: one.thing, bytes: one.bytes)].take(20).toList());
  }

  /// Whether both can be the same sequence. Many kinds of animals have a `chr1`, and only its length
  /// tells them apart.
  bool _agrees(Layer layer, Sequence its, Sequence own) {
    bool isKnown(Layer layer, Sequence one) => layer.isLetters || one.json['is_long_known'] == true;
    return switch ((isKnown(layer, its), isKnown(main, own))) {
      (true, true) => its.long == own.long, (true, false) => its.long >= own.long, (false, true) => its.long <= own.long, _ => true,
    };
  }

  String? _trouble;
  String? get trouble => _trouble ?? layers.map((one) => one.trouble).nonNulls.firstOrNull;

  /// Lays another file on top, or takes it away again.
  Future<void> add(ThingOf thing, {bool isAsked = true}) async {
    final known = layers.where((one) => one != main && one.thing.thing == thing).firstOrNull;
    if (known != null) {
      known.isOn = !known.isOn;
      _want();
      return tell();
    }
    try {
      final server = main.thing.server, about = await server.aboutThing(thing);
      if (isGone || about.shape != 'letters' || about.kind == 'fastq' || !isAsked && layers.any((one) => one.kind == about.kind)) return;
      final one = OneThing(server, thing, about), sum = await one.ask({'is': 'sum'}, knows: isAsked);
      if (isGone || sum['asks'] != null) return;
      final layer = Layer(one, sum, tell);
      final its = sequence == null ? null : await layer.find(sequence!.name);
      if (its == null || !isAsked && !_agrees(layer, its, sequence!)) {
        layer.dispose();
        if (isAsked) _trouble = '`${thing.name ?? thing.step}` has no ${sequence?.name ?? 'sequence like this'}';
        return tell();
      }
      if (isGone) return layer.dispose();
      layers.add(layer);
      await layer.goToName(sequence!.name);
      if (layer.isReads && about.bytes < _light) unawaited(layer.findDiffers());
      _want();
    } on Object catch (error) {
      if (isAsked) _trouble = wordsOf(error);
    }
    tell();
  }

  // What is picked.

  Picked? picks;
  @override
  String? get name => main.thing.thing.name;

  void pick(int at, {int? read, int? readTo, Mark? mark, Layer? from}) {
    picks = (name: sequence!.name, at: at, read: read, readTo: readTo, mark: mark, from: from);
    tell();
  }

  bool get isPickedSeen => picks != null && picks!.name == sequence?.name && picks!.at >= span.from.floor() && picks!.at < span.to;

  Future<void> goToPicked() async {
    final picked = picks;
    if (picked == null) return;
    await goTo(picked.name, picked.at, picked.mark?.to ?? picked.at + 1);
  }

  /// Shows a part of the sequence with this name. Gives whether there is one.
  Future<bool> goTo(String? name, int from, [int? to]) async {
    final next = name == null ? sequence : await main.find(name);
    if (next == null || from >= next.long || isGone) return false;
    await show(next, from: from, to: to);
    return true;
  }

  // Going on to the next one.

  /// What N goes to, in words, or nothing if there is nothing of it.
  String? get nextOf => layers.any((one) => one.isVariants && one.isOn && one.sequence != null) ? 'variant' : (reads?.differs?.isNotEmpty ?? false)
      ? 'difference' : _marks != null ? 'mark' : null;
  Layer? get _marks => layers.where((one) => one.isMarks && one.isOn && one.sequence != null).firstOrNull;

  Future<void> toNext(int by) async {
    final on = picks?.name == sequence?.name ? picks?.at : null, here = on ?? (by > 0 ? span.from.ceil() - 1 : span.to.floor());
    final layer = layerOf('vcf') ?? ((reads?.differs?.isNotEmpty ?? false) ? null : _marks);
    if (layer != null) {
      final said = await layer.ask({
        'is': 'next', 'of': layer.sequence!.of, 'from': by > 0 ? here + 1 : max(0, here), 'back': by < 0, 'kinds': ?layer.only?.toList(),
        'passed': ?layer.passed,
      });
      if (isGone) return;
      final hit = said['hit'] as Json?;
      if (hit == null) return say(by > 0 ? 'None after this' : 'None before this');
      final mark = Mark(hit);
      pick(mark.from, mark: mark, from: layer);
      _bring(mark.from, layer.isVariants ? mark.from + 1 : mark.to);
      return say(null);
    }
    final all = reads?.differs;
    if (all == null || all.isEmpty) return say('There is nothing to go on to');
    final next = by > 0 ? all.where((one) => one.at > here).firstOrNull : all.where((one) => one.at < here).lastOrNull;
    if (next == null) return say(by > 0 ? 'None after this' : 'None before this');
    pick(next.at);
    _bring(next.at, next.at + 1);
    say(null);
  }

  // The search.

  ({String words, Layer layer, int next})? _found;

  static final _isLetters = RegExp(r'^[ACGTUNacgtun\s]{3,}$'), _isProtein = RegExp(r'^[A-Za-z*]{2,}$');

  /// A place, the name of a sequence, letters, or a name in one of the files.
  @override
  Future<String?> searchFor(String typed, {required bool isBack}) async {
    if (placeIn(typed) case (:final name, :final from, :final to)) {
      if (await goTo(name, from, to)) {
        pick(from);
        return '';
      }
      if (name != null || !typed.contains(RegExp('[A-Za-z]'))) return 'There is no such place';
    }
    if (letters case final letters? when (letters.isProtein ? _isProtein : _isLetters).hasMatch(typed)) {
      final wanted = typed.replaceAll(RegExp(r'\s'), ''), here = picks != null && isPickedSeen ? picks!.at : isBack ? span.to.ceil() : span.from.floor() - 1;
      final got = await letters.ask({
        'is': 'find', 'letters': wanted, 'of': letters.sequence!.of, 'from': max(0, isBack ? here : here + 1), 'back': isBack,
      });
      if (got['asks'] != null) return Searching.tooMuch;
      final hit = got['hit'] as Json?;
      if (hit != null) {
        final name = hit['of'] == letters.sequence!.of ? sequence!.name : sequencesOf(letters.sum).where((one) => one.of == hit['of']).firstOrNull?.name;
        if (name == null || !await goTo(name, hit['from'])) return 'Found in a sequence that does not show here';
        pick(hit['from']);
        marked = (name: name, from: hit['from'], to: hit['to']);
        return hit['is_across'] ? 'Found on the opposite strand' : 'Found';
      }
      if (!letters.isProtein) return isBack ? 'Not before this' : 'Not after this';
    }
    final sequences = await main.ask({'is': 'names', 'words': typed}),
        exact = sequencesOf(sequences).where((one) => one.name.toLowerCase() == typed.toLowerCase()).firstOrNull;
    if (exact != null) {
      await show(exact);
      return '';
    }
    for (final layer in layers.where((one) => one.isOn && !one.isLetters)) {
      final from = _found?.words == typed && _found?.layer == layer ? _found!.next : 0;
      var got = await layer.ask({'is': 'find', 'words': typed, 'from': from});
      // After the last one comes the first one again.
      if (got['hit'] == null && got['asks'] == null && from > 0) got = await layer.ask({'is': 'find', 'words': typed, 'from': 0});
      if (got['asks'] != null) return Searching.tooMuch;
      final hit = got['hit'] as Json?;
      if (hit == null) continue;
      _found = (words: typed, layer: layer, next: hit['next']);
      if (!await goTo(hit['reference'], hit['from'], layer.isReads ? hit['from'] + 1 : hit['to'])) continue;
      layer.isReads ? pick(hit['from'], read: hit['at'], readTo: hit['to']) : pick(hit['from'], mark: Mark(hit), from: layer);
      return 'Enter goes to the next one';
    }
    final first = sequencesOf(sequences).firstOrNull;
    if (first == null) return null;
    await show(first);
    return sequences['many'] > 1 ? '${inGroups(sequences['many'])} sequences fit' : '';
  }

  /// What was found last, which the stage marks.
  ({String name, int from, int to})? marked;
  @override
  void forget() => marked = null;

  // What a lens has.

  @override
  String get words {
    final one = sequence;
    if (one == null) return 'no sequences';
    final many = main.isReads ? '${inGroups(one.many!)} reads' : main.isMarks ? '${inGroups(one.many!)} ${main.isVariants ? 'variants' : 'marks'}' : null;
    final isLongKnown = main.isLetters || one.json['is_long_known'] == true, what = main.isProtein ? 'letters of a protein' : 'letters';
    return [one.name, if (isLongKnown) '${inGroups(one.long)} $what', ?many].join(', ');
  }

  void step(String to) {
    final middle = isPickedSeen ? picks!.at + 0.5 : (span.from + span.to) / 2;
    final long = switch (to) { 'far' => span.all, 'middle' => min(span.all, max(_wide * 4, 200)), _ => _wide / (leastCell + 2) };
    span.show(middle - long / 2, middle + long / 2);
    tell();
  }

  @override
  List<Widget> tools(BuildContext context) => [
    ...searchTools(context, words: 'Find a place, letters or a name', hint: letters == null ? 'Place or name' : 'Place, letters, name'),
    ListenableBuilder(listenable: span, builder: (_, _) => OneOf<String>(
      words: 'How close', isLow: true, value: span.isAll ? 'far' : isNear ? 'near' : span.long <= Layer.mostReads ? 'middle' : 'between', onPick: step,
      all: [const ('far', 'All'), ('middle', reads != null ? 'Reads' : 'Closer'), const ('near', 'Letters')],
    )),
    zoomTools(span),
  ];

  @override
  Widget stage(BuildContext context) => GenomeView(this);
  @override
  Widget groups(BuildContext context) => GenomeGroups(this);
  @override
  Widget overview(BuildContext context) => GenomeOverview(this);
  @override
  Widget picked(BuildContext context) => GenomePicked(this);

  @override
  bool onKey(KeyEvent event) {
    switch (event.character) {
      case 'n': unawaited(toNext(1));
      case 'N': unawaited(toNext(-1));
      default: return Searching.onZoomKey(event, span);
    }
    return true;
  }

  @override
  void dispose() {
    for (final one in layers) {
      one.dispose();
    }
    span.dispose();
    down.dispose();
    super.dispose();
  }
}
