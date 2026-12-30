// The text of a story as it looks. The field holds all letters of the file, so that the cursor, the
// marks, copying and the keys of the system work as in any other field. Letters that nobody
// should see are there too, but take no room, and something else can stand in their place.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'draw.dart';
import 'read.dart' as pieces show read;
import 'read.dart' hide read;

/// How high a line of the story is, as a share of its letters.
const storyLine = 1.6;

/// For screen readers, and so that nothing else is counted: a letter without a width, which also
/// never ends a line.
const _nothing = '\u2060';

/// Only what could change how the others are read. Many languages need the rest.
final _strange = RegExp('[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069\ufeff]');

/// So much is always free at the right of the field, for the cursor (`RenderEditable`).
const forCursor = 2.0;

/// Each setting more costs time for each of them, and a long story has a thousand.
const _tiny = TextStyle(fontSize: 0.0001, color: Color(0x00000000));

const _headings = {'heading-1': Fonts.heading, 'heading-2': Fonts.title, 'heading-3': Fonts.size};

class StoryText extends TextEditingController {
  StoryText(String text, {required this.isValue}) : super.fromValue(TextEditingValue(text: text, selection: const TextSelection.collapsed(offset: 0)));

  /// Whether a step or a result has this name.
  bool Function(String name) isValue;

  /// Gives what stands for an inset. It has to say how high it is by itself.
  late Widget Function(BuildContext context, String key, Inset inset, {required bool isBlock}) stand;

  /// Of an equation between words, as parts of the text. Nothing if it cannot be drawn.
  late List<InlineSpan>? Function(BuildContext context, EquationInset inset) spansOf;

  /// The pointer is on a link now, or on none.
  late ValueChanged<WordsPart?> onLink;

  /// What stands in the text, always the same widgets as long as they are the same insets. With
  /// other ones, all of the text would have to be set again.
  Map<String, Widget> _standing = const {};

  bool _isActive = false;
  String? _of;
  List<Piece> _pieces = const [];
  Range? _chosen;
  Drawing? _drawn;

  /// Whether somebody works in it. Only then the letters around the cursor show as they are.
  bool get isActive => _isActive;
  set isActive(bool isActive) {
    if (isActive == _isActive) return;
    _isActive = isActive;
    notifyListeners();
  }

  /// What is behind the last letter is no place in the text.
  @override
  set value(TextEditingValue next) {
    final most = next.text.length, chosen = next.selection;
    super.value = chosen.start <= most && chosen.end <= most
        ? next
        : next.copyWith(selection: chosen.copyWith(baseOffset: chosen.baseOffset.clamp(0, most), extentOffset: chosen.extentOffset.clamp(0, most)));
  }

  Range get chosen => selection.isValid ? (from: selection.start, to: selection.end) : (from: 0, to: 0);
  List<Piece> get all {
    if (_of != text) {
      _of = text;
      _pieces = pieces.read(text);
      _drawn = null;
    }
    return _pieces;
  }

  Drawing get drawing {
    final read = all, now = _isActive ? chosen : null;
    if (_drawn == null || now != _chosen) {
      _chosen = now;
      _drawn = draw(read, now, isValue);
    }
    return _drawn!;
  }

  /// Something else than the text decides what it looks like, and that is different now.
  void drawAgain() {
    _drawn = null;
    notifyListeners();
  }

