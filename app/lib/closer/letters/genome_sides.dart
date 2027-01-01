// Around one sequence: what is in the files on the left, all of the sequence below, and on the right
// what was picked.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../core/here.dart';
import '../../core/things.dart' show ThingOf;
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/words.dart' show percentWords;
import '../../parts/choice.dart';
import '../../parts/field.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import 'genome_lens.dart';
import 'genome_view.dart';
import 'ink.dart';
import 'layer.dart';
import 'told.dart';

class GenomeGroups extends StatefulWidget {
  const GenomeGroups(this.lens, {super.key});
  final GenomeLens lens;

  @override
  State<GenomeGroups> createState() => _GenomeGroupsState();
}

class _GenomeGroupsState extends State<GenomeGroups> {
  /// Only sequences with this in their name.
  String _words = '';

  /// More rows than that help nobody. The search finds the others.
  static const _most = 200;
  static const _kinds = {
    'letter': 'another letter', 'put_in': 'letters put in (insertion)', 'gone': 'letters gone (deletion)', 'other': 'something larger',
    'same': 'the same as the reference',
  };

  @override
  Widget build(BuildContext context) {
    final lens = widget.lens, main = lens.main, all = sequencesOf(main.sum),
        marks = lens.layers.where((one) => one.isMarks && one.isOn && one.sequence != null).toList();
    final trouble = [for (final one in lens.layers) ...[for (final said in one.sum['trouble'] as List? ?? const []) one == main ? '$said'
        : '${one.thing.called}: $said']];
    return sideOf(about: 'What is in it', [
      if (lens.trouble != null) Note(sentence(large(lens.trouble!))),
      for (final one in trouble) Note(sentence(large(one))),
      if (main.sum['many'] > 12) Padding(padding: const EdgeInsets.only(top: Gaps.xs), child: TextField(
        words: 'Show only sequences with this name', hint: '${inGroups(main.sum['many'])} sequences', value: _words, isSearch: true, isLow: true,
        width: double.infinity,
        onType: (words) => setState(() => _words = words.trim()),
      )) else SideTitle(all.length == 1 ? 'The sequence' : 'Sequences'),
      if (_words.isEmpty) ..._sequences(all, main.sum['many'])
      else Load<Json>(
        what: _words, load: (_, signal) => main.ask({'is': 'names', 'words': _words}, signal: signal),
        builder: (context, found, problem) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          if (problem != null) Note(sentence(large(problem))) else if (found != null && found['many'] == 0) const Note('No name has that in it.')
          else if (found != null) ..._sequences(sequencesOf(found), found['many']),
        ]),
      ),
      for (final layer in marks) ..._marks(layer),
      if (lens.reads case final reads?) ..._reads(reads),
      if (lens.others.isNotEmpty) ...[
        const SideTitle('Also show'),
        for (final (:thing, :bytes) in lens.others) Padding(padding: const EdgeInsets.symmetric(vertical: 2), child: Tick(
          _nameOf(thing), isWide: true, isOn: lens.layers.any((one) => one.isOn && one.thing.thing == thing), onTurn: (_) => unawaited(lens.add(thing)),
          child: Row(spacing: Gaps.s, children: [Expanded(child: _Calm(_nameOf(thing))), _Calm(sizeWords(bytes), isSoft: true)]),
        )),
      ],
      if (lens.letters case final letters?) ..._legend(context, letters),
    ]);
  }

  /// With its step, if that is another one.
  String _nameOf(ThingOf thing) => thing.name == null ? thing.step : thing.step == widget.lens.main.thing.thing.step ? thing.name! : '${thing.step}: ${thing.name}';

  List<Widget> _sequences(List<Sequence> all, int many) {
    final lens = widget.lens, longest = all.fold(1, (most, one) => max(most, lens.main.isLetters ? one.long : one.many!)),
        what = lens.main.isReads ? 'reads' : lens.main.isVariants ? 'variants' : 'marks';
    return [
      for (final one in all.take(_most)) SideRow(
        one.name, many: inGroups(one.long), isCode: true, isOn: lens.sequence?.of == one.of,
        share: lens.main.isLetters ? one.long / longest : one.many! / longest,
        said: lens.main.isLetters ? (one.about.isEmpty ? null : one.about) : '${inGroups(one.many!)} $what', onPress: () => unawaited(lens.show(one)),
      ),
      if (many > min(all.length, _most)) Note('${inGroups(many - min(all.length, _most))} more. The field above finds them.'),
    ];
  }

  List<Widget> _marks(Layer layer) {
    final sum = layer.sum, kinds = [for (final (i, one) in (sum['kinds'] as List).indexed) (at: i, name: one['name'] as String, many: one['many'] as int)];
    final wanted = [...kinds]..sort((a, b) => b.many.compareTo(a.many));
    void choose(void Function() change) {
      change();
      layer.again();
      widget.lens.sees(widget.lens.wide);
    }
    return [
      if (kinds.length > 1) ...[
        SideTitle(layer.isVariants ? 'Kinds of variants' : 'Kinds in ${layer.thing.called}'),
        for (final one in wanted.take(20)) SideRow(
          layer.isVariants ? _kinds[one.name] ?? one.name : one.name, many: inGroups(one.many), isOn: layer.only?.contains(one.at) ?? false,
          onPress: () => choose(() {
            final next = {...?layer.only};
            next.remove(one.at) || next.add(one.at);
            layer.only = next.isEmpty ? null : next;
          }),
        ),
        if (wanted.length > 20) Note('${inGroups(wanted.length - 20)} rarer kinds.'),
      ],
      if (layer.isVariants) ...[
        const SideTitle('Checks (FILTER)'),
        for (final (value, words, many) in [(true, 'passed all', sum['passed']), (false, 'did not pass', sum['failed'])]) SideRow(
          words, many: inGroups(many), isOn: layer.passed == value, onPress: () => choose(() => layer.passed = layer.passed == value ? null : value),
        ),
        if (sum['unchecked'] > 0) SideRow('not checked', many: inGroups(sum['unchecked']), onPress: null),
      ],
      if (layer.only != null || layer.passed != null) const Note('Only these show. Click again to see all.'),
    ];
  }

  List<Widget> _reads(Layer reads) {
    final counts = reads.sum['counts'] as Json, all = counts['reads'] as int, places = reads.differs?.length;
    String share(String name) => all == 0 ? '0' : percentWords((counts[name] as int) / all * 100);
    return [
      const SideTitle('Reads'),
      Facts([
        Facts.one('placed', '${inGroups(counts['laid'])}, ${share('laid')}'),
        if (counts['again'] > 0) Facts.one('duplicates', share('again')),
        if (counts['second_place'] > 0) Facts.one('at a second place', share('second_place')),
        if (counts['failed'] > 0) Facts.one('failed a check', share('failed')),
        if (places != null) Facts.one('differ at', '${inGroups(places)}${reads.hasMoreDiffers ? ' or more' : ''} ${places == 1 ? 'place' : 'places'}'),
      ]),
      if (counts['known'] == 0 && counts['laid'] > 0) const Note(
        'The file does not say where its reads differ from the reference (no MD tags). '
        'Close by, they are compared with the letters, if a file with them lies beside it.',
      ),
      if (reads.differsAsks case final asks?) MayRead(asks: asks, does: 'Find where they differ', onYes: () => unawaited(reads.findDiffers(knows: true))),
    ];
  }

  List<Widget> _legend(BuildContext context, Layer letters) {
    final colours = Look.of(context).colours, isProtein = letters.isProtein;
    final all = isProtein
        ? const [('L', 'avoids water', 'A C F I L M V W'), ('K', 'positive', 'H K R'), ('D', 'negative', 'D E'), ('S', 'likes water', 'G N P Q S T Y')]
        : [const ('A', 'A', ''), const ('C', 'C', ''), const ('G', 'G', ''), letters.sum['letters'] == 'rna' ? const ('U', 'U', '') : const ('T', 'T', ''),
            const ('N', 'N, not known', '')];
    return [
      const SideTitle('Colours of the letters'),
      Wrap(spacing: Gaps.m, runSpacing: Gaps.xs, children: [
        for (final (letter, words, members) in all) Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
          Container(width: 10, height: 10, decoration: BoxDecoration(
            color: colourOf(letter.codeUnitAt(0), colours, isProtein: isProtein), borderRadius: BorderRadius.circular(Shapes.roundBar),
            border: Border.all(color: colours.boxEdge, width: Shapes.line))),
          _Calm(members.isEmpty ? words : '$words: $members'),
        ]),
      ]),
    ];
  }
}

