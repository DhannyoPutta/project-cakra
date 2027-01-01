// What the core says about sequences and what lies on them. Knows nothing of widgets. Places count
// from 0 here, and an end is the first place after it. Only the words for a person count from 1.

import 'dart:math';
import 'dart:typed_data';

import '../../core/door.dart';
import '../../state.dart' show inGroups, listOf;

/// One of the sequences of a file, such as a chromosome.
extension type Sequence(Json json) {
  /// Its number in this file. In another file, the same one can have another number.
  int get of => json['of'];
  String get name => json['name'];
  int get long => json['long'];

  /// What stands behind its name.
  String get about => json['about'] ?? '';

  /// How many reads or marks lie on it. Nothing for a file with only letters.
  int? get many => json['many'];
}

List<Sequence> sequencesOf(Json sum) => listOf(sum['sequences'], Sequence.new);

/// `chr2` in one file is `2` in another.
String plainName(String name) => name.toLowerCase().startsWith('chr') ? name.substring(3) : name;

/// Something with a place, such as a gene, a part of it, or a variant.
extension type Mark(Json json) {
  /// Where its line begins in the file.
  int get at => json['at'];
  int get from => json['from'];
  int get to => json['to'];
  int get kind => json['kind'];
  String? get strand => json['strand'];
  String? get name => json['name'];
  String? get id => json['id'];
  String? get parent => json['parent'];
  bool get isPart => json['is_part'] ?? false;
  List? get blocks => json['blocks'];

  /// Of a variant: what the reference has, and what stands there instead.
  String? get was => json['was'];
  String? get now => json['is'];
  bool? get passed => json['passed'];
}

/// A read that lies on a reference. Thousands of them are painted in a frame, so it is taken apart once.
class Read {
  Read(Json json)
    : at = json['at'], row = json['row'], from = json['from'], to = json['to'], isBack = json['back'], sure = json['sure'],
      isCounted = (json['marks'] as List? ?? const []).every((one) => one == 'rest'),
      parts = [for (final one in json['parts'] as List? ?? const []) (isGone: (one as List)[0] == 'gone', from: one[1] as int, to: one[2] as int)],
      putIn = _places(json['in']), differs = _places(json['differs']), isUnknown = json['unknown'] ?? false, letters = json['letters'], signs = json['signs'];

  static List<int> _places(Object? said) => [for (final one in said as List? ?? const []) (one as List)[0] as int];

  final int at, row, from, to;
  final bool isBack;

  /// How sure it is that it belongs here, from 0 to 60 and more.
  final int sure;

  /// A copy does not count, and neither does one that failed or that has a better place.
  final bool isCounted;

  /// What it does not have, and what it leaves out.
  final List<({bool isGone, int from, int to})> parts;

  /// Before these places stand letters that the reference does not have, and at these it differs.
  final List<int> putIn, differs;

  /// The file does not say how it differs from the reference.
  final bool isUnknown;

  /// Its letters from the first one that was asked for, and how sure the machine was of each.
  final String? letters, signs;
}

/// How many reads have at a place what the reference does not have.
typedef Others = ({int at, List<int> many});

/// A part of a sequence, as one file sees it. It has the things themselves, or what is counted in
/// `places` of the same size.
class Piece {
  Piece(Json said, [this.kinds = const []])
    : from = said['from'], to = said['to'], places = said['places'] ?? 0, letters = said['letters'], what = said['what'], each = said['each'],
      share = _numbers(said['share']), unknown = _numbers(said['unknown']),
      low = _numbers(said['low']), high = _numbers(said['high']), depth = _numbers(said['depth']),
      reads = said['reads'] == null ? null : listOf(said['reads'], Read.new), rows = said['rows'] is int ? said['rows'] : 0,
      hidden = said['hidden'] ?? 0, isPart = said['is_part'] ?? false, reference = said['reference'],
      differs = said['differs'] is! List ? const [] : [for (final one in said['differs'] as List) (at: (one as List)[0] as int,
          many: (one[1] as List).cast<int>())],
      marks = said['marks'] == null ? null : listOf(said['marks'], Mark.new), counts = _numbers(said['counts']), failed = _numbers(said['failed']),
      many = said['many'] ?? 0, isWithoutParts = said['is_without_parts'] ?? false;

