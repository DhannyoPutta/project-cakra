// The branches, one row for each. Only those that show are painted, and read.

import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/finding.dart' show paintPlace;
import '../../parts/press.dart' show RingPainter;
import '../../parts/scrolled.dart' show Barred, Note;
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import 'nodes.dart';
import 'tree_lens.dart';

class TreeView extends StatefulWidget {
  const TreeView(this.lens, {super.key});
  final TreeLens lens;

  @override
  State<TreeView> createState() => _TreeViewState();
}

const _high = 22.0, _side = 18.0;

class _TreeViewState extends State<TreeView> {
  final _way = ScrollController(), _focus = FocusNode();
  bool _isRinged = false;
  double _room = 0;
  final _across = ValueNotifier(0.0);

  TreeLens get _lens => widget.lens;

  @override
  void initState() {
    super.initState();
    _way.addListener(_seen);
    _lens.bring.addListener(_bring);
  }

  @override
  void didUpdateWidget(TreeView old) {
    super.didUpdateWidget(old);
    if (old.lens == _lens) return;
    old.lens.bring.removeListener(_bring);
    _lens.bring.addListener(_bring);
  }

  @override
  void dispose() {
    _lens.bring.removeListener(_bring);
    _way.dispose();
    _focus.dispose();
    _across.dispose();
    super.dispose();
  }

  double get _top => _way.hasClients ? _way.offset : 0;

  void _seen() => _lens.sees([for (final (:node, y: _) in _rowsIn(_lens, _top, _room)) node]);

  /// After the rows are laid out, because the one that somebody wants can be new.
  void _bring() => WidgetsBinding.instance.addPostFrameCallback((_) {
    final row = _lens.bring.value;
    if (row == null || !mounted || !_way.hasClients) return;
    final at = row * _high, now = _way.offset;
    // From far away it comes to the middle, with what is around it.
    final isNear = at > now - 2 * _high && at < now + _room + 2 * _high;
    final to = isNear ? (at < now ? at : max(now, at + _high - _room)) : at - _room / 3;
    _way.jumpTo(to.clamp(0, max(0, _lens.rows * _high - _room)));
    _lens.bring.value = null;
    _seen();
  });

  void _onDown(PointerDownEvent event) {
    if (event.buttons != kPrimaryButton) return;
    _focus.requestFocus();
    final row = event.localPosition.dy ~/ _high;
    if (row >= _lens.rows) return;
    final node = _lens.root.inRow(row + 1), x = event.localPosition.dx + _across.value - _left(node), isAgain = node == _lens.node;
    if (x < 0 && x > -_side - Gaps.xs) return _lens.open(node, !node.isOpen);
    _lens.pick(node);
    // Whoever clicks once more on the same one wants to see what is in it.
    if (isAgain) _lens.open(node, !node.isOpen);
  }

