// Reads an equation as LaTeX writes it: a sensible part, without own commands, links or pictures.

import '../pictures/colours.dart';
import 'signs.dart';
import 'tree.dart';

/// Why it cannot be drawn, as the end of "It cannot be drawn: …".
class Mistake implements Exception {
  const Mistake(this.why);
  final String why;
  @override
  String toString() => why;
}

/// A longer one could hold up the window.
const _longest = 2000;

/// So many groups in each other.
const _deepest = 100;

/// How large a story can make something, in letters.
const _largest = 30.0;

/// What gives a new command a meaning. A short text could then stand for a huge one.
final _defining = RegExp(r'\\(?:def|gdef|edef|xdef|let|futurelet|global|long|newcommand|renewcommand|providecommand)(?![a-zA-Z@])');

/// Throws a `Mistake`. `isBlock` when it has a line of its own, which only one with a tag needs.
List<Node> readEquation(String text, {bool isBlock = true}) {
  if (text.length > _longest) throw const Mistake('it is too long');
  final defining = _defining.firstMatch(text);
  if (defining != null) throw Mistake('${defining[0]} cannot be used here');
  final reader = _Reader(text), parts = reader.all();
  if (reader._hasTags && !isBlock) throw const Mistake(r'\tag only works in an equation on its own line');
  return [...parts, if (reader._tag case final tag?) Tag(tag)];
}

const _notDone = Mistake('something is missing at its end, such as a }');
const _small = {
  '⁰': '0', '¹': '1', '²': '2', '³': '3', '⁴': '4', '⁵': '5', '⁶': '6', '⁷': '7', '⁸': '8', '⁹': '9', '⁺': '+', '⁻': '-', 'ⁿ': 'n', 'ⁱ': 'i', 'ᵀ': 'T',
}, _low = {
  '₀': '0', '₁': '1', '₂': '2', '₃': '3', '₄': '4', '₅': '5', '₆': '6', '₇': '7', '₈': '8', '₉': '9', '₊': '+', '₋': '-', 'ₙ': 'n', 'ᵢ': 'i', 'ⱼ': 'j',
  'ₖ': 'k', 'ₜ': 't',
};
const _levels = {r'\displaystyle': 0, r'\textstyle': 1, r'\scriptstyle': 2, r'\scriptscriptstyle': 3};
const _sizes = {
  r'\tiny': 1, r'\sixptsize': 2, r'\scriptsize': 3, r'\footnotesize': 4, r'\small': 5, r'\normalsize': 6, r'\large': 7, r'\Large': 8, r'\LARGE': 9,
  r'\huge': 10, r'\Huge': 11,
};
/// Between the two parts of a fraction, and the brackets around it.
const _between = {
  r'\over': (left: '', right: '', hasLine: true), r'\above': (left: '', right: '', hasLine: true), r'\atop': (left: '', right: '', hasLine: false),
  r'\choose': (left: '(', right: ')', hasLine: false), r'\brace': (left: '{', right: '}', hasLine: false),
  r'\brack': (left: '[', right: ']', hasLine: false),
};
const _kinds = {
  r'\mathord': 'ord', r'\mathbin': 'bin', r'\mathrel': 'rel', r'\mathopen': 'open', r'\mathclose': 'close', r'\mathpunct': 'punct', r'\mathinner': 'inner',
};
final _big = RegExp(r'^\\(big|Big|bigg|Bigg)([lrm]?)$');

/// After these, dots stand in the middle.
const _beforeDots = {r'\sum', r'\prod', r'\coprod', r'\bigcap', r'\bigcup', r'\bigvee', r'\bigwedge', r'\bigoplus', r'\bigotimes', r'\not', r'\mathbin',
    r'\mathrel', r'\iff', r'\implies', r'\neq', r'\ne'};

class _Reader {
  _Reader(this.text, [this.depth = 0]);
  final String text;
  int at = 0, depth;

  /// Of the row that is read now, or of the whole equation.
  Words? _tag;
  bool _hasTags = false;

  List<Node> all() {
    final parts = _list();
    if (_peek() case final next?) throw Mistake(next == '}' ? 'there is a } without its {' : '$next cannot stand there');
    return parts;
  }

  // ---- The pieces of the text: a command, or one letter.

