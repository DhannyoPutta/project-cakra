// A made-up core with a made-up genome: letters, reads on them, genes, variants, rows and reads of a
// machine. It answers as the real one does, where places count from 0.

import 'dart:math';

import 'package:cakrawala_app/core/door.dart';

const long = 40000;
final letters = () {
  final chance = Random(4);
  return String.fromCharCodes([for (var i = 0; i < long; i++) 'ACGT'.codeUnitAt(chance.nextInt(4))]);
}();

/// Half of the reads have another letter here, and some have none at the second place.
const changed = 1200, gone = 1230;
String other(int place) => letters[place] == 'A' ? 'C' : 'A';

typedef _Read = ({int at, int from, bool isBack, int sure, bool isCopy});
final _reads = [
  for (var i = 0; i * 4 + 100 < long; i++) (at: i * 200, from: i * 4, isBack: i.isOdd, sure: i % 9 == 0 ? 3 : 60, isCopy: i % 17 == 5),
];

/// The core gives no more at once.
var mostReads = 6000;

bool _hasOther(_Read one) => one.at % 400 == 0 && one.from <= changed && one.from + 100 > changed;
bool _hasGone(_Read one) => one.at % 600 == 0 && one.from <= gone - 5 && one.from + 100 > gone + 5;

const _sequences = [
  {'of': 0, 'name': 'chr1', 'long': long, 'about': 'made up'}, {'of': 1, 'name': 'chrM', 'long': 500, 'about': ''},
];

Json _about(String kind, String words) => {
  'kind': kind, 'words': words, 'shape': 'letters', 'why': 'it begins like that', 'bytes': 5000, 'about': const <String, Object>{},
  'can': [{'kind': kind, 'words': words}, {'kind': 'bytes', 'words': 'bytes'}],
};

const genes = [
  {'at': 10, 'from': 1000, 'to': 1500, 'kind': 0, 'strand': '+', 'name': 'MADE1', 'id': 'g1'},
  {'at': 20, 'from': 1000, 'to': 1500, 'kind': 1, 'strand': '+', 'id': 't1', 'parent': 'g1'},
  {'at': 30, 'from': 1000, 'to': 1150, 'kind': 2, 'strand': '+', 'parent': 't1', 'is_part': true},
  {'at': 40, 'from': 1190, 'to': 1500, 'kind': 2, 'strand': '+', 'parent': 't1', 'is_part': true},
];
final variants = [
  {'at': 100, 'from': changed, 'to': changed + 1, 'kind': 0, 'name': 'rs7', 'was': letters[changed], 'is': other(changed), 'passed': true, 'filter': 'PASS'},
  {'at': 200, 'from': 5000, 'to': 5003, 'kind': 1, 'was': letters.substring(5000, 5003), 'is': letters[5000], 'passed': false, 'filter': 'q10'},
];

const names = ['calls.vcf', 'genes.gff', 'genome.fa', 'reads.sam'];
const _kinds = {'vcf': 'variants (VCF)', 'gff': 'genes and marks (GFF)', 'fa': 'DNA, RNA or proteins (FASTA)', 'sam': 'reads laid on a reference (SAM)'};

/// Rows below each other. The third one differs at 20, and has no letters from 40 to 50.
final rows = () {
  const all = 'MKVLATTWGHEESARNDCQFIPYMKVLATTWGHEESARNDCQFIPYMKVLATTWGHEESARNDCQFIPY';
  return [all, all, all.replaceRange(20, 21, 'W').replaceRange(40, 50, '-' * 10), all];
}();

const machineReads = 5000;
Json _machineRead(int number, int left, int wide) {
  final from = number * 7, has = 90 - number % 20, first = min(left, has), last = min(has, left + wide);
  return {
    'number': number, 'name': 'made:$number', 'long': has, 'letters': letters.substring(from + first, from + last),
    'signs': String.fromCharCodes([for (var i = first; i < last; i++) 33 + max(2, 40 - i ~/ 3 - (number % 11 == 0 ? 25 : 0))]),
    'doubt': number % 11 == 0 ? 0.1 : 0.001, 'strong': 0.5, 'unknown': 0,
  };
}

