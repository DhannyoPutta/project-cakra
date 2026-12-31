// A part of the screen that scrolls, down and to the side. The keyboard scrolls it too, and what is
// only text in it can be marked and copied.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'above.dart';
import 'menu.dart';
import 'press.dart';

/// Whether what has the keyboard is typed into, such as a field, the code or the terminal. Then its
/// letters are not for the app.
bool isTyping() {
  final at = FocusManager.instance.primaryFocus?.context;
  if (at == null || !at.mounted) return false;
  bool isIt(Element one) =>
      one is StatefulElement && one.state is TextInputClient && !(one.widget is EditableText && (one.widget as EditableText).readOnly);
  bool isFound = isIt(at as Element);
  at.visitAncestorElements((one) {
    isFound = isFound || isIt(one);
    return !isFound;
  });
  return isFound;
}

class Scrolled extends StatefulWidget {
  const Scrolled({super.key, required this.slivers, this.about, this.padding = around, this.isText = false});

  /// The same around one thing that is as wide as there is room.
  Scrolled.one(Widget child, {Key? key, String? about, EdgeInsets padding = around, bool isText = false})
    : this(key: key, slivers: [SliverToBoxAdapter(child: child)], about: about, padding: padding, isText: isText);

  /// The room that a panel leaves at its edges.
  static const around = EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m);

  final List<Widget> slivers;

  /// What a screen reader calls it.
  final String? about;
  final EdgeInsets padding;

  /// Its words can be marked with the mouse and copied.
  final bool isText;

  static ScrolledState? maybeOf(BuildContext context) => context.findAncestorStateOfType<ScrolledState>();

  /// How high all that shows of it is, without its padding. Whoever asks is built again when it changes.
  static double highOf(BuildContext context) => context.dependOnInheritedWidgetOfExactType<_High>()?.high ?? double.infinity;

  @override
  State<Scrolled> createState() => ScrolledState();
}

class ScrolledState extends State<Scrolled> {
  static const _perKey = 40.0;

  final _down = ScrollController(), _across = ScrollController(), _focus = FocusNode();
  final _isRinged = ValueNotifier(false);

  /// What is marked in a part that draws its words itself, such as a table.
  String? Function()? marked;

  /// Brings the keyboard here, such as from a button that goes away.
  void focus() => _focus.requestFocus();

  @override
  void initState() {
    super.initState();
    _focus.addListener(() => _isRinged.value = _focus.hasPrimaryFocus && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty);
  }

  @override
  void dispose() {
    _down.dispose();
    _across.dispose();
    _focus.dispose();
    _isRinged.dispose();
    super.dispose();
  }

  static void _by(ScrollController way, double far) {
    if (!way.hasClients) return;
    final now = way.position;
    now.jumpTo((now.pixels + far).clamp(now.minScrollExtent, now.maxScrollExtent));
  }

  /// How long it is can only be a guess until its last part is there.
  void _toEnd([int tries = 5]) {
    if (!mounted || !_down.hasClients) return;
    final now = _down.position;
    if (now.pixels >= now.maxScrollExtent || tries == 0) return;
    now.jumpTo(now.maxScrollExtent);
    WidgetsBinding.instance.addPostFrameCallback((_) => _toEnd(tries - 1));
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent || isTyping() || !_down.hasClients) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance, key = event.logicalKey, isAlone = _focus.hasPrimaryFocus;
    if ((keys.isControlPressed || keys.isMetaPressed) && key == LogicalKeyboardKey.keyC) {
      final text = marked?.call();
      if (text == null) return KeyEventResult.ignored;
      Clipboard.setData(ClipboardData(text: text));
      return KeyEventResult.handled;
    }
    if (keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final page = max(_perKey, 0.875 * _down.position.viewportDimension);
    switch (key) {
      case LogicalKeyboardKey.arrowDown:
        _by(_down, _perKey);
      case LogicalKeyboardKey.arrowUp:
        _by(_down, -_perKey);
      case LogicalKeyboardKey.arrowRight:
        _by(_across, _perKey);
      case LogicalKeyboardKey.arrowLeft:
        _by(_across, -_perKey);
      case LogicalKeyboardKey.pageDown:
        _by(_down, page);
      case LogicalKeyboardKey.pageUp:
        _by(_down, -page);
      case LogicalKeyboardKey.space when isAlone:
        _by(_down, keys.isShiftPressed ? -page : page);
      case LogicalKeyboardKey.home when isAlone:
        _by(_down, double.negativeInfinity);
      case LogicalKeyboardKey.end when isAlone:
        _toEnd();
      default:
        return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final Scrolled(:slivers, :about, :padding, :isText) = widget;
    final main = Look.of(context).colours.main;
    Widget all = Barred(_across, axis: Axis.horizontal, child: Barred(_down, child: Sideways(
      controller: _across,
      child: CustomScrollView(controller: _down, primary: false, slivers: [
        for (final (i, one) in slivers.indexed)
          SliverPadding(
            padding: EdgeInsets.fromLTRB(padding.left, i == 0 ? padding.top : 0, padding.right, i == slivers.length - 1 ? padding.bottom : 0), sliver: one,
          ),
      ]),
    )));
    all = isText
        ? DefaultSelectionStyle(
            selectionColor: main.withValues(alpha: 0.4), mouseCursor: SystemMouseCursors.text,
            child: SelectableRegion(focusNode: _focus, selectionControls: _controls, contextMenuBuilder: (_, region) => _TextMenu(region),
                child: all),
          )
        : Focus(focusNode: _focus, child: GestureDetector(excludeFromSemantics: true, onTap: _focus.requestFocus, child: all));
    all = Semantics(
      container: true, explicitChildNodes: true, label: about,
      child: Focus(canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey, child: ListenableBuilder(
        listenable: _isRinged, child: ScrollConfiguration(behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false), child: all),
        builder: (_, child) => CustomPaint(foregroundPainter: _isRinged.value ? RingPainter(main, round: 0, away: -Shapes.focus) : null, child: child),
      )),
    );
    // Only what asks for the height is built again while an edge of the area moves.
    return LayoutBuilder(builder: (_, room) => _High(high: room.maxHeight - padding.vertical, child: all));
  }
}