class _Calm extends StatelessWidget {
  const _Calm(this.words, {this.isSoft = false});
  final String words;
  final bool isSoft;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Text(words, maxLines: 1, overflow: TextOverflow.ellipsis,
        style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: isSoft ? look.colours.soft : null));
  }
}

/// All of the sequence: how many reads, its G and C, or its genes, with orange where something differs.
class GenomeOverview extends StatelessWidget {
  const GenomeOverview(this.lens, {super.key});
  final GenomeLens lens;

  String get _seen {
    final span = lens.span;
    final place = placeWords(lens.sequence!.name, span.from.floor(), span.to.ceil());
    return 'You see $place, ${roughly(span.long.round())} of ${roughly(span.all.round())} letters';
  }

  @override
  Widget build(BuildContext context) {
    if (lens.sequence == null) return const SizedBox();
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    final reads = lens.reads?.sequence?.many == 0 ? null : lens.reads, variants = lens.layerOf('vcf'), letters = lens.letters,
        below = reads ?? letters ?? lens.layers.where((one) => one.isMarks).firstOrNull;
    final what = reads != null ? 'how often each place was read' : letters != null ? (letters.isProtein ? '' : 'share of G and C') : variants != null
        ? 'variants' : 'marks';
    final orange = variants != null && variants != below ? 'orange: variants' : (reads?.differs?.isNotEmpty ?? false) ? 'orange: where reads differ' : '';
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        Row(children: [
          Expanded(child: ListenableBuilder(listenable: lens.span, builder: (_, _) => Text(_seen, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft))),
          Text([what, orange].where((one) => one.isNotEmpty).join('; '), style: soft),
        ]),
        Expanded(child: Ribbon(
          span: lens.span, about: 'All of the sequence', said: (_) => _seen, repaint: lens,
          paint: (canvas, size, look) => _paint(canvas, size, look, below, variants, reads),
        )),
      ]),
    );
  }

  void _paint(Canvas canvas, Size size, Look look, Layer? below, Layer? variants, Layer? reads) {
    final all = lens.span.all, cells = Cells(canvas), isMarked = variants != null && variants != below || (reads?.differs?.isNotEmpty ?? false);
    final box = Rect.fromLTRB(0, 1, size.width, size.height - (isMarked ? 11 : 1)), whole = below?.whole;
    if (whole != null) {
      if (whole.depth != null || whole.high != null && below!.isReads) {
        paintDepth(cells, box, whole, 0, all, highestOf(whole, 0, all), look, isCalm: true);
      } else if (whole.counts != null) {
        paintCounts(cells, box, whole, 0, all, whole.most, look, isOrange: below!.isVariants);
      } else if (whole.marks != null) {
        // Many of them would lie on each other, so it counts them.
        final counts = List.filled(max(1, size.width ~/ 3), 0), failed = List.filled(counts.length, 0);
        for (final one in whole.marks!) {
          final at = (one.from / all * counts.length).floor().clamp(0, counts.length - 1);
          if (one.isPart) continue;
          counts[at]++;
          if (one.passed == false) failed[at]++;
        }
        final piece = Piece({'from': 0, 'to': all.round(), 'places': counts.length, 'counts': counts, 'failed': failed});
        paintCounts(cells, box, piece, 0, all, counts.fold(1, max).toDouble(), look, isOrange: below!.isVariants);
      } else if (!below!.isProtein && (whole.letters != null || whole.share != null)) {
        paintShare(canvas, cells, box, whole, 0, all, look, null);
      } else if (whole.letters != null) {
        final ink = Ink(look, isProtein: true), each = size.width / all;
        for (var i = 0; i < whole.letters!.length; i++) {
          cells.add(i * each, box.top, (i + 1) * each, box.bottom, ink.cellOf(whole.letters!.codeUnitAt(i)));
        }
      }
    }
    double x(num place) => place / all * size.width;
    if (isMarked) {
      final piece = variants?.whole;
      paintTicks(cells, Offset.zero & size, variants == null ? [for (final one in reads!.differs!) x(one.at)] : [
        for (final one in piece?.marks ?? const <Mark>[]) x(one.from),
        for (final (i, many) in (piece?.counts ?? const <double>[]).indexed) if (many > 0) x(piece!.startOf(i)),
      ], look, high: 9);
    }
    cells.paint();
    if (lens.picks case final picked? when picked.name == lens.sequence?.name) {
      canvas.drawRect(Rect.fromLTWH(picked.at / all * size.width - 1, 0, 2, size.height), Paint()..color = look.colours.main);
    }
  }
}