/// What the core says about a file, and about a part of it.
Json answer(String name, Json? ask) {
  final ending = name.split('.').last;
  if (ask == null) return ending == 'fastq' ? _about('fastq', 'reads of a sequencing machine (FASTQ)')
      : _about(ending == 'fa' ? 'fasta' : ending, _kinds[ending]!);
  if (ending == 'fastq') return _machine(ask);
  if (name == 'rows.fa') return _inRows(ask);
  if (ask['is'] == 'names') {
    final found = [for (final one in _sequences) if ('${one['name']}'.toLowerCase().contains('${ask['words']}'.toLowerCase())) {...one, 'many': 1}];
    return {'many': found.length, 'sequences': found};
  }
  return switch (ending) { 'fa' => _letters(ask), 'sam' => _laid(ask), _ => _marks(ask, ending == 'vcf') };
}

Json _letters(Json ask) {
  final from = ask['from'] as int? ?? 0, to = ask['to'] as int? ?? 0;
  switch (ask['is']) {
    case 'sum':
      return {
        'letters': 'dna', 'many': 2, 'all': long + 500, 'longest': long, 'strong': 0.5, 'unknown': 0, 'gaps': 0, 'is_aligned': false, 'sequences': _sequences,
        'trouble': const <Object>[],
      };
    case 'span' when to - from <= 20000: return {'from': from, 'to': to, 'letters': letters.substring(from, to)};
    case 'span':
      final places = ask['places'] as int;
      return {
        'from': from, 'to': to, 'places': places, 'what': 'strong', 'each': null, 'share': [for (var i = 0; i < places; i++) 0.4 + 0.1 * sin(i / 30)],
        'low': [for (var i = 0; i < places; i++) 0.3], 'high': [for (var i = 0; i < places; i++) 0.6], 'unknown': List.filled(places, 0),
      };
    case 'find':
      final sought = '${ask['letters']}'.toUpperCase(), at = letters.indexOf(sought, from);
      return {'hit': at == -1 ? null : {'of': 0, 'from': at, 'to': at + sought.length, 'is_across': false}};
  }
  throw Refusal('odd', 'nobody asks $ask');
}

Json _laid(Json ask) {
  final from = ask['from'] as int? ?? 0, to = ask['to'] as int? ?? 0;
  switch (ask['is']) {
    case 'sum':
      return {
        'many': 2, 'sequences': [for (final (i, one) in _sequences.indexed) {...one, 'is_long_known': true, 'many': i == 0 ? _reads.length : 0}],
        'counts': {
          'reads': _reads.length, 'laid': _reads.length, 'back': 4987, 'again': 587, 'second_place': 0, 'rest': 0, 'failed': 0, 'known': _reads.length,
          'broken': 0,
          'sure': [1, 0, 0, 0, 1],
        },
        'is_in_order': true, 'least_differ': 2, 'least_share': 0.2, 'near': 20000, 'trouble': ['1 line in it cannot be understood'],
      };
    case 'span' when to - from > 20000:
      final places = ask['places'] as int;
      return {'from': from, 'to': to, 'places': places, 'each': 16, 'low': List.filled(places, 20), 'high': [for (var i = 0; i < places; i++) 24 + i % 5]};
    case 'span':
      final hasLetters = to - from <= 2000, all = [for (final one in _reads) if (one.from < to && one.from + 100 > from) one];
      return {
        'from': from, 'to': to, 'depth': List.filled(to - from, 24), 'rows': 26, 'hidden': max(0, all.length - mostReads), 'is_part': false,
        'reference': hasLetters ? letters.substring(from, to) : null,
        'differs': [if (changed >= from && changed < to) [changed, [0, 12, 0, 0, 0, 0, 0]]],
        'reads': [for (final one in all.take(mostReads)) _read(one, from, to, hasLetters)],
      };
    case 'differs': return {'places': [[changed, 12, 24]], 'has_more': false, 'is_part': false};
    case 'place':
      final at = ask['at'] as int, was = letters[at], has = [for (final one in _reads) if (one.from <= at && one.from + 100 > at) one];
      final others = has.where((one) => at == changed && _hasOther(one)).length;
      return {
        'at': at, 'reads': has.length, 'put_in': 0, 'skipped': 0, 'not_counted': 1, 'is_part': false, 'reference': null,
        'says': [
          {'letter': was, 'many': has.length - others, 'back': 6, 'sure': 38.0}, if (others > 0) {'letter': other(at), 'many': others, 'back': 0, 'sure': 37.0},
        ],
      };
    case 'read':
      final one = _reads.firstWhere((one) => one.at == ask['at']);
      return {
        'at': one.at, 'name': 'read${one.at}', 'flag': one.isBack ? 16 : 0, 'sure': one.sure, 'reference': 'chr1', 'from': one.from, 'to': one.from + 100,
        'back': one.isBack,
        'cigar': '100M', 'long': 100, 'letters': letters.substring(one.from, one.from + 100), 'doubt': 0.02, 'differs': _hasOther(one) ? 1 : 0,
        'marks': [if (one.isCopy) 'again'], 'pair': {'reference': 'chr1', 'at': one.from + 300}, 'tags': [['RG', 'lane1']],
      };
    case 'find': return const {'hit': null};
  }
  throw Refusal('odd', 'nobody asks $ask');
}