  /// Where nothing is known, it is no number.
  static Float64List? _numbers(Object? said) => said == null ? null
      : Float64List.fromList([for (final one in said as List) (one as num?)?.toDouble() ?? double.nan]);

  /// The names of the kinds of marks.
  final List<String> kinds;

  final int from, to, places;
  int get long => to - from;

  final String? letters;

  /// `strong` for the share of G and C, `water` for letters of a protein that avoid water.
  final String? what;

  /// So many letters or places were counted together to find the lowest and the highest.
  final int? each;
  final Float64List? share, unknown, low, high;
  late final bool hasUnknown = (unknown?.any((one) => one > 0) ?? false) || (letters?.contains(RegExp('[Nn]')) ?? false);

  /// How many reads lie on each single place.
  final Float64List? depth;
  final List<Read>? reads;
  final int rows, hidden;

  /// The core gives only so many reads, from the left on. Whether some are missing that begin before this place.
  bool isCutBefore(double place) => hidden > 0 && rows < 400 && reads != null && reads!.isNotEmpty && reads!.last.from < min(place, to);

  /// There are so many reads here that none was read, and only how many there are is known.
  final bool isPart;
  final String? reference;
  final List<Others> differs;

  final List<Mark>? marks;
  final Float64List? counts, failed;
  late final double most = (counts ?? const <double>[]).fold(1, max);
  final int many;
  final bool isWithoutParts;
  late final List<Line> lines = linesOf(marks ?? const [], kinds);

  /// Where a place that stands for many begins.
  double startOf(int place) => from + place / places * long;

  /// What stands there on the reference, if that is known.
  String? letterAt(int place) {
    final all = letters ?? reference, at = place - from;
    return all == null || at < 0 || at >= all.length || all[at] == '?' ? null : all[at];
  }
}

/// Whether so many reads differ that it is no mistake of the machine. As the core counts them.
bool isMuch(int most, int all) => most >= 2 && most >= 0.2 * all;

/// One line of the genes: a gene or one way to read it, with its parts.
class Line {
  Line(this.mark, this.from, this.to, this.name);
  final Mark mark;
  int from, to;
  String name;

  /// The parts that are used, and whether they become protein, which is drawn thicker.
  final blocks = <({int from, int to, bool isThick})>[];
}

/// What is only a part of a gene, in the words of GFF and GTF.
final _part = RegExp(r'exon|cds|utr|codon|intron|polypeptide', caseSensitive: false);

/// Puts the parts of genes on the line to which they belong. A gene whose ways to read it are there
/// has no line of its own. `kinds` are the names of the kinds.
List<Line> linesOf(List<Mark> marks, List<String> kinds) {
  String kindOf(Mark one) => one.kind < kinds.length ? kinds[one.kind] : '';
  final genes = {for (final one in marks) if (one.parent == null && one.id != null) one.id!: one}, parts = <Mark>[];
  final lines = <Line>[], known = <String, Line>{}, parents = <String>{};
  for (final one in marks) {
    if (_part.hasMatch(kindOf(one)) && (one.id ?? one.parent) != null) {
      parts.add(one);
      continue;
    }
    final line = Line(one, one.from, one.to, _nameOf(one, genes[one.parent]));
    lines.add(line);
    if (one.id case final id?) known[id] = line;
    if (one.parent case final parent?) parents.add(parent);
    for (final block in one.blocks ?? const []) {
      line.blocks.add((from: (block as List)[0], to: block[1], isThick: true));
    }
  }
  for (final one in parts) {
    // In GTF, a part has the name of the whole. In GFF, it says to which one it belongs.
    var line = known[one.id] ?? known[one.parent];
    if (line == null) {
      lines.add(line = known[one.parent ?? one.id!] = Line(one, one.from, one.to, one.name ?? one.parent ?? one.id!));
    }
    line.from = min(line.from, one.from);
    line.to = max(line.to, one.to);
    line.blocks.add((from: one.from, to: one.to, isThick: kindOf(one).toLowerCase() == 'cds'));
  }
  final shown = [for (final line in lines) if (line.mark.parent != null || !parents.contains(line.mark.id)) line];
  // One way to read a gene needs no name of its own.
  final ways = <String, int>{};
  for (final line in shown) {
    if (line.mark.parent case final of?) ways[of] = (ways[of] ?? 0) + 1;
  }
  for (final line in shown) {
    if (ways[line.mark.parent] == 1) line.name = genes[line.mark.parent]?.name ?? line.name;
  }
  return shown;
}