class GenomePicked extends StatelessWidget {
  const GenomePicked(this.lens, {super.key});
  final GenomeLens lens;

  @override
  Widget build(BuildContext context) {
    final picked = lens.picks, look = Look.of(context), next = lens.nextOf;
    final onward = next == null ? null : Wrap(spacing: Gaps.s, runSpacing: Gaps.s, children: [
      Button('$next before'.replaceFirstMapped(RegExp('^.'), (one) => one[0]!.toUpperCase()), isLow: true, hint: 'Shift and N',
          onPress: () => unawaited(lens.toNext(-1))),
      Button('Next $next', isLow: true, hint: 'N', onPress: () => unawaited(lens.toNext(1))),
    ]);
    if (picked == null) {
      return sideOf(about: 'Picked', [
        Note(lens.reads != null ? 'Click a place to see what the reads say there, or a read or a gene to see all about it.'
            : 'Click a place or a mark to see all about it.'), ?onward,
      ]);
    }
    final Picked(:name, :at, :read, :mark, :from) = picked;
    final isHere = name == lens.sequence?.name, reads = isHere ? lens.reads : null;
    final letter = !isHere ? null : lens.letters?.now?.letterAt(at) ?? reads?.now?.letterAt(at);
    final title = read != null ? 'A read' : mark == null ? placeWords(name, at) : mark.was != null ? '${mark.was} → ${mark.now}'
        : mark.name ?? mark.id ?? placeWords(name, at);
    return sideOf(about: 'Picked: $title', [
      Padding(
        padding: const EdgeInsets.only(bottom: Gaps.s),
        child: Text(title, maxLines: 3, overflow: TextOverflow.ellipsis,
            style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong, isCode: read == null)),
      ),
      if (!lens.isPickedSeen) Padding(padding: const EdgeInsets.only(bottom: Gaps.s),
          child: Wrap(spacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
        Text('It does not show now.', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft)),
        Button('Go there', isLow: true, onPress: () => unawaited(lens.goToPicked())),
      ])),
      if (mark != null && from != null) _MarkFacts(mark, from, name),
      if (read != null && reads != null) _ReadFacts(read, reads, lens),
      if ((mark != null || read != null) && (letter != null || reads != null)) SideTitle('At ${placeWords(name, at)}'),
      if (letter != null) Facts([Facts.one('reference', letter)]),
      if (reads != null) _PlaceFacts(at, reads, letter)
      else if (letter != null && mark == null && !(lens.letters?.isProtein ?? true)) _Around(at, lens.letters!),
      const SizedBox(height: Gaps.m),
      ?onward,
    ]);
  }
}