  void _onSignal(PointerSignalEvent event) {
    if (event is! PointerScrollEvent) return;
    final isAside = HardwareKeyboard.instance.isShiftPressed, by = isAside ? event.scrollDelta.dy + event.scrollDelta.dx : event.scrollDelta.dx;
    if (by == 0) return;
    GestureBinding.instance.pointerSignalResolver.register(event, (_) => _across.value = max(0, _across.value + by));
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent || _lens.rows == 0) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance;
    if (keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final node = _lens.node, first = (_top / _high).ceil(), at = node == null ? first - 1 : node.row - 1, page = max(1, _room ~/ _high - 1);
    void go(int row) => _lens.pick(_lens.root.inRow(row.clamp(0, _lens.rows - 1) + 1), isShown: true);
    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowDown: go(at + 1);
      case LogicalKeyboardKey.arrowUp: go(at - 1);
      case LogicalKeyboardKey.pageDown: go(at + page);
      case LogicalKeyboardKey.pageUp: go(at - page);
      case LogicalKeyboardKey.home: go(0);
      case LogicalKeyboardKey.end: go(_lens.rows - 1);
      case LogicalKeyboardKey.arrowRight when node != null: node.isOpen || !node.isBranch ? go(at + 1) : _lens.open(node, true);
      case LogicalKeyboardKey.arrowLeft when node != null: node.isOpen ? _lens.open(node, false) : node.parent!.parent == null ? null : _lens.pick(node.parent, isShown: true);
      case LogicalKeyboardKey.enter || LogicalKeyboardKey.space when node != null: _lens.open(node, !node.isOpen);
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), lens = _lens;
    Widget only(Widget child) => Padding(padding: const EdgeInsets.all(Gaps.l), child: Align(alignment: Alignment.topLeft, child: child));
    if (lens.trouble case final trouble?) return only(Note(sentence(large(trouble))));
    if (lens.asks case final asks?) return only(MayRead(asks: asks, does: 'Look through it', onYes: lens.sayYes));
    if (lens.rows == 0) return only(Note(lens.fields.isEmpty ? 'Reading it…' : 'There is nothing in this file.'));
    return LayoutBuilder(builder: (context, box) {
      _room = box.maxHeight;
      WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _seen() : null);
      final node = lens.node;
      return Semantics(
        container: true, label: 'The branches of ${lens.thing.called}', value: [lens.words, if (node != null) 'Picked: ${node.path}, ${wordsFor(node)}'].join('. '),
        hint: 'Up and down go from row to row, right opens and left closes',
        child: Focus(
          focusNode: _focus, autofocus: true, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
          child: CustomPaint(
            foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: Shapes.roundPanel, away: -Shapes.focus) : null,
            child: Barred(_way, child: Stack(children: [
              Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _TreePainter(lens, look, _way, _across)))),
              Positioned.fill(child: SingleChildScrollView(controller: _way, primary: false, child: Listener(
                behavior: HitTestBehavior.opaque, onPointerDown: _onDown, onPointerSignal: _onSignal,
                child: SizedBox(width: double.infinity, height: max(box.maxHeight, lens.rows * _high + Gaps.s)),
              ))),
            ])),
          ),
        ),
      );
    });
  }
}

double _left(Node node) => Gaps.m + _side + node.deep * _side;

Iterable<({Node node, double y})> _rowsIn(TreeLens lens, double top, double room) sync* {
  for (var row = max(0, top ~/ _high); row < lens.rows && row * _high < top + room; row++) {
    yield (node: lens.root.inRow(row + 1), y: row * _high - top);
  }
}

/// What stands behind the name of a value.
String wordsFor(Node node) => [for (final one in piecesFor(node)) one.words].join();

/// The same in pieces: what is a value in it, and what only says how it goes on. A closed branch shows
/// the first ones in it, or a list of many would be the same line again and again.
List<({String words, bool isValue})> piecesFor(Node node) {
  final first = node.isOpen ? const <Never>[] : node.first;
  final many = switch (node.kind) {
    'list' => node.count == 0 ? 'an empty list' : '${inGroups(node.count)} in a list',
    'object' => node.count == 0 ? 'no fields' : '${inGroups(node.count)} ${node.count == 1 ? 'field' : 'fields'}',
    _ => null,
  };
  if (many == null) return [(words: _wordsOf(node.kind, node.words, isCut: node.isCut), isValue: true)];
  return [
    if (node.kind == 'list' || first.isEmpty) (words: first.isEmpty ? many : '$many: ', isValue: false),
    for (final (i, one) in first.indexed) ...[
      if (i > 0) (words: ', ', isValue: false),
      if (one.key != null) (words: '${one.key}: ', isValue: false),
      switch (one.kind) {
        'list' => (words: '[${one.count}]', isValue: false),
        'object' => (words: '{${one.count}}', isValue: false),
        _ => (words: _wordsOf(one.kind, one.words, isCut: one.isCut, isShort: true), isValue: true),
      },
    ],
    if (first.isNotEmpty && first.length < node.count) (words: ', …', isValue: false),
  ];
}