  int _afterSpaces(int from) {
    var i = from;
    while (i < text.length) {
      if (text[i].trim().isEmpty) {
        i++;
      } else if (text[i] == '%') {
        final end = text.indexOf('\n', i);
        i = end < 0 ? text.length : end + 1;
      } else {
        break;
      }
    }
    return i;
  }

  static final _command = RegExp(r'\\(?:[a-zA-Z]+|[^])', unicode: true);

  String? _pieceAt(int from) {
    if (from >= text.length) return null;
    if (text[from] == r'\') return _command.matchAsPrefix(text, from)?[0] ?? r'\';
    return String.fromCharCode(text.substring(from, (from + 2).clamp(0, text.length)).runes.first);
  }

  String? _peek({bool inWords = false}) => _pieceAt(inWords ? at : _afterSpaces(at));

  String _take({bool inWords = false}) {
    if (!inWords) at = _afterSpaces(at);
    final piece = _pieceAt(at);
    if (piece == null || piece == r'\') throw _notDone;
    at += piece.length;
    return piece;
  }

  bool _skip(String piece) {
    if (_peek() != piece) return false;
    _take();
    return true;
  }

  // ---- Lists of parts.

  /// Until something that ends a group, which stays.
  /// `onBar` is what stands for a `|` or `\|` in it: how many of them there were, and whether it is the double one.
  List<Node> _list({bool isCell = false, bool isOption = false, List<Node>? Function(int count, bool isDouble)? onBar}) {
    var bars = 0;
    if (++depth > _deepest) throw const Mistake('it is too deep');
    final parts = <Node>[];
    while (true) {
      final next = _peek();
      if (next == null || next == '}' || next == r'\right' || next == r'\end' || next == r'$' || isOption && next == ']') break;
      if (isCell && (next == '&' || next == r'\\' || next == r'\cr')) break;
      if (next == '&') throw const Mistake('& cannot stand there');
      if (onBar != null && (next == '|' || next == r'\|')) {
        if (onBar(bars, next == r'\|' || _pieceAt(_afterSpaces(at) + 1) == '|') case final instead?) {
          _take();
          if (next == '|') _skip('|');
          parts.addAll(instead);
          bars++;
          continue;
        }
      }
      if (next == r'\\' || next == r'\newline') {
        _take();
        _size();
        parts.add(const Break());
        continue;
      }
      if (_between[next] case (:final left, :final right, :final hasLine)?) {
        _take();
        final line = next == r'\above' ? _spaceHere() : null, above = Group([...parts]);
        parts
          ..clear()
          ..add(Fraction(
            above, Group(_list(isCell: isCell, isOption: isOption)), left: left, right: right, line: line, hasLine: hasLine && (line == null || line.size > 0),
          ));
        break;
      }
      // What holds until the end of the group.
      if (_levels[next] case final level?) {
        _take();
        parts.add(Styled(level, _list(isCell: isCell, isOption: isOption)));
        break;
      }
      if (_sizes[next] case final size?) {
        _take();
        parts.add(Sized(size, _list(isCell: isCell, isOption: isOption)));
        break;
      }
      if (switches[next] case final font?) {
        _take();
        parts.add(Fonted(font, _list(isCell: isCell, isOption: isOption)));
        break;
      }
      if (next == r'\color') {
        _take();
        final colour = _colour(_raw());
        parts.add(Coloured(colour, _list(isCell: isCell, isOption: isOption)));
        break;
      }
      parts.addAll(_withScripts());
    }
    depth--;
    return parts;
  }

  List<Node> _withScripts() {
    final next = _peek()!;
    var parts = next == '^' || next == '_' || next == "'" || _small.containsKey(next) || _low.containsKey(next) ? <Node>[] : _one();
    Node? above, below;
    final primes = <Node>[];
    var hasAbove = false;
    void setAbove(Node node) {
      if (hasAbove) throw const Mistake('it has two scripts above the same sign');
      (above, hasAbove) = (node, true);
    }

    void setBelow(Node node) {
      if (below != null) throw const Mistake('it has two scripts below the same sign');
      below = node;
    }

    while (true) {
      final next = _peek();
      if (next == '^') {
        _take();
        setAbove(_argument());
      } else if (next == '_') {
        _take();
        setBelow(_argument());
      } else if (next == "'") {
        if (hasAbove) throw const Mistake('it has two scripts above the same sign');
        while (_skip("'")) {
          primes.add(const Sign('′', 'ord'));
        }
      } else if (_small.containsKey(next)) {
        setAbove(Group(_typed(_small)));
      } else if (_low.containsKey(next)) {
        setBelow(Group(_typed(_low)));
      } else if (next == r'\limits' || next == r'\nolimits') {
        if (parts.lastOrNull case final Operator operator) {
          _take();
          parts = [...parts.take(parts.length - 1), operator.withLimits(next == r'\limits')];
        } else {
          throw Mistake('$next can only follow an operator such as a sum');
        }
      } else {
        break;
      }
    }
    if (primes.isNotEmpty) above = Group([...primes, if (above case final Group group) ...group.parts else ?above]);
    if (above == null && below == null) return parts;
    return [...parts.take(parts.isEmpty ? 0 : parts.length - 1), Scripts(parts.lastOrNull, above: above, below: below)];
  }

  List<Node> _typed(Map<String, String> small) => [for (var next = _peek(); small.containsKey(next); next = _peek()) ..._Reader(small[_take()]!, depth).all()];

  // ---- What a command is given.

  /// `{…}`, or one sign or command.
  Node _argument() {
    final next = _peek();
    if (next == null) throw _notDone;
    if (next == '}' || next == '&' || next == r'\\' || next == r'\right' || next == r'\end' || next == '^' || next == '_') throw _notDone;
    final parts = _one();
    return parts.length == 1 ? parts.single : Group(parts);
  }

  /// `{x}` as `x`.
  static Node _plain(Node node) => node is Group && node.kind == 'ord' && node.parts.length == 1 ? node.parts.single : node;

  static List<Node> _partsOf(Node node) => node is Group && node.kind == 'ord' ? node.parts : [node];

  Group _group() {
    _take();
    final parts = _list();
    if (!_skip('}')) throw _peek() == null ? _notDone : Mistake('${_peek()} cannot stand there');
    return Group(parts);
  }

  Node? _option() {
    if (!_skip('[')) return null;
    final parts = _list(isOption: true);
    if (!_skip(']')) throw _notDone;
    return Group(parts);
  }

  /// The plain text of `{…}`.
  String _raw() {
    if (!_skip('{')) return _take();
    final end = text.indexOf('}', at);
    if (end < 0) throw _notDone;
    final raw = text.substring(at, end);
    at = end + 1;
    return raw.trim();
  }

  static int? _colour(String name) {
    if (!RegExp(r'^(#[0-9a-fA-F]{3}|#?[0-9a-fA-F]{6}|[a-zA-Z]+)$').hasMatch(name)) throw Mistake('$name is not a colour');
    if (colourNames[name.toLowerCase()] case final known?) return known;
    final digits = name.replaceFirst('#', '');
    return int.tryParse(digits.length == 3 ? [for (final digit in digits.split('')) '$digit$digit'].join() : digits, radix: 16);
  }

  static final _length = RegExp(r'\s*([+-]?)\s*(\d+(?:\.\d*)?|\.\d+)\s*(mu|em|ex|pt|px|mm|cm|in)');
  static const _points = {'pt': 1.0, 'px': 1.00375, 'mm': 2.84528, 'cm': 28.4528, 'in': 72.27};

  static Space? _space(Match? match) {
    if (match == null) return null;
    final size = double.parse('${match[1]}${match[2]!.startsWith('.') ? '0' : ''}${match[2]}'), unit = match[3]!;
    final points = _points[unit];
    final most = points != null ? _largest * 10 : unit == 'mu' ? _largest * 18 : _largest;
    return Space((size * (points ?? 1)).clamp(-most, most), points != null ? 'pt' : unit);
  }

  /// A length after a command, in braces or not.
  Space _spaceHere() {
    final raw = _peek() == '{' ? _raw() : null;
    if (raw != null) return _space(_length.matchAsPrefix('$raw ')) ?? (throw Mistake('$raw is not a length'));
    final match = _length.matchAsPrefix(text, at);
    if (match == null) throw const Mistake('a length is missing');
    at = match.end;
    return _space(match)!;
  }

  /// `[2pt]` after a new row.
  Space? _size() {
    if (_peek() != '[') return null;
    final match = RegExp(r'\s*\[([^\]]*)\]').matchAsPrefix(text, at);
    final space = match == null ? null : _space(_length.matchAsPrefix(match[1]!));
    if (space != null) at = match!.end;
    return space;
  }

  String _delimiter() {
    final piece = _take();
    return delimiters[piece] ?? (throw Mistake('$piece is not a bracket'));
  }

  /// A bracket of this kind in braces or not. Without one, or with another sign, there is none.
  String _side(String kind) {
    final isIn = _skip('{');
    if (isIn && _skip('}')) return '';
    final piece = _take();
    if (isIn && !_skip('}')) throw _notDone;
    return signs[piece]?.kind == kind ? delimiters[piece] ?? '' : '';
  }

  // ---- One part: a sign, a group or a command with what it is given.

  List<Node> _one() {
    final next = _peek()!;
    if (next == '{') return [_group()];
    _take();
    if (accents[next] case final mark?) return [Accent(mark, _plain(_argument()))];
    if (operators[next] case (:final text, :final hasLimits)?) return [Operator(sign: text, hasLimits: hasLimits)];
    if (signs[next] case (:final text, :final kind, :final isAms)?) return [Sign(text, kind, isAms: isAms)];
    if (shorts[next] case final short?) return _Reader(short, depth + 1).all();
    if (!next.startsWith(r'\')) {
      if (next == '~') return [const Space(0.25, 'em')];
      if (next == '#' || next == r'$') throw Mistake('$next cannot stand there');
      return [Sign(next, 'ord')];
    }
    final name = next.substring(1);
    if (functions[name] case final hasLimits?) return [Operator(parts: _letters(name), hasLimits: hasLimits)];
    if (signFonts[next] case final font?) return [Fonted(font, _partsOf(_argument()))];
    if (wordFonts.contains(next)) return [Words(next, _words())];
    if (wide.contains(next)) return [Wide(name, _plain(_argument()))];
    if (longArrows.contains(next)) {
      final below = _option();
      return [LongArrow(name, _argument(), below)];
    }
    if (_kinds[next] case final kind?) return [Group(_partsOf(_argument()), kind: kind)];
    if (_big.firstMatch(next) case final match?) {
      return [Big(_delimiter(), const {'big': 1, 'Big': 2, 'bigg': 3, 'Bigg': 4}[match[1]]!, const {'l': 'open', 'r': 'close', 'm': 'rel'}[match[2]] ?? 'ord')];
    }
    return _other(next);
  }

  /// `\set{x | y}`: the bar in it gets spaces, and is as high as the brackets if these grow.
  List<Node> _barred(String command) {
    final isIn = _skip('{'), parts = !isIn ? [_argument()] : _list(onBar: (count, isDouble) => switch (command) {
      r'\Braket' => const [Space(3, 'mu'), Middle('∣'), Space(3, 'mu')],
      _ when count > 0 => null,
      r'\Set' => [const Space(5, 'mu'), Middle(isDouble ? '∥' : '∣'), const Space(5, 'mu')],
      _ => isDouble ? null : const [Sign('∣', 'rel')],
    });
    if (isIn && !_skip('}')) throw _peek() == null ? _notDone : Mistake('${_peek()} cannot stand there');
    const near = Space(3, 'mu'), far = Space(4, 'mu');
    return switch (command) {
      r'\Braket' => [Fenced('⟨', parts, '⟩')],
      r'\Set' => [Fenced('{', [far, ...parts, far], '}')],
      _ => [const Sign('{', 'open'), near, ...parts, near, const Sign('}', 'close')],
    };
  }

  static List<Node> _letters(String name) => [for (final letter in name.split('')) Sign(letter, 'ord')];

  List<Node> _other(String command) {
    switch (command) {
      case r'\frac' || r'\dfrac' || r'\tfrac' || r'\cfrac' || r'\binom' || r'\dbinom' || r'\tbinom':
        final above = _argument(), below = _argument(), isBinom = command.endsWith('binom');
        return [Fraction(
          above, below, hasLine: !isBinom, left: isBinom ? '(' : '', right: isBinom ? ')' : '', isContinued: command == r'\cfrac',
          level: command.startsWith(r'\d') || command == r'\cfrac' ? 0 : command.startsWith(r'\t') ? 1 : null,
        )];
      case r'\genfrac':
        final left = _side('open'), right = _side('close'), thick = _peek() == '{' ? _raw() : _take(), level = _peek() == '{' ? _raw() : _take();
        final line = thick.isEmpty ? null : _space(_length.matchAsPrefix('$thick ')) ?? (throw Mistake('$thick is not a length'));
        return [Fraction(
          _argument(), _argument(), left: left, right: right, line: line, hasLine: line == null || line.size > 0,
          level: const {'0': 0, '1': 1, '2': 2, '3': 3}[level],
        )];
      case r'\bra' || r'\ket' || r'\braket':
        final inside = Group(_partsOf(_argument()));
        return [Group(kind: 'inner', [
          command == r'\ket' ? const Sign('∣', 'ord') : const Sign('⟨', 'open'), inside, command == r'\bra' ? const Sign('∣', 'ord') : const Sign('⟩', 'close'),
        ])];
      case r'\Bra' || r'\Ket':
        return [Fenced(command == r'\Bra' ? '⟨' : '∣', _partsOf(_argument()), command == r'\Bra' ? '∣' : '⟩')];
      case r'\Braket' || r'\Set' || r'\set':
        return _barred(command);
      case r'\sqrt':
        final index = _option();
        return [Root(_argument(), index)];
      case r'\left':
        final left = _delimiter(), parts = _list();
        if (!_skip(r'\right')) throw _peek() == null ? const Mistake(r'\left has no \right') : _notDone;
        return [Fenced(left, parts, _delimiter())];
      case r'\middle':
        return [Middle(_delimiter())];
      case r'\operatorname' || r'\operatornamewithlimits' || r'\mathop':
        final isStar = command == r'\operatorname' && _skip('*');
        final hasLimits = isStar || command == r'\operatornamewithlimits';
        final parts = _partsOf(_argument());
        return [Operator(parts: command == r'\mathop' ? parts : [Fonted('name', parts)], hasLimits: hasLimits)];
      case r'\overline' || r'\underline':
        return [Line(_argument(), isOver: command == r'\overline')];
      case r'\overbrace' || r'\underbrace':
        return [Brace(_argument(), isOver: command == r'\overbrace')];
      case r'\overset' || r'\underset' || r'\stackrel':
        final script = _argument(), base = _argument();
        final stacked = Scripts(
          Operator(parts: _partsOf(base), hasLimits: true, isAlways: true, isShifted: false),
          above: command == r'\underset' ? null : script, below: command == r'\underset' ? script : null,
        );
        return [Group([stacked], kind: command == r'\stackrel' ? 'rel' : _kindOf(base))];
      case r'\substack':
        if (!_skip('{')) throw _notDone;
        final grid = _rows((rows, gaps, lines) => Grid(rows: rows, columns: const [(side: 'c', before: 0, after: 0)], gaps: gaps, level: 2, stretch: 0.5));
        if (!_skip('}')) throw _notDone;
        return [grid];
      case r'\begin':
        return [_begin(_raw())];
      case r'\boxed' || r'\fbox':
        return [Boxed(command == r'\boxed' ? Styled(0, _partsOf(_argument())) : _wordsOnly())];
      case r'\colorbox':
        return [Boxed(isFramed: false, isFilled: true, fill: _colour(_raw()), _wordsOnly())];
      case r'\fcolorbox':
        final frame = _colour(_raw()), fill = _colour(_raw());
        return [Boxed(isFilled: true, frame: frame, fill: fill, _wordsOnly())];
      case r'\cancel' || r'\bcancel' || r'\xcancel' || r'\sout':
        return [Struck(const {r'\cancel': '/', r'\bcancel': r'\', r'\xcancel': 'x'}[command] ?? '-', _argument())];
      case r'\rule':
        final shift = _size();
        return [Bar(_spaceHere(), _spaceHere(), shift)];
      case r'\smash':
        final sides = RegExp(r'\s*\[\s*([^\]]*?)\s*\]').matchAsPrefix(text, at);
        if (sides != null) at = sides.end;
        // With another letter, nothing is taken away.
        final said = sides?[1] ?? 'tb', isKnown = RegExp(r'^[tb]*$').hasMatch(said);
        return [Smashed(_argument(), hasHeight: !isKnown || !said.contains('t'), hasDepth: !isKnown || !said.contains('b'))];
      case r'\tag':
        final isAlone = _skip('*'), words = _words();
        if (_tag != null) throw const Mistake('it has two tags');
        const open = Sign('(', 'ord', isWord: true), close = Sign(')', 'ord', isWord: true);
        _tag = Words(r'\text', isAlone ? words : [open, ...words, close]);
        _hasTags = true;
        return const [];
      case r'\underbar':
        return [Line(Words(r'\text', _words()), isOver: false)];
      case r'\textcolor':
        final colour = _colour(_raw());
        return [Coloured(colour, _partsOf(_argument()))];
      case r'\phantom' || r'\hphantom' || r'\vphantom':
        return [Phantom(_partsOf(_argument()), hasWidth: command != r'\vphantom', hasHeight: command != r'\hphantom')];
      case r'\mathllap' || r'\mathrlap' || r'\mathclap' || r'\llap' || r'\rlap' || r'\clap':
        return [Lap(command[command.length - 4], _argument())];
      case r'\mathchoice':
        return [Choice([for (var i = 0; i < 4; i++) _argument()])];
      case r'\hspace' || r'\hskip' || r'\kern' || r'\mkern' || r'\mskip':
        _skip('*');
        return [_spaceHere()];
      case r'\pmod' || r'\mod' || r'\pod':
        final parts = _partsOf(_argument());
        const mod = Fonted('Main-Regular', [Sign('m', 'letter'), Sign('o', 'letter'), Sign('d', 'letter')]);
        return [
          Choice([const Space(18, 'mu', canBreak: true), for (var i = 0; i < 3; i++) Space(command == r'\mod' ? 12 : 8, 'mu', canBreak: true)]),
          if (command == r'\mod') ...[mod, const Space(3, 'mu'), const Space(3, 'mu'), ...parts] else ...[
            const Sign('(', 'open'), if (command == r'\pmod') ...[mod, const Space(6, 'mu')], ...parts, const Sign(')', 'close'),
          ],
        ];
      case r'\not':
        // Its sign has no width, so that what follows is drawn over it.
        return [const Sign('\ue020', 'rel')];
      case r'\dots' || r'\dotsc' || r'\dotsb' || r'\dotso' || r'\ldots' || r'\cdots':
        return _dots(command);
      case r'\vdots':
        return [const Group([Sign('⋮', 'ord'), Strut(1.5)])];
      case r'\ ' || r'\space' || r'\nobreakspace':
        return [const Space(0.25, 'em')];
      case r'\allowbreak':
        return [const Space(0, 'em', canBreak: true)];
      case r'\relax' || r'\nobreak' || r'\nonumber' || r'\notag':
        return const [];
      case r'\(' || r'\)' || r'\[' || r'\]':
        throw Mistake('$command cannot stand there');
      default:
        throw Mistake('$command is not known');
    }
  }

  List<Node> _dots(String command) {
    final next = _peek();
    final known = signs[next];
    final isHigh = command == r'\cdots' || command == r'\dotsb' ||
        command == r'\dots' && next != ':' &&
            (known?.kind == 'bin' || known?.kind == 'rel' || _beforeDots.contains(next) || longArrows.contains(next));
    final isIntegral = command == r'\dots' && (operators[next]?.hasLimits == false);
    return [
      if (isIntegral) const Space(-3, 'mu'),
      Sign(isHigh || isIntegral ? '⋯' : '…', 'inner'),
      if (known?.kind == 'close' || const {r'\right', ';', '.'}.contains(next) || next == ',' && command != r'\dotsc' && command != r'\dots')
        const Space(3, 'mu'),
    ];
  }

  static String _kindOf(Node node) => switch (node) {
    Sign(:final kind) when kind == 'bin' || kind == 'rel' => kind,
    Group(kind: 'ord', :final parts) when parts.length == 1 => _kindOf(parts.single),
    Group(:final kind) when kind == 'bin' || kind == 'rel' => kind,
    _ => 'ord',
  };

  // ---- Words.

  /// As large in a script as anywhere else.
  Node _wordsOnly() => Styled(1, [Words(r'\text', _words())]);

  /// Commands that words can have too.
  static const _inWords = {r'\fbox', r'\colorbox', r'\fcolorbox', r'\rule'};

  List<Node> _words() {
    if (!_skip('{')) return [Sign(_take(), 'ord', isWord: true)];
    if (++depth > _deepest) throw const Mistake('it is too deep');
    final parts = _wordsHere();
    if (at >= text.length) throw _notDone;
    at++;
    depth--;
    return parts;
  }

  static final _spaces = RegExp(r'\s+'), _joined = RegExp("---|--|``|''|[`']");
  static const _joins = {'---': '—', '--': '–', '``': '“', "''": '”', '`': '‘', "'": '’'};

  List<Node> _wordsHere() {
    final parts = <Node>[];
    void add(String letter) => parts.add(Sign(letter, 'ord', isWord: true));
    while (at < text.length && text[at] != '}') {
      if (_spaces.matchAsPrefix(text, at) case final spaces?) {
        at = spaces.end;
        add(' ');
        continue;
      }
      if (_joined.matchAsPrefix(text, at) case final joined?) {
        at = joined.end;
        add(_joins[joined[0]]!);
        continue;
      }
      final piece = _take(inWords: true);
      if (piece == '{') {
        if (++depth > _deepest) throw const Mistake('it is too deep');
        parts.addAll(_wordsHere());
        if (at >= text.length) throw _notDone;
        at++;
        depth--;
      } else if (piece == r'$' || piece == r'\(') {
        parts.add(Styled(1, _list()));
        if (!_skip(piece == r'$' ? r'$' : r'\)')) throw _notDone;
      } else if (piece == '~' || piece == r'\ ') {
        add(' ');
      } else if (wordFonts.contains(piece)) {
        parts.add(Words(piece, _words()));
      } else if (_inWords.contains(piece)) {
        parts.addAll(_other(piece));
      } else if (piece == r'\sout') {
        parts.add(Struck('-', Group(_words())));
      } else if (_sizes[piece] case final size?) {
        at = _afterSpaces(at);
        if (++depth > _deepest) throw const Mistake('it is too deep');
        parts.add(Sized(size, _wordsHere()));
        depth--;
      } else if (wordSigns[piece] case final sign?) {
        if (RegExp(r'[a-zA-Z]$').hasMatch(piece)) at = _afterSpaces(at);
        add(sign);
      } else if (!piece.startsWith(r'\')) {
        if (const {'_', '^', '&', '#', r'$'}.contains(piece)) throw Mistake('$piece needs a \\ before it in words');
        add(piece);
      } else if (shorts[piece]?.startsWith(RegExp(r'\\(hskip|mskip)')) ?? false) {
        parts.addAll(_Reader(shorts[piece]!, depth + 1).all());
      } else if (piece == r'\hspace' || piece == r'\kern') {
        parts.add(_spaceHere());
      } else {
        throw Mistake(signs.containsKey(piece) || shorts.containsKey(piece) ? '$piece cannot stand in words' : '$piece is not known');
      }
    }
    return parts;
  }

  // ---- Rows and columns.

  /// Each row can have a tag of its own if it gets `tags`.
  Grid _rows(Grid Function(List<List<List<Node>>> rows, List<Space?> gaps, List<List<bool>> lines) grid, {List<Words?>? tags}) {
    if (++depth > _deepest) throw const Mistake('it is too deep');
    final rows = <List<List<Node>>>[], gaps = <Space?>[], lines = <List<bool>>[];
    List<bool> linesHere() => [for (var next = _peek(); next == r'\hline' || next == r'\hdashline'; next = _peek()) _take() == r'\hdashline'];

    lines.add(linesHere());
    var row = <List<Node>>[];
    while (true) {
      row.add(_list(isCell: true));
      if (_skip('&')) continue;
      rows.add(row);
      if (tags != null) {
        tags.add(_tag);
        _tag = null;
      }
      if (_skip(r'\\') || _skip(r'\cr')) {
        gaps.add(_size());
        lines.add(linesHere());
        row = [];
        continue;
      }
      gaps.add(null);
      break;
    }
    // A last row with nothing in it is only the end of the one before.
    if (rows.length > 1 && rows.last.length == 1 && rows.last.single.isEmpty && tags?.last == null) {
      rows.removeLast();
      gaps.removeLast();
    } else {
      lines.add(const []);
    }
    depth--;
    return grid(rows, gaps, lines);
  }

  static const _brackets = {'matrix': ('', ''), 'pmatrix': ('(', ')'), 'bmatrix': ('[', ']'), 'Bmatrix': ('{', '}'), 'vmatrix': ('∣', '∣'),
      'Vmatrix': ('∥', '∥')};

  Node _begin(String name) {
    final Node node;
    final plain = name.replaceFirst('*', '');
    // In another part, a tag is one of the whole equation.
    final tags = const {'align', 'alignat', 'gather', 'equation'}.contains(plain) && depth == 1 ? <Words?>[] : null;
    if (_brackets[plain] case (final left, final right)?) {
      final side = name.endsWith('*') && _peek() == '[' ? _placeOf() : 'c';
      final grid = _rows((rows, gaps, lines) => Grid(
        rows: rows, gaps: gaps, lines: lines, level: 1,
        columns: [for (var i = 0; i < _width(rows); i++) (side: side, before: i == 0 ? 0 : null, after: i == _width(rows) - 1 ? 0 : null)],
      ));
      node = plain == 'matrix' ? grid : Fenced(left, [grid], right);
    } else {
      switch (plain) {
        case 'array' || 'darray':
          final spec = _raw().replaceAll(' ', '');
          final columns = <Column>[], bars = <int, List<bool>>{};
          for (final letter in spec.split('')) {
            if (letter == '|' || letter == ':') {
              (bars[columns.length] ??= []).add(letter == ':');
            } else if (const {'l', 'c', 'r'}.contains(letter)) {
              columns.add((side: letter, before: null, after: null));
            } else {
              throw Mistake('$letter is not a way to place a column');
            }
          }
          node = _rows((rows, gaps, lines) {
            if (_width(rows) > columns.length) throw const Mistake('a row has more columns than the array');
            return Grid(rows: rows, columns: columns, gaps: gaps, lines: lines, bars: bars, level: plain == 'array' ? 1 : 0, hasSides: true);
          });
        case 'smallmatrix':
          node = _rows((rows, gaps, lines) => Grid(
            rows: rows, gaps: gaps, lines: lines, level: 2, stretch: 0.5, isSmall: true,
            columns: [for (var i = 0; i < _width(rows); i++) (side: 'c', before: i == 0 ? 0 : null, after: i == _width(rows) - 1 ? 0 : null)],
          ));
        case 'cases' || 'dcases' || 'rcases' || 'drcases':
          final grid = _rows((rows, gaps, lines) => Grid(
            rows: rows, gaps: gaps, lines: lines, level: plain.startsWith('d') ? 0 : 1, stretch: 1.2,
            columns: const [(side: 'l', before: 0, after: 1), (side: 'l', before: 0, after: 0)],
          ));
          node = plain.contains('r') ? Fenced('', [grid], '}') : Fenced('{', [grid], '');
        case 'aligned' || 'align' || 'split' || 'alignedat' || 'alignat':
          final isAt = plain.endsWith('at');
          if (isAt) _raw();
          node = _rows((rows, gaps, lines) => Grid(
            // The empty group gives a sign such as = its space.
            rows: [for (final row in rows) [for (final (i, cell) in row.indexed) i.isOdd ? [const Group([]), ...cell] : cell]],
            gaps: gaps, lines: lines, level: 0, isLoose: true,
            columns: [for (var i = 0; i < _width(rows); i++) (side: i.isOdd ? 'l' : 'r', before: i.isEven && i > 0 && !isAt ? 1 : 0, after: 0)],
            tags: tags ?? const [],
          ), tags: tags);
        case 'gathered' || 'gather' || 'equation':
          node = _rows((rows, gaps, lines) {
            if (_width(rows) > 1) throw const Mistake('& cannot stand there');
            return Grid(rows: rows, gaps: gaps, lines: lines, level: 0, isLoose: plain != 'equation', columns: const [(side: 'c', before: 0, after: 0)], tags: tags ?? const []);
          }, tags: tags);
        default:
          throw Mistake('\\begin{$name} is not known');
      }
    }
    if (_peek() == null || !_skip(r'\end')) throw _peek() == null ? _notDone : Mistake('${_peek()} cannot stand there');
    final end = _raw();
    if (end != name) throw Mistake('\\begin{$name} ends with \\end{$end}');
    return node;
  }

  static int _width(List<List<List<Node>>> rows) => rows.fold(0, (most, row) => row.length > most ? row.length : most);

  String _placeOf() {
    final match = RegExp(r'\s*\[\s*([lcr])\s*\]').matchAsPrefix(text, at);
    if (match == null) throw const Mistake('a column can only be l, c or r');
    at = match.end;
    return match[1]!;
  }
}