Json _read(_Read one, int from, int to, bool hasLetters) {
  final first = max(from, one.from), last = min(to, one.from + 100), isOther = _hasOther(one), isGone = _hasGone(one);
  var own = hasLetters ? letters.substring(first, last) : '';
  if (isOther && hasLetters && changed >= first && changed < last) own = own.replaceRange(changed - first, changed - first + 1, other(changed));
  if (isGone && hasLetters && gone >= first && gone + 2 < last) own = own.replaceRange(gone - first, gone - first + 2, '--');
  return {
    'at': one.at, 'row': one.from ~/ 4 % 26, 'from': one.from, 'to': one.from + 100, 'back': one.isBack, 'sure': one.sure,
    'marks': ?(one.isCopy ? ['again'] : null),
    'differs': ?(isOther ? [[changed, other(changed)]] : null), 'parts': ?(isGone ? [['gone', gone, gone + 2]] : null),
    if (hasLetters) ...{'letters': own, 'signs': 'I' * own.length},
  };
}

Json _marks(Json ask, bool isVariants) {
  final all = isVariants ? variants : genes, kinds = ask['kinds'] as List?, passed = ask['passed'];
  bool counts(Map<String, Object?> one) => (kinds?.contains(one['kind']) ?? true) && (passed == null || one['passed'] == passed);
  switch (ask['is']) {
    case 'sum':
      return {
        'all': all.length, 'many': 2, 'passed': isVariants ? 1 : 0, 'failed': isVariants ? 1 : 0, 'unchecked': isVariants ? 0 : all.length,
        'trouble': const <Object>[],
        'sequences': [for (final (i, one) in _sequences.indexed) {...one, 'is_long_known': false, 'many': i == 0 ? all.length : 0, 'failed': 0}],
        'kinds': isVariants ? [{'name': 'letter', 'many': 1}, {'name': 'gone', 'many': 1}]
            : [{'name': 'gene', 'many': 1}, {'name': 'mRNA', 'many': 1}, {'name': 'exon', 'many': 2}],
      };
    case 'span':
      final on = [for (final one in all) if (counts(one) && (one['from']! as int) < ask['to'] && (one['to']! as int) > ask['from']) one];
      return {'from': ask['from'], 'to': ask['to'], 'many': on.length, 'marks': on};
    case 'next':
      final some = all.where((one) => counts(one) && one['is_part'] == null), from = ask['from'] as int;
      return {'hit': ask['back'] ? some.where((one) => (one['from']! as int) < from).lastOrNull
          : some.where((one) => (one['from']! as int) >= from).firstOrNull};
    case 'one':
      return {'at': ask['at'], 'values': [['QUAL', '50']], 'samples': isVariants ? [['child', '0/1']] : const <Object>[], 'many_samples': isVariants ? 1 : 0};
    case 'find':
      final hit = all.where((one) => '${one['name']}'.toLowerCase().contains('${ask['words']}'.toLowerCase())).firstOrNull;
      return {'hit': hit == null || ask['from'] > 0 ? null : {...hit, 'reference': 'chr1', 'next': 5000}};
  }
  throw Refusal('odd', 'nobody asks $ask');
}