/// Somebody can search for a few letters in another program.
class _Around extends StatelessWidget {
  const _Around(this.at, this.letters);
  final int at;
  final Layer letters;

  @override
  Widget build(BuildContext context) {
    final piece = letters.now, all = piece?.letters;
    if (piece == null || all == null) return const SizedBox();
    final from = max(0, at - piece.from - 10), some = all.substring(from, min(all.length, at - piece.from + 11));
    return Facts([Facts.one('around it', some), Facts.one('the opposite strand, in its own direction', acrossOf(some))]);
  }
}

class _MarkFacts extends StatelessWidget {
  const _MarkFacts(this.mark, this.layer, this.name);
  final Mark mark;
  final Layer layer;
  final String name;

  @override
  Widget build(BuildContext context) => Load<Json>(
    what: (layer, mark.at), load: (_, signal) => layer.ask({'is': 'one', 'at': mark.at}, signal: signal),
    builder: (context, row, problem) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      Facts([
        Facts.one('place', placeWords(name, mark.from, mark.to)),
        if (mark.to - mark.from > 1) Facts.one('length', '${inGroups(mark.to - mark.from)} letters'),
        if (layer.kinds.elementAtOrNull(mark.kind) case final kind? when layer.kinds.length > 1) Facts.one('kind', _GenomeGroupsState._kinds[kind] ?? kind),
        if (mark.strand case final strand? when strand != '.') Facts.one('strand',
            strand == '-' ? 'opposite (-)' : strand == '+' ? 'as written (+)' : 'not known'),
        if (layer.isVariants) Facts.one('checks', switch (mark.passed) { true => 'passed all', false => '✕ did not pass: ${mark.json['filter'] ?? ''}',
            null => 'not checked' }, mark.passed == false ? 'heavy' : null),
      ]),
      if (problem != null) Note(sentence(large(problem))),
      if (row != null) ...[
        SideTitle('Its line in ${layer.thing.called}'),
        Facts([for (final one in row['values'] as List) Facts.one('${(one as List)[0]}', '${one[1]}')]),
        if ((row['samples'] as List).isNotEmpty) ...[
          const SideTitle('Samples (genotype)'),
          Facts([for (final one in row['samples'] as List) Facts.one('${(one as List)[0]}', _genotype('${one[1]}'))]),
          if (row['many_samples'] > (row['samples'] as List).length) Note('${inGroups(row['many_samples'] - (row['samples'] as List).length)} more samples.'),
        ],
      ],
    ]),
  );

  static String _genotype(String said) {
    final both = said.split(RegExp(r'[/|]')), has = both.where((one) => one != '0' && one != '.').length;
    return both.contains('.') ? '$said, not known' : has == 0 ? '$said, does not have it' : both.length == 1 ? '$said, has it' : has == both.length
        ? '$said, on all copies' : '$said, on $has of ${both.length} copies';
  }
}