String _nameOf(Mark mark, Mark? gene) {
  if (mark.was case final was?) {
    String short(String word) => word.length > 8 ? '${word.substring(0, 7)}…' : word;
    return '${short(was)} → ${short(mark.now ?? '')}';
  }
  final own = mark.name ?? mark.id, of = gene?.name ?? gene?.id;
  return own == null ? of ?? '' : of == null || own == of || own.startsWith(of) ? own : '$of, $own';
}

/// Such as 83 million, where the exact number would only be in the way.
String roughly(int many) => switch (many) {
  >= 1000000000 => '${_short(many / 1e9)} billion',
  >= 1000000 => '${_short(many / 1e6)} million',
  _ => inGroups(many),
};
String _short(double many) => many < 9.95 ? many.toStringAsFixed(1) : '${many.round()}';

/// Where something is, counted from 1.
String placeWords(String name, int from, [int? to]) => '$name:${inGroups(from + 1)}${to == null || to - from <= 1 ? '' : '-${inGroups(to)}'}';

/// How likely something is wrong, in words.
String doubtWords(double doubt) => doubt <= 0 ? 'none is wrong' : doubt >= 0.5 ? 'as good as unknown' : '1 in ${inGroups(_rounded(1 / doubt))}';

/// With two digits that count.
int _rounded(double number) {
  final power = pow(10, max(0, (log(number) / ln10).floor() - 1));
  return ((number / power).round() * power).round();
}

/// How sure it is that a read belongs to its place.
String sureOfPlace(int sure) => switch (sure) {
  0 => '0, it fits somewhere else as well', 255 => 'not known', >= 60 => '$sure, very sure',
  _ => '$sure, wrong in ${doubtWords(pow(10, -sure / 10).toDouble())}',
};

/// Where somebody wants to go: `chr2:1,200-1,300`, `chr2:1,200` or only `1,200`. Counted from 0, and
/// nothing if it is no place.
({String? name, int from, int? to})? placeIn(String typed) {
  final found = RegExp(r'^(?:(.+):)?\s*(\d+(?:[,.\s]\d{3})*)(?:\s*(?:-|\.\.|–)\s*(\d+(?:[,.\s]\d{3})*))?$').firstMatch(typed.trim());
  if (found == null) return null;
  int? number(String? said) => said == null ? null : int.tryParse(said.replaceAll(RegExp(r'[,.\s]'), ''));
  final from = number(found[2]), to = number(found[3]);
  if (from == null || from < 1 || to != null && to < from) return null;
  return (name: found[1]?.trim(), from: from - 1, to: to);
}

/// The letters across from these, read in their own direction.
String acrossOf(String letters) => String.fromCharCodes([for (final one in letters.codeUnits.reversed) opposite(one)]);

int opposite(int letter) => _opposite[letter & 127];
final _opposite = () {
  final all = [for (var i = 0; i < 128; i++) i];
  const pairs = ['AT', 'CG', 'RY', 'KM', 'BV', 'DH'];
  for (final pair in pairs) {
    for (final both in [pair, pair.toLowerCase()]) {
      all[both.codeUnitAt(0)] = both.codeUnitAt(1);
      all[both.codeUnitAt(1)] = both.codeUnitAt(0);
    }
  }
  all[0x55] = 0x41;
  all[0x75] = 0x61;
  return all;
}();

/// Which letter of a protein three letters of DNA mean. `*` ends it, and `?` is not known.
String proteinOf(int one, int two, int three) {
  int at(int letter) => 'TCAG'.indexOf(String.fromCharCode(letter & ~32).replaceFirst('U', 'T'));
  final place = [at(one), at(two), at(three)];
  return place.contains(-1) ? '?' : _code[place[0] * 16 + place[1] * 4 + place[2]];
}
const _code = 'FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG';
