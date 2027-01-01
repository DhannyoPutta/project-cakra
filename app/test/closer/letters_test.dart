// DNA, RNA and proteins on the stage, with what lies on them. The core is made up.

import 'dart:async';

import 'package:cakrawala_app/closer/lens.dart';
import 'package:cakrawala_app/closer/lenses.dart';
import 'package:cakrawala_app/closer/letters/along.dart';
import 'package:cakrawala_app/closer/letters/genome_lens.dart';
import 'package:cakrawala_app/closer/letters/genome_view.dart';
import 'package:cakrawala_app/closer/letters/ink.dart';
import 'package:cakrawala_app/closer/letters/letters_lens.dart';
import 'package:cakrawala_app/closer/letters/reads_lens.dart';
import 'package:cakrawala_app/closer/letters/rows_lens.dart';
import 'package:cakrawala_app/closer/letters/told.dart';
import 'package:cakrawala_app/closer/wall/wall_view.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/core/things.dart';
import 'package:cakrawala_app/look/mixing.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/hint.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../core_with_answers.dart' show MadeUp;
import '../see.dart';
import '../whole.dart';
import 'closer_test.dart' show withPhotos;
import 'letters_made.dart' as made;

/// A lens with its four places around it, as the board has them.
class Around {
  Around(this.tester, this.name, {this.files = made.names, this.beside = const [], this.refuse, FutureOr<Object?> Function(Json? ask)? instead}) {
    core = MadeUp((path, body) async {
      if (path.contains('/things')) return {'names': files, 'bytes': List.filled(files.length, 5000), 'left_out': 0, 'is_alone': false};
      if (path.contains('/beside')) return [for (final one in beside) {'step': one, 'result': null, 'name': null, 'kind': one.split('.').last, 'bytes': 5000}];
      final ask = (body as Json?)?['ask'] as Json?;
      if (body != null) asked.add(body);
      final step = Uri.parse(path).pathSegments.reversed.elementAt(1), own = step != 'a' ? step : body == null ? Uri.parse(path).queryParameters['name'] : body['name'];
      return await instead?.call(body) ?? made.answer('$own', ask);
    });
    final ThingOf thing = (step: 'a', result: null, name: name, readAs: null);
    lens = lensOf(OneThing(core.server, thing, About(made.answer(name, null))));
  }

  final WidgetTester tester;
  final String name;
  final List<String> files, beside;
  final String? refuse;
  late final MadeUp core;
  late final Lens lens;
  final asked = <Json>[];
  List<Json> get asks => [for (final one in asked) one['ask'] as Json];

  Future<void> open({Size size = const Size(1200, 800), String theme = 'dark'}) async {
    await show(tester, Here(server: core.server, child: ListenableBuilder(listenable: lens, builder: (context, _) => Row(children: [
      SizedBox(width: 230, child: lens.groups(context)),
      Expanded(child: Column(children: [
        Wrap(spacing: 8, children: [Text(lens.words), ...lens.tools(context)]), Expanded(child: lens.stage(context)),
        SizedBox(height: 110, child: lens.overview(context)),
      ])),
      SizedBox(width: 280, child: lens.picked(context)),
    ]))), size: size, theme: theme);
    await settle(tester);
  }

  Lens get inner => (lens as LettersLens).inner!;
  GenomeLens get genome => inner as GenomeLens;

  Future<void> close() async {
    await tester.pumpWidget(const SizedBox());
    lens.dispose();
    await tester.pump(const Duration(seconds: 1));
  }

  Future<void> find(String words) async {
    await tester.enterText(finds.editable, words);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
  }

  Future<void> key(String letter) async {
    lens.onKey(KeyDownEvent(physicalKey: PhysicalKeyboardKey.keyN, logicalKey: LogicalKeyboardKey.keyN, character: letter, timeStamp: Duration.zero));
    await settle(tester);
  }
}

abstract final class finds {
  static Finder get editable => find.byType(EditableText).last;
}