Json _inRows(Json ask) {
  final all = rows.first.length, from = ask['from'] as int? ?? 0, to = ask['to'] as int? ?? 0;
  final sequences = [for (final (i, name) in const ['human', 'mouse', 'frog', 'shark'].indexed) {'of': i, 'name': name, 'long': all, 'about': ''}];
  switch (ask['is']) {
    case 'sum':
      return {
        'letters': 'protein', 'many': 4, 'all': 4 * all, 'longest': all, 'strong': null, 'unknown': 0, 'gaps': 10, 'is_aligned': true, 'sequences': sequences,
        'trouble': const <Object>[],
      };
    case 'names': return {'many': 1, 'sequences': [for (final one in sequences) if ('${one['name']}'.contains('${ask['words']}')) one]};
    case 'rows':
      final first = ask['first'] as int;
      return {
        'from': from, 'to': to, 'many': 4, 'most': rows.first.substring(from, to),
        'rows': [for (var i = first; i < min(4, first + (ask['most'] as int)); i++) {'of': i, 'letters': rows[i].substring(from, to)}],
        'same': [for (var i = from; i < to; i++) rows[2][i] == rows[0][i] ? 1 : 0.75],
      };
    case 'place':
      final at = ask['at'] as int;
      return {'letters': rows[2][at] == rows[0][at] ? [[rows[0][at], 4]] : [[rows[0][at], 3], [rows[2][at], 1]]};
    case 'span': return {'from': from, 'to': to, 'letters': rows[ask['of']].substring(from, to)};
  }
  throw Refusal('odd', 'nobody asks $ask');
}

Json _machine(Json ask) {
  switch (ask['is']) {
    case 'sum':
      return {
        'many': machineReads, 'all': 402500, 'shortest': 71, 'longest': 90, 'doubt': 0.01, 'sure30': 0.8, 'strong': 0.5, 'unknown': 0, 'each': 1, 'unsure': 400,
        'zero': 33,
        'columns': [for (var i = 0; i < 90; i++) {'low': 20 - i / 9, 'from': 30 - i / 9, 'middle': 36 - i / 9, 'to': 38 - i / 9, 'high': 40,
            'letters': [0.3, 0.2, 0.2, 0.3, 0]}],
        'longs': {'each': 5, 'many': [for (var i = 0; i < 19; i++) i < 14 ? 0 : 1000]}, 'along': [for (var i = 0; i < 240; i++) i == 100 ? 0.2 : 0.01],
        'trouble': const <Object>[],
      };
    case 'reads':
      final from = ask['from'] as int, isUnsure = ask['is_unsure'] == true, many = isUnsure ? 400 : machineReads;
      return {'from': from, 'many': many, 'reads': [
        for (var i = from; i < min(many, from + (ask['most'] as int)); i++) _machineRead(isUnsure ? i * 11 : i, ask['left'] as int? ?? 0, ask['wide']),
      ]};
    case 'find':
      final number = int.tryParse('${ask['words']}'.replaceFirst('made:', ''));
      return {'hit': number == null || number < ask['from'] ? null : {'number': number}};
  }
  throw Refusal('odd', 'nobody asks $ask');
}