  @override
  TextSpan buildTextSpan({required BuildContext context, TextStyle? style, required bool withComposing}) {
    final look = Look.of(context), drawn = drawing, blocks = blocksOf(text, drawn), spans = <InlineSpan>[], composing = withComposing && value.isComposingRangeValid ? value.composing : null;
    var at = 0;
    final before = _standing, now = _standing = {};
    Widget same(String name, Widget Function() make) => now[name] ??= before[name] ?? make();

    // Fewer pieces are faster, so neighbours that look the same become one.
    final letters = StringBuffer();
    TextStyle? looks;
    void end() {
      if (letters.isNotEmpty) spans.add(TextSpan(text: '$letters', style: looks));
      letters.clear();
    }

    void add(String some, TextStyle how) {
      if (!identical(how, looks) && how != looks) end();
      looks = how;
      letters.write(some);
    }

    void addAll(List<InlineSpan> some) {
      end();
      spans.addAll(some);
    }

    /// Its number says where it comes, and its letters what it is.
    String nameOf(String key) => '$key ${text.substring(drawn.insets[key]!.from, drawn.insets[key]!.to)}';

    void hide(int to, {TextStyle how = _tiny}) {
      // Not the ends of lines, or there would be more of them.
      if (at < to) add(text.substring(at, to).replaceAll('\n', _nothing), how);
      at = to > at ? to : at;
    }

    void words(int to, TextStyle how, {WordsPart? link}) {
      void piece(int until, TextStyle how) {
        if (at >= until) return;
        final own = text.substring(at, until);
        void plain(String words, TextStyle how) => link == null
            ? add(words, how) : addAll([TextSpan(text: words, style: how, onEnter: (_) => onLink(link), onExit: (_) => onLink(null))]);
        var from = 0;
        for (final strange in _strange.allMatches(own)) {
          if (strange.start > from) plain(own.substring(from, strange.start), how);
          add('•', how.copyWith(color: look.colours.extreme));
          from = strange.end;
        }
        if (from < own.length) plain(own.substring(from), how);
        at = until;
      }

      // What an input method puts together now.
      if (composing != null && composing.start < to && composing.end > at) {
        piece(composing.start.clamp(at, to), how);
        piece(composing.end.clamp(at, to), how.copyWith(decoration: TextDecoration.underline));
      }
      piece(to, how);
    }

    /// `to` is where the letters end that these stand for. Each takes one letter, and no more.
    void inset(int to, List<InlineSpan> own) {
      final left = to - at - own.length;
      addAll(own);
      if (left > 0) add(_nothing * left, _tiny);
      at = to;
    }

    WidgetSpan block(List<String> keys, {double below = 0}) => WidgetSpan(alignment: PlaceholderAlignment.middle, child: same('$below ${keys.map(nameOf).join('\n')}', () => _Narrower(child: Padding(
      padding: EdgeInsets.only(bottom: below),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [for (final key in keys) _Standing(this, key, isBlock: true)]),
    ))));