String _wordsOf(String kind, String words, {required bool isCut, bool isShort = false}) => switch (kind) {
  '' => '…',
  'text' when isShort => '${words.replaceAll('\n', '↵')}${isCut ? ' …' : ''}',
  'text' => '"${words.replaceAll('\n', '↵')}${isCut ? ' …' : ''}"',
  'yes_no' => words == 'true' ? 'yes' : 'no',
  'null' => 'nothing',
  'broken' => 'This line is no JSON: $words.',
  _ => words,
};

class _TreePainter extends CustomPainter {
  _TreePainter(this.lens, this.look, this.way, this.across) : super(repaint: Listenable.merge([way, across]));
  final TreeLens lens;
  final Look look;
  final ScrollController way;
  final ValueNotifier<double> across;

  @override
  void paint(Canvas canvas, Size size) {
    final colours = look.colours, isMarked = lens.isMarked, wanted = lens.find.toLowerCase(), picked = lens.node;
    canvas.clipRect(Offset.zero & size);
    final guide = Paint()..color = colours.edge, arrow = Paint()..color = colours.soft;
    final style = look.words(size: Fonts.point, line: Fonts.line, isCode: true);
    for (final (:node, :y) in _rowsIn(lens, way.hasClients ? way.offset : 0, size.height)) {
      final row = Rect.fromLTWH(0, y, size.width, _high), isPicked = node == picked, left = _left(node) - across.value;
      if (isPicked) {
        canvas.drawRect(row, Paint()..color = colours.picked);
      } else if (isMarked(node)) {
        canvas.drawRect(row, Paint()..color = colours.main.withValues(alpha: 0.12));
        canvas.drawRect(Rect.fromLTWH(0, y, 3, _high), Paint()..color = colours.main);
      }
      for (var deep = 1; deep <= node.deep; deep++) {
        canvas.drawRect(Rect.fromLTWH(Gaps.m + deep * _side - _side / 2 - across.value, y, 1, _high), guide);
      }
      if (node.isBranch && node.count > 0) {
        final x = left - 11, middle = y + _high / 2;
        canvas.drawPath(node.isOpen
            ? (Path()..moveTo(x - 4, middle - 2.5)..lineTo(x + 4, middle - 2.5)..lineTo(x, middle + 3)..close())
            : (Path()..moveTo(x - 2.5, middle - 4)..lineTo(x + 3, middle)..lineTo(x - 2.5, middle + 4)..close()), arrow);
      }
      final name = node.key ?? (node.isInLines ? inGroups(node.number + 1) : node.parent!.parent == null ? null : inGroups(node.number));
      final pieces = piecesFor(node), words = [for (final one in pieces) one.words].join(), colour = switch (node.kind) {
        'text' => colours.codeText, 'number' || 'yes_no' => colours.codeNumber, 'broken' => colours.extreme, 'null' || '' => colours.soft, _ => colours.text,
      };
      final text = TextPainter(maxLines: 1, textDirection: TextDirection.ltr, text: TextSpan(style: style, children: [
        if (name != null) TextSpan(text: '$name  ', style: TextStyle(color: node.key == null ? colours.soft : colours.text)),
        for (final one in pieces) TextSpan(text: one.words, style: TextStyle(color: one.isValue ? colour : colours.soft)),
      ]))..layout();
      final at = Offset(left, y + (_high - text.height) / 2);
      if (wanted.isNotEmpty) {
        final all = '${name == null ? '' : '$name  '}$words'.toLowerCase(), from = all.indexOf(wanted);
        if (from >= 0) {
          for (final box in text.getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: from + wanted.length))) {
            paintPlace(canvas, box.toRect().shift(at), colours, isNow: isPicked);
          }
        }
      }
      text.paint(canvas, at);
      text.dispose();
    }
  }

  @override
  bool shouldRepaint(_TreePainter old) => true;
}