class _ReadFacts extends StatelessWidget {
  const _ReadFacts(this.read, this.layer, this.lens);
  final int read;
  final Layer layer;
  final GenomeLens lens;
  static const _marks = {'second_place': 'another place for this read counts', 'failed': 'failed the machine’s check',
      'again': 'a copy of another read (duplicate)', 'rest': 'the rest of a read that lies somewhere else'};

  @override
  Widget build(BuildContext context) => Load<Json>(
    what: (layer, read), load: (_, signal) => layer.ask({'is': 'read', 'at': read}, signal: signal),
    builder: (context, one, problem) {
      if (one == null) return problem == null ? const SizedBox() : Note(sentence(large(problem)));
      final pair = one['pair'] as Json?, name = one['reference'] as String?, from = one['from'] as int?;
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        Facts([
          Facts.one('name', one['name']),
          if (name != null && from != null) Facts.one('place', placeWords(name, from, one['to'])),
          Facts.one('strand', one['back'] ? 'opposite (-)' : 'as written (+)'),
          Facts.one('sure it belongs here (MAPQ)', sureOfPlace(one['sure']), one['sure'] < 10 ? 'heavy' : null),
          if (one['doubt'] case final num doubt) Facts.one('letters likely wrong',
              '${doubt < 0.1 ? 'under 0.1' : doubt.toStringAsFixed(1)} of ${inGroups(one['long'])}')
          else Facts.one('length', '${inGroups(one['long'])} letters'),
          Facts.one('differs from the reference', one['differs'] == null ? 'not known' : one['differs'] == 0 ? 'nowhere'
              : 'at ${inGroups(one['differs'])} ${one['differs'] == 1 ? 'place' : 'places'}'),
          Facts.one('how it lies (CIGAR)', one['cigar']),
          for (final mark in one['marks'] as List) Facts.one('does not count', _marks[mark] ?? '$mark'),
        ]),
        if (pair != null) Padding(padding: const EdgeInsets.only(top: Gaps.xs), child: Align(alignment: Alignment.centerLeft, child: Button(
          'Its pair at ${placeWords(pair['reference'], pair['at'])}', isLow: true, onPress: () => unawaited(lens.goTo(pair['reference'], pair['at'])),
        ))),
        if ((one['tags'] as List).isNotEmpty) ...[
          const SideTitle('Tags'),
          Facts([for (final tag in one['tags'] as List) Facts.one('${(tag as List)[0]}', '${tag[1]}')]),
        ],
      ]);
    },
  );
}