/// The bar at the side of what scrolls, always there if there is more than what shows.
class Barred extends StatelessWidget {
  const Barred(this.way, {super.key, this.axis = Axis.vertical, required this.child});
  final ScrollController way;
  final Axis axis;
  final Widget child;

  static const _thick = 8.0;

  @override
  Widget build(BuildContext context) => RawScrollbar(
    controller: way, thumbVisibility: true, interactive: true, thickness: _thick, radius: const Radius.circular(_thick / 2), minThumbLength: 24,
    crossAxisMargin: 2, mainAxisMargin: 2, thumbColor: Look.of(context).colours.boxEdge,
    scrollbarOrientation: axis == Axis.horizontal ? ScrollbarOrientation.bottom : ScrollbarOrientation.right,
    notificationPredicate: (news) => news.depth == 0 && news.metrics.axis == axis,
    child: ScrollConfiguration(behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false), child: child),
  );
}

class _High extends InheritedWidget {
  const _High({required this.high, required super.child});
  final double high;

  @override
  bool updateShouldNotify(_High old) => old.high != high;
}

/// Without handles. Flutter shows our menu only for controls of this kind.
class _Controls extends EmptyTextSelectionControls with TextSelectionHandleControls {}

final _controls = _Controls();

/// Behind the right button, for words that can be marked.
class _TextMenu extends StatelessWidget {
  const _TextMenu(this.region);
  final SelectableRegionState region;

  @override
  Widget build(BuildContext context) {
    final words = {ContextMenuButtonType.copy: 'Copy', ContextMenuButtonType.selectAll: 'Select all'};
    return CustomSingleChildLayout(
      delegate: _AtPoint(region.contextMenuAnchors.primaryAnchor),
      child: Raised(child: Padding(padding: const EdgeInsets.all(Gaps.xs), child: IntrinsicWidth(child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min,
        children: [
          for (final item in region.contextMenuButtonItems)
            if (words[item.type] case final words?) Item(words, onPress: () => item.onPressed?.call()),
        ],
      )))),
    );
  }
}

class _AtPoint extends SingleChildLayoutDelegate {
  _AtPoint(this.at);
  final Offset at;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) => room.loosen();

  @override
  Offset getPositionForChild(Size room, Size own) =>
      Offset(at.dx.clamp(0, max(0, room.width - own.width)), at.dy.clamp(0, max(0, room.height - own.height)));

  @override
  bool shouldRelayout(_AtPoint old) => old.at != at;
}

/// Lets what is in it scroll to the side. It stays where it is itself: whoever is too wide, such as
/// a table, says how wide it is, and paints itself moved by `position`.
class Sideways extends StatelessWidget {
  const Sideways({super.key, this.controller, required this.child});
  final ScrollController? controller;
  final Widget child;

  static ScrollPosition? positionOf(BuildContext context) => context.dependOnInheritedWidgetOfExactType<_Side>()?.position;

  @override
  Widget build(BuildContext context) => Scrollable(
    controller: controller, axisDirection: AxisDirection.right, excludeFromSemantics: true,
    viewportBuilder: (_, position) => _SideBox(position: position as ScrollPosition, child: _Side(position: position, child: child)),
  );
}

class _Side extends InheritedWidget {
  const _Side({required this.position, required super.child});
  final ScrollPosition position;

  @override
  bool updateShouldNotify(_Side old) => old.position != position;
}

class _SideBox extends SingleChildRenderObjectWidget {
  const _SideBox({required this.position, required super.child});
  final ScrollPosition position;

  @override
  RenderSideways createRenderObject(BuildContext context) => RenderSideways(position);

  @override
  void updateRenderObject(BuildContext context, RenderSideways renderObject) => renderObject.position = position;
}

class RenderSideways extends RenderProxyBox {
  RenderSideways(this._position);
  ScrollPosition _position;
  final _wides = <RenderObject, double>{};
  bool _isLaying = false;