    for (var i = 0; i < blocks.length; i++) {
      final Block(:from, :to, :looks, :parts, inset: key) = blocks[i];
      var lineEnd = look.words(line: null).copyWith(height: storyLine);
      if (key != null && from < to) {
        hide(from);
        inset(to, [block([key])]);
      } else if (key != null) {
        // It stands below its text, in place of the end of that line.
        final keys = [key];
        while (i + 1 < blocks.length && blocks[i + 1].from == to && blocks[i + 1].to == to && blocks[i + 1].inset != null) {
          keys.add(blocks[++i].inset!);
        }
        final isBlankNext = to + 1 < text.length && text[to + 1] == '\n';
        addAll([block(keys, below: isBlankNext ? storyLine * Fonts.size : 0)]);
        at = to < text.length ? to + 1 : to;
        continue;
      } else if (looks.contains('rule')) {
        hide(from);
        inset(to, const [WidgetSpan(alignment: PlaceholderAlignment.middle, child: _Rule())]);
      } else {
        lineEnd = _line(blocks[i], look, hide: hide, words: words, inset: inset, sign: (to, sign) {
          add(sign.padRight(to - at, _nothing), lineEnd.copyWith(color: look.colours.soft));
          at = to;
        }, context: context, same: same, nameOf: nameOf);
      }
      hide(to);
      final next = blocks.elementAtOrNull(i + 1);
      if (to >= text.length || (next != null && next.inset != null && next.from == to && next.to == to)) continue;
      add('\n', lineEnd);
      at = to + 1;
    }
    end();
    return TextSpan(style: style, children: spans);
  }

  /// Gives how the end of the line looks, which counts if nothing else is in it.
  TextStyle _line(
    Block line, Look look, {
    required void Function(int to, {TextStyle how}) hide, required void Function(int to, TextStyle how, {WordsPart? link}) words, required void Function(int to, List<InlineSpan> own) inset,
    required void Function(int to, String sign) sign, required BuildContext context, required Widget Function(String name, Widget Function() make) same, required String Function(String key) nameOf,
  }) {
    final Block(:from, :to, :looks, :parts) = line;
    final heading = _headings[looks.where(_headings.containsKey).firstOrNull], isCode = looks.contains('code-block'), isQuote = looks.contains('quote');
    final own = look.words(size: heading ?? (isCode ? Fonts.point : Fonts.size), isCode: isCode).copyWith(
      height: storyLine, fontWeight: heading == null ? null : Fonts.strong, color: isQuote ? look.colours.soft : null, fontStyle: isQuote ? FontStyle.italic : null,
    );
    TextStyle styled(Set<String> some) {
      final isCode = some.contains('code'), isRaw = some.contains('raw');
      var how = own;
      if (isCode || isRaw) how = how.copyWith(fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode, fontSize: Fonts.point, height: own.fontSize! * own.height! / Fonts.point);
      return how.copyWith(
        fontWeight: some.contains('bold') ? Fonts.strong : null, fontStyle: some.contains('italic') ? FontStyle.italic : null,
        color: some.contains('link') ? look.colours.medium : isRaw || some.contains('faint') ? look.colours.soft : null,
        decoration: some.contains('link') ? TextDecoration.underline : null,
      );
    }

    var wasCode = false, place = from;

    /// Code has air at its ends, which the letter beside it makes that nobody sees.
    void gap(int to, {required bool isBefore}) {
      final air = _tiny.copyWith(letterSpacing: Gaps.xs);
      if (wasCode) hide(min(place + 1, to), how: air);
      if (isBefore) hide(max(place, to - 1));
      hide(to, how: isBefore ? air : _tiny);
    }

    for (final part in parts) {
      if (part.to <= place && part.from < place) continue;
      final isOwnCode = part is WordsPart && part.looks.contains('code');
      gap(part.from, isBefore: isOwnCode);
      wasCode = isOwnCode;
      switch (part) {
        case WordsPart(looks: final some, :final address):
          words(part.to, styled(some), link: address == null ? null : part);
        case SignPart(sign: final own):
          sign(part.to, own);
        case InsetPart(:final key):
          final its = drawing.insets[key]!, spans = its is EquationInset ? spansOf(context, its) : null, many = part.to - part.from;
          inset(part.to, spans != null && spans.length <= many ? spans : [WidgetSpan(
            alignment: PlaceholderAlignment.baseline, baseline: TextBaseline.alphabetic, child: same(nameOf(key), () => _Standing(this, key, isBlock: false)),
          )]);
      }
      place = part.to;
    }
    if (wasCode) gap(to, isBefore: false);
    return own;
  }
}

/// Around the text: what the insets are made of, besides the text. With another `what`, they are built again.
class StandsFor extends InheritedWidget {
  const StandsFor({super.key, required this.what, required super.child});
  final Object? what;

  @override
  bool updateShouldNotify(StandsFor old) => old.what != what;
}

class _Standing extends StatelessWidget {
  const _Standing(this.text, this.name, {required this.isBlock});
  final StoryText text;
  final String name;
  final bool isBlock;

  @override
  Widget build(BuildContext context) {
    context.dependOnInheritedWidgetOfExactType<StandsFor>();
    final inset = text.drawing.insets[name];
    return inset == null ? const SizedBox.shrink() : text.stand(context, name, inset, isBlock: isBlock);
  }
}

class _Rule extends StatelessWidget {
  const _Rule();

  @override
  Widget build(BuildContext context) => _Narrower(child: SizedBox(
    height: storyLine * Fonts.size, child: Center(child: Container(height: Shapes.line, color: Look.of(context).colours.edge)),
  ));
}

/// As wide as the text, and a little less: the hidden letters behind a block have to stand in its
/// line, or they would begin another one.
class _Narrower extends SingleChildRenderObjectWidget {
  const _Narrower({required super.child});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderNarrower();
}

class _RenderNarrower extends RenderShiftedBox {
  _RenderNarrower() : super(null);

  BoxConstraints _inside(BoxConstraints limits) => BoxConstraints.tightFor(width: max(0, limits.maxWidth - forCursor - 1));

  @override
  Size computeDryLayout(BoxConstraints constraints) => child!.getDryLayout(_inside(constraints));

  @override
  double? computeDryBaseline(BoxConstraints constraints, TextBaseline baseline) => child!.getDryBaseline(_inside(constraints), baseline);

  @override
  void performLayout() {
    child!.layout(_inside(constraints), parentUsesSize: true);
    size = child!.size;
  }
}