/// What the reads say at one place.
class _PlaceFacts extends StatelessWidget {
  const _PlaceFacts(this.at, this.layer, this.letter);
  final int at;
  final Layer layer;
  final String? letter;

  @override
  Widget build(BuildContext context) => Load<Json>(
    what: (layer, layer.sequence?.of, at), load: (_, signal) => layer.ask({'is': 'place', 'of': layer.sequence!.of, 'at': at}, signal: signal),
    builder: (context, said, problem) {
      if (said?['asks'] != null) return const Note('There are too many reads here to count all of them.');
      if (said == null || said['at'] != at) return problem == null ? const SizedBox() : Note(sentence(large(problem)));
      final all = said['reads'] as int, says = (said['says'] as List).cast<Json>(), was = (letter ?? said['reference'] as String?)?.toUpperCase();
      String many(num count) => '${inGroups(count.toInt())} ${count == 1 ? 'read' : 'reads'}';
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        if (letter == null && was != null) Facts([Facts.one('reference', was)]),
        Padding(padding: const EdgeInsets.symmetric(vertical: 2), child: Text(
          all == 0 ? 'No read lies here.' : '${inGroups(all)} ${all == 1 ? 'read says' : 'reads say'}',
          style: Look.of(context).words(size: Fonts.calm, line: Fonts.line))),
        for (final one in says) SideRow(
          one['letter'] == '-' ? 'no letter here' : was == null ? one['letter'] : one['letter'] == was ? '${one['letter']}, as the reference'
              : '${one['letter']}, differs',
          many: '${inGroups(one['many'])}, ${percentWords(one['many'] / all * 100)}', share: one['many'] / all,
          wrong: was != null && one['letter'] != was ? 1 : 0,
          said: [
            '${inGroups(one['many'] - one['back'])} on this strand, ${inGroups(one['back'])} on the opposite',
            if (one['sure'] case final num sure) sure >= 30 ? 'sure' : sure >= 20 ? 'less sure' : 'not sure',
          ].join(', '), onPress: null,
        ),
        if (all > 1 && says.every((one) => one['letter'] != was) && was != null) const Note('No read has the letter of the reference.'),
        Facts([
          if (said['put_in'] > 0) Facts.one('put in before it', many(said['put_in'])),
          if (said['skipped'] > 0) Facts.one('skip this place', many(said['skipped'])),
          if (said['not_counted'] > 0) Facts.one('not counted', '${many(said['not_counted'])}: copies, or failed'),
        ]),
      ]);
    },
  );
}