void main() {
  test('places count from 1 for a person and from 0 inside', () {
    expect(placeIn('chr2:1,200-1,300'), (name: 'chr2', from: 1199, to: 1300));
    expect(placeIn('chr2:1200'), (name: 'chr2', from: 1199, to: null));
    expect(placeIn('1.200 – 1.300'), (name: null, from: 1199, to: 1300));
    expect(placeIn('HLA:x:5..9'), (name: 'HLA:x', from: 4, to: 9));
    for (final wrong in ['chr2', 'GATTACA', '0', 'chr2:9-3', 'chr2:']) {
      expect(placeIn(wrong), isNull, reason: wrong);
    }
    expect(placeWords('chr2', 1199, 1300), 'chr2:1,200-1,300');
    expect(placeWords('chr2', 1199, 1200), 'chr2:1,200');
  });

  test('letters across are the opposite ones, read from the other end', () {
    expect(acrossOf('GATTACA'), 'TGTAATC');
    expect(acrossOf('acgun'), 'nacgt');
    expect([for (final one in ['ATG', 'TAA', 'GGC', 'UGG', 'ANG']) proteinOf(one.codeUnitAt(0), one.codeUnitAt(1), one.codeUnitAt(2))].join(), 'M*GW?');
  });

  test('the parts of a gene stand on its line, and a gene with one way to read it has one name', () {
    final lines = linesOf([for (final one in made.genes) Mark({...one})], ['gene', 'mRNA', 'exon']);
    expect([for (final one in lines) (one.name, one.from, one.to, one.blocks.length)], [('MADE1', 1000, 1500, 2)]);
  });

  test('doubt is said in words that do not promise more than is known', () {
    expect([for (final doubt in [0.0, 0.001, 0.0101, 0.5, 1.0]) doubtWords(doubt)],
        ['none is wrong', '1 in 1,000', '1 in 99', 'as good as unknown', 'as good as unknown']);
    expect(sureOfPlace(0), contains('somewhere else'));
    expect(sureOfPlace(255), 'not known');
  });

  testWidgets('each letter can be read on its colour, and none of them is orange', (tester) async {
    for (final theme in ['dark', 'light']) {
      late Look look;
      await show(tester, Builder(builder: (context) {
        look = Look.of(context);
        return const SizedBox();
      }), theme: theme);
      for (final isProtein in [false, true]) {
        final ink = Ink(look, isProtein: isProtein);
        for (var letter = 65; letter < 91; letter++) {
          expect(colourOf(letter, look.colours, isProtein: isProtein), isNot(look.colours.seriesOrange));
          for (var step = 0; step < Ink.steps; step++) {
            expect(contrast(Color(ink.cellOf(letter, step)), Color(ink.onCell(letter, step))), greaterThanOrEqualTo(4.5),
                reason: '$theme $step ${String.fromCharCode(letter)}');
          }
        }
        for (final (cell, on) in [(ink.differs, ink.onDiffers), (ink.weakDiffers, ink.onWeakDiffers), (ink.same, ink.onSame), (ink.weakSame, ink.onWeakSame)]) {
          expect(contrast(Color(cell), Color(on)), greaterThanOrEqualTo(4.5), reason: theme);
        }
      }
    }
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('reads show with the letters, genes and variants of the same result ($theme)', (tester) async {
      final around = Around(tester, 'reads.sam');
      await around.open(theme: theme);
      await see(tester, 'letters-far-$theme');
      final words = allWords(tester);
      for (final said in ['chr1, 40,000 letters', 'Sequences', 'did not pass', 'letters gone (deletion)', 'genome.fa', 'You see chr1:1-40,000',
          '1 line in it cannot be understood']) {
        expect(words, contains(said));
      }
      expect(around.genome.layers.map((one) => one.kind).toSet(), {'sam', 'fasta', 'gff', 'vcf'});
      await around.find('chr1:1,201');
      expect(around.genome.picks!.at, made.changed, reason: 'people count from 1');
      expect(around.genome.isNear, true);
      await see(tester, 'letters-near-$theme');
      final near = allWords(tester);
      expect(near, contains('chr1:1,201'));
      expect(near, contains('${made.other(made.changed)}, differs'));
      expect(near, contains('${made.letters[made.changed]}, as the reference'));
      await around.close();
    });
  }

  testWidgets('a click picks a read, and it stays picked when it does not show any more', (tester) async {
    final around = Around(tester, 'reads.sam', files: const ['reads.sam']);
    await around.open();
    await around.genome.goTo('chr1', 2000, 2060);
    await settle(tester);
    final stage = tester.getRect(find.byType(Along));
    await tester.tapAt(stage.topLeft + const Offset(300, 180), kind: PointerDeviceKind.mouse);
    await settle(tester);
    final picked = around.genome.picks!;
    expect(picked.read, isNotNull);
    expect(allWords(tester), contains(picked.read! % 400 == 0 ? 'as written (+)' : 'opposite (-)'));
    expect(allWords(tester), contains('CIGAR'));
    expect(allWords(tester), isNot(contains('It does not show now')));
    await around.genome.goTo('chr1', 9000, 9060);
    await settle(tester);
    expect(around.genome.picks, picked);
    expect(allWords(tester), contains('It does not show now'));
    await tester.hitWords('Go there');
    expect(around.genome.isPickedSeen, true);
    await around.close();
  });

  testWidgets('where too many reads lie, those that show are all there', (tester) async {
    made.mostReads = 2000;
    addTearDown(() => made.mostReads = 6000);
    final around = Around(tester, 'reads.sam', files: const ['reads.sam']);
    await around.open();
    await around.genome.goTo('chr1', 10000, 15000);
    await settle(tester);
    final now = around.genome.main.now!;
    expect((now.hidden, now.from <= 10000, now.to >= 15000), (0, true, true));
    await around.close();
  });

  testWidgets('where far too many reads lie, they are only counted, and it is not asked again and again', (tester) async {
    final around = Around(tester, 'reads.sam', files: const ['reads.sam'], instead: (body) {
      final ask = body?['ask'] as Json?;
      if (ask?['is'] != 'span' || ask!['to'] - ask['from'] > 20000) return null;
      return {...made.answer('reads.sam', ask), 'is_part': true, 'reads': const <Object>[], 'rows': 0, 'differs': const <Object>[], 'reference': null};
    });
    await around.open();
    await around.genome.goTo('chr1', 10000, 10100);
    await settle(tester);
    final asked = around.asks.length;
    await around.genome.goTo('chr1', 10001, 10101);
    await settle(tester);
    expect((around.genome.main.now!.isPart, around.genome.main.trouble, around.asks.length - asked), (true, null, 0));
    await around.genome.goTo('chr1', 10040, 10060);
    await settle(tester);
    expect(around.genome.main.now!.long, lessThanOrEqualTo(60));
    await around.close();
  });

  testWidgets('N goes to the next variant, or to the next difference if there are none', (tester) async {
    var around = Around(tester, 'calls.vcf');
    await around.open();
    await around.key('n');
    expect((around.genome.picks!.at, around.genome.picks!.mark!.name), (made.changed, 'rs7'));
    await around.key('n');
    expect(around.genome.picks!.at, 5000);
    expect(allWords(tester), contains('did not pass: q10'));
    expect(allWords(tester), contains('0/1, on 1 of 2 copies'));
    await around.key('n');
    expect(allWords(tester), contains('None after this'));
    await around.key('N');
    expect(around.genome.picks!.at, made.changed);
    await around.close();
    around = Around(tester, 'reads.sam', files: const ['reads.sam']);
    await around.open();
    expect(around.genome.nextOf, 'difference');
    await around.key('n');
    expect(around.genome.picks!.at, made.changed);
    await around.close();
  });

  testWidgets('only variants that passed show after a click on them', (tester) async {
    final around = Around(tester, 'calls.vcf', files: const ['calls.vcf']);
    await around.open();
    await tester.hitWords('passed all');
    expect(around.asks.last['passed'], true);
    expect(around.genome.main.now!.marks!.length, 1);
    expect(allWords(tester), contains('Only these show'));
    await tester.hitWords('passed all');
    await tester.hitWords('letters gone (deletion)');
    expect(around.asks.last['passed'], isNull);
    expect(around.asks.last['kinds'], [1]);
    await around.close();
  });

  testWidgets('the search finds letters and names, and says when there is nothing', (tester) async {
    final around = Around(tester, 'genome.fa');
    await around.open();
    final sought = made.letters.substring(30000, 30012);
    await around.find(sought);
    expect(around.genome.picks!.at, made.letters.indexOf(sought));
    expect(around.genome.isPickedSeen, true);
    await around.find('rs7');
    expect(around.genome.picks!.mark!.name, 'rs7');
    await around.find('chrM');
    expect(around.genome.sequence!.name, 'chrM');
    await around.find('no such thing');
    expect(allWords(tester), contains('Nothing found'));
    await around.close();
  });

  testWidgets('the wheel goes closer and keeps what is under the pointer, and the keys move', (tester) async {
    final around = Around(tester, 'genome.fa', files: const ['genome.fa']), span = (await (around.open().then((_) => around))).genome.span;
    final stage = tester.getRect(find.byType(Along)), at = stage.topLeft + Offset(stage.width * 0.25, 60);
    final before = span.from + span.long * 0.25;
    await tester.sendEventToBinding(PointerScrollEvent(position: at, scrollDelta: const Offset(0, -400)));
    await settle(tester);
    expect(span.long, closeTo(made.long / 2.718, 100));
    expect(span.from + span.long * 0.25, closeTo(before, 1));
    final from = span.from;
    await tester.keyOf(LogicalKeyboardKey.arrowRight);
    expect(span.from, greaterThan(from));
    await tester.keyOf(LogicalKeyboardKey.home);
    expect(span.from, 0);
    await tester.keyOf(LogicalKeyboardKey.end);
    expect(span.to, made.long);
    await around.key('0');
    expect(span.isAll, true);
    await tester.hitWords('Letters');
    expect(around.genome.isNear, true);
    expect(around.genome.letters!.now!.letters, isNotNull);
    await around.close();
  });

  testWidgets('rows below each other say where they differ', (tester) async {
    final around = Around(tester, 'rows.fa');
    await around.open();
    final lens = around.inner as RowsLens;
    expect(allWords(tester), contains('4 sequences below each other, 69 columns'));
    await around.key('n');
    expect(lens.picks!.at, 20);
    expect(allWords(tester), contains('3, 75%'));
    await around.key('n');
    expect(lens.picks!.at, 40);
    expect(allWords(tester), contains('no letter (gap)'));
    await around.find('shark');
    expect(lens.picks!.row, 3);
    await tester.hitWords('Each letter');
    expect(lens.isByLetter, true);
    await see(tester, 'letters-rows');
    await tester.hitWords('One by one');
    expect(around.inner, isA<GenomeLens>());
    await around.close();
  });

  testWidgets('reads of a machine show in their order, or those first of which it was not sure', (tester) async {
    final around = Around(tester, 'raw.fastq');
    await around.open();
    final lens = around.inner as ReadsLens;
    await see(tester, 'letters-reads');
    for (final said in ['5,000 reads, up to 90 letters each', '1 in 100 letters', 'You see reads 1 to', 'sure, 30 and more']) {
      expect(allWords(tester), contains(said));
    }
    await tester.keyOf(LogicalKeyboardKey.end);
    expect(lens.rows.to, closeTo(5000, 1));
    expect(lens.readIn(4999)!.number, 4999);
    await tester.hitWords('Least sure first');
    expect((lens.rows.all, lens.rows.from), (400, 0));
    expect(lens.readIn(2)!.number, 22);
    await around.find('made:1234');
    expect((lens.picks!.read.number, lens.isUnsure, lens.isPickedSeen), (1234, false, true));
    await around.find('77');
    expect(lens.picks!.read.number, 76, reason: 'people count from 1');
    await around.close();
  });

  testWidgets('a large file asks before all of it is read, and a broken one says why', (tester) async {
    var around = Around(tester, 'genome.fa', files: const ['genome.fa'],
        instead: (body) => body?['knows'] == false ? {'asks': {'words': '3 GB', 'grade': 'medium', 'work': 'about 10 s'}} : null);
    await around.open();
    expect(allWords(tester), contains('That reads all of it: 3 GB'));
    expect((around.lens as LettersLens).inner, isNull);
    await tester.hitWords('Read it');
    expect(around.genome.sequence!.name, 'chr1');
    await around.close();
    around = Around(tester, 'genome.fa', instead: (body) => body == null ? null : throw const Refusal('broken', '`genome.fa` ends in the middle'));
    await around.open();
    expect(allWords(tester), contains('`genome.fa` ends in the middle.'));
    await around.close();
  });

  testWidgets('genes and reads of other steps lie on a genome', (tester) async {
    final around = Around(tester, 'genome.fa', files: const ['genome.fa'], beside: const ['genes.gff', 'reads.sam', 'other.sam']);
    await around.open();
    expect([for (final one in around.genome.layers) one.thing.called], ['genome.fa', 'genes.gff', 'reads.sam']);
    expect(allWords(tester), contains('Also show'));
    expect(around.genome.others.map((one) => one.thing.step), ['genes.gff', 'reads.sam', 'other.sam']);
    await around.close();
  });

  testWidgets('a name that is cut shows whole under the pointer, and one that fits does not', (tester) async {
    const long = 'reads_of_the_second_generation_SRR2584866.sam';
    final around = Around(tester, 'genome.fa', files: const ['genome.fa'], beside: const [long, 'other.sam']);
    await around.open();
    expect(allWords(tester), contains('Also show'));
    Finder hint(String words) => find.byWidgetPredicate((one) => one is Hint && one.words == words);
    expect(hint(long), findsOneWidget);
    expect(hint('other.sam'), findsNothing);
    await around.close();
  });

  testWidgets('a chromosome of another animal does not lie on this one by itself', (tester) async {
    final around = Around(tester, 'genome.fa', files: const ['genome.fa'], beside: const ['reads.sam'], instead: (body) {
      final said = body == null || (body['ask'] as Json)['is'] != 'sum' || body['name'] == 'genome.fa' ? null : made.answer('reads.sam', body['ask']);
      return said == null ? null : {...said, 'sequences': [for (final one in said['sequences'] as List) {...(one as Json), 'long': (one['long'] as int) + 1}]};
    });
    await around.open();
    expect(around.genome.layers, hasLength(1));
    await around.genome.add(around.genome.others.single.thing);
    await settle(tester);
    expect(around.genome.layers, hasLength(2));
    await around.close();
  });

  testWidgets('the whole board shows a folder with a genome', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, body) => switch (path.split('/').last) {
      'things' => {'names': made.names, 'bytes': [1, 2, 3, 4], 'left_out': 0, 'is_alone': false},
      'told' || 'beside' => const <Object>[],
      'thing' => made.answer(body == null ? Uri.parse(board.core.looked.last).queryParameters['name']! : (body as Json)['name'], (body as Json?)?['ask']),
      _ => null,
    };
    await board.open(withPhotos());
    await tester.clickCard('sales');
    await tester.hitWords('Look closer');
    final wall = tester.widget<WallView>(find.byType(WallView)).lens..pickPlace(3);
    wall.openPicked();
    await settle(tester);
    await settle(tester);
    expect(find.byType(GenomeView), findsOne);
    expect(allWords(tester), contains('You see chr1:1-40,000'));
    await board.close();
  });

  testWidgets('a large window full of letters is painted in a few milliseconds', (tester) async {
    Future<void> measure(String file, String what, Future<void> Function(Around around) go, void Function(Around around, int i) move) async {
      final around = Around(tester, file);
      await around.open(size: const Size(2560, 1440));
      await go(around);
      await settle(tester);
      for (var i = 0; i < 10; i++) {
        move(around, i);
        await tester.pump(const Duration(milliseconds: 16));
      }
      final watch = Stopwatch()..start();
      for (var i = 0; i < 60; i++) {
        move(around, i);
        await tester.pump(const Duration(milliseconds: 16));
      }
      final each = watch.elapsedMicroseconds / 60000;
      debugPrint('$what: ${each.toStringAsFixed(2)} ms for a frame');
      // The aim is 4 ms. A computer that is busy takes longer.
      expect(each, lessThan(40), reason: what);
      await around.close();
    }

    void along(Around around, int i) => around.genome.span.move(i.isEven ? 3 : -2);
    await measure('reads.sam', 'reads with letters', (around) => around.genome.goTo('chr1', 1100, 1320), along);
    await measure('reads.sam', 'reads without letters', (around) => around.genome.goTo('chr1', 1000, 15000), along);
    await measure('reads.sam', 'all of a sequence', (around) async {}, (around, i) => around.genome.span.zoom(i.isEven ? 1.02 : 1 / 1.02));
    await measure('raw.fastq', 'reads of a machine', (around) async {}, (around, i) => (around.inner as ReadsLens).down.move(5));
  });
}