  /// Known also while only a part of it is laid out.
  double? _own;

  set position(ScrollPosition next) {
    if (next == _position) return;
    _position = next;
    markNeedsLayout();
  }

  /// `one` needs so much width now, or is gone.
  void wide(RenderObject one, double? wide) {
    if (_wides[one] == wide) return;
    wide == null ? _wides.remove(one) : _wides[one] = wide;
    if (!_isLaying && wide != null && _own != null) _apply();
  }

  void _apply() => _position.applyContentDimensions(0, max(0, _wides.values.fold(0.0, max) - _own!));

  @override
  void performLayout() {
    _isLaying = true;
    super.performLayout();
    _isLaying = false;
    _position.applyViewportDimension(_own = size.width);
    _apply();
  }
}

/// A sentence about something that is missing or only a part.
class Note extends StatelessWidget {
  const Note(this.words, {super.key});
  final String words;

  @override
  Widget build(BuildContext context) =>
      Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: Text(words, style: Look.of(context).words(colour: Look.of(context).colours.soft)));
}

TextStyle _printed(BuildContext context, Color? colour) => Look.of(context).words(size: Fonts.point, line: 1.55 * Fonts.point, colour: colour, isCode: true);

/// What a program wrote, line by line, as it did. For a few lines.
class Printed extends StatelessWidget {
  const Printed(this.text, {super.key, this.colour});
  final String text;
  final Color? colour;

  @override
  Widget build(BuildContext context) =>
      Padding(padding: const EdgeInsets.only(bottom: Gaps.s),
          child: SizedBox(width: double.infinity, child: Text(asPrinted(text), style: _printed(context, colour))));
}

/// The same for many lines. Only those that show are drawn.
class PrintedLong extends StatefulWidget {
  const PrintedLong(this.text, {super.key});
  final String text;

  @override
  State<PrintedLong> createState() => _PrintedLongState();
}

class _PrintedLongState extends State<PrintedLong> {
  late List<PartOfText> _parts = partsOf(asPrinted(widget.text));

  @override
  void didUpdateWidget(PrintedLong old) {
    super.didUpdateWidget(old);
    if (old.text != widget.text) _parts = partsOf(asPrinted(widget.text));
  }

  @override
  Widget build(BuildContext context) {
    final style = _printed(context, null);
    return SliverPadding(
      padding: const EdgeInsets.only(bottom: Gaps.s),
      sliver: SliverList.builder(itemCount: _parts.length, itemBuilder: (_, i) => _Part(_parts[i], style: style)),
    );
  }
}

/// With spaces for each tab, which has no width of its own here, and without what only moves a printer.
String asPrinted(String text) {
  final plain = text.replaceAll('\r\n', '\n').replaceAll('\r', '');
  // As in a browser, the last line has an end and is not followed by an empty one.
  final whole = plain.endsWith('\n') ? plain.substring(0, plain.length - 1) : plain;
  if (!whole.contains('\t')) return whole;
  return [
    for (final line in whole.split('\n'))
      line.split('\t').reduce((before, next) => '$before${' ' * (8 - before.length % 8)}$next'),
  ].join('\n');
}

/// `endsLine` is whether a new line begins after it.
typedef PartOfText = ({String text, bool endsLine});

/// Pieces of a few lines each. A line without an end is cut, or all of it would have to be drawn.
List<PartOfText> partsOf(String text) {
  const lines = 40, letters = 4000;
  final parts = <PartOfText>[];
  var start = 0, lineStart = 0, line = 0;
  for (var at = 0; at < text.length; at++) {
    if (text.codeUnitAt(at) == 10) {
      line += 1;
      lineStart = at + 1;
      if (line < lines) continue;
      parts.add((text: text.substring(start, at), endsLine: true));
    } else if (at - lineStart >= letters && (text.codeUnitAt(at) & 0xfc00) != 0xdc00) {
      parts.add((text: text.substring(start, at), endsLine: false));
      start = lineStart = at;
      line = 0;
      continue;
    } else {
      continue;
    }
    start = at + 1;
    line = 0;
  }
  return [...parts, (text: text.substring(start), endsLine: false)];
}

class _Part extends StatefulWidget {
  const _Part(this.part, {required this.style});
  final PartOfText part;
  final TextStyle style;

  @override
  State<_Part> createState() => _PartState();
}

class _PartState extends State<_Part> {
  late final _marked = _Marked(this);

  @override
  void dispose() {
    _marked.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SelectionContainer(delegate: _marked,
      child: SizedBox(width: double.infinity, child: Text(widget.part.text, style: widget.style)));
}

/// Between two parts is the end of a line, which is in neither of them.
class _Marked extends StaticSelectionContainerDelegate {
  _Marked(this.of);
  final _PartState of;

  @override
  SelectedContent? getSelectedContent() {
    final own = super.getSelectedContent();
    final (:text, :endsLine) = of.widget.part;
    return own == null || !endsLine || !text.endsWith(own.plainText) ? own : SelectedContent(plainText: '${own.plainText}\n');
  }
}
