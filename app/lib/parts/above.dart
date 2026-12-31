// What lies above the page: open lists, menus and small windows. They have in common where they
// go, what they look like, and that they go away as soon as somebody does something else.

import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../look/colours.dart';
import '../look/theme.dart';
import '../look/wear.dart';

/// Shows `above` over everything while it is open. `child` is what stands in the page, mostly the
/// button that opens it.
class Above extends StatefulWidget {
  const Above({
    super.key, required this.isOpen, required this.opener, required this.above, required this.place, required this.onAway, this.follows = false,
    this.isFirm = false, this.isOpenerPart = true, this.child = const SizedBox.shrink(),
  });

  final bool isOpen;

  /// Belongs to what opened it. It says where that is, and gets the keyboard back.
  final FocusNode opener;
  final WidgetBuilder above;

  /// Where it goes, by where what opened it is in the window. Asked again when that changed.
  final SingleChildLayoutDelegate Function(Rect opener) place;

  /// After a click elsewhere, or when what opened it moves away from it.
  final VoidCallback onAway;

  /// It goes along when the page scrolls.
  final bool follows;

  /// Only a click elsewhere takes it away, but not the wheel or another size of the window.
  final bool isFirm;

  /// A click on what opened it is none elsewhere, because that closes it by itself.
  final bool isOpenerPart;
  final Widget child;

  static int _open = 0;

  /// Whether one of them is open anywhere.
  static bool get isAnyOpen => _open > 0;

  /// Whether what this node belongs to is still there.
  static bool isThere(FocusNode opener) => opener.context?.mounted ?? false;

  /// Where that is in the window. Only while widgets are built or later, and not while they get
  /// their sizes.
  static Rect rectOf(FocusNode opener) {
    final box = isThere(opener) ? opener.context!.findRenderObject() : null;
    return box is RenderBox && box.attached && box.hasSize ? MatrixUtils.transformRect(box.getTransformTo(null), Offset.zero & box.size) : Rect.zero;
  }

  @override
  State<Above> createState() => _AboveState();
}

class _AboveState extends State<Above> with WidgetsBindingObserver {
  final _place = GlobalKey();
  var _portal = OverlayPortalController();

  /// Where what opened it was when this was built.
  Rect _around = Rect.zero;

  /// Those that opened from within this one belong to it.
  final _inner = <_AboveState>{};
  _AboveState? _outer;
  final _scrolls = <ScrollPosition>[];
  bool _hears = false;

  @override
  void initState() {
    super.initState();
    _outer = context.findAncestorStateOfType<_AboveState>()?.._inner.add(this);
    if (widget.isOpen) _open();
  }

  @override
  void didUpdateWidget(Above old) {
    super.didUpdateWidget(old);
    if (widget.isOpen == _hears) return;
    widget.isOpen ? _open() : _close();
  }

  void _open() {
    _hears = true;
    Above._open++;
    // A new one, because one that is in use may not be told while widgets are built.
    _portal = OverlayPortalController()..show();
    GestureBinding.instance.pointerRouter.addGlobalRoute(_hear);
    WidgetsBinding.instance.addObserver(this);
    // What opened it can be built in the same moment.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_hears || !Above.isThere(widget.opener)) return;
      ScrollableState? around(BuildContext? context) => context?.findAncestorStateOfType<ScrollableState>();
      for (var one = around(widget.opener.context); one != null; one = around(one.context)) {
        _scrolls.add(one.position..addListener(_onScroll));
      }
    });
  }

  void _stop() {
    _hears = false;
    Above._open--;
    GestureBinding.instance.pointerRouter.removeGlobalRoute(_hear);
    WidgetsBinding.instance.removeObserver(this);
    for (final one in _scrolls) {
      one.removeListener(_onScroll);
    }
    _scrolls.clear();
  }

  /// Nothing shows at once, and its place goes after the frame.
  void _close() {
    _stop();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && !_hears) _portal.hide();
    });
  }

  @override
  void dispose() {
    if (_hears) _stop();
    _outer?._inner.remove(this);
    super.dispose();
  }

  void _hear(PointerEvent event) {
    final isWheel = event is PointerScrollEvent || event is PointerPanZoomStartEvent;
    if (event is! PointerDownEvent && (!isWheel || widget.isFirm)) return;
    if (!_holds(event.position) && !(widget.isOpenerPart && _isOnOpener(event.position))) widget.onAway();
  }

  bool _holds(Offset at) {
    final box = _place.currentContext?.findRenderObject();
    if (_hears && box is RenderBox && box.hasSize && box.size.contains(box.globalToLocal(at))) return true;
    return _inner.any((one) => one._holds(at));
  }

  bool _isOnOpener(Offset at) => Above.rectOf(widget.opener).contains(at);

  void _onScroll() {
    if (!mounted || widget.isFirm) return;
    if (!widget.follows) return widget.onAway();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_hears) return;
      // Beside a button that is not there any more, it would say something about nothing.
      Above.isThere(widget.opener) ? setState(() {}) : widget.onAway();
    });
  }

  @override
  void didChangeMetrics() {
    if (!widget.isFirm) widget.onAway();
  }

  @override
  Widget build(BuildContext context) => OverlayPortal(
    controller: _portal, overlayLocation: OverlayChildLocation.rootOverlay, child: widget.child,
    overlayChildBuilder: (context) {
      if (!_hears) return const SizedBox();
      _around = Above.rectOf(widget.opener);
      WidgetsBinding.instance.addPostFrameCallback((_) {
        // What opened it can come in the same frame, or move in it.
        if (mounted && _hears && Above.rectOf(widget.opener) != _around) setState(() {});
      });
      return CustomSingleChildLayout(delegate: widget.place(_around), child: KeyedSubtree(key: _place, child: Over(child: SelectionContainer.disabled(child: Builder(builder: widget.above)))));
    },
  );
}

/// Lies above other things. A page that a step made is a window of its own over everything that Flutter
/// draws, so it has to hide while one of these is on it (`viewer/shown_page.dart`). `Above` has it already.
class Over extends SingleChildRenderObjectWidget {
  const Over({super.key, required Widget super.child});

  static final _all = <_RenderOver>{};

  /// Whether one of them covers something of `area`, which belongs to `under`. Those around `under` do not
  /// count, because it stands in them. Only after a frame, when all have their places.
  static bool covers(Rect area, RenderObject under) {
    if (_all.isEmpty || area.isEmpty) return false;
    final around = <RenderObject>{for (RenderObject? one = under; one != null; one = one.parent) one};
    return _all.any((one) => !around.contains(one) && one.hasSize && !one.size.isEmpty && !seenOf(one).intersect(area).isEmpty);
  }

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderOver();
}

class _RenderOver extends RenderProxyBox {
  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    Over._all.add(this);
  }

  @override
  void detach() {
    Over._all.remove(this);
    super.detach();
  }
}

/// How much of `box` its surroundings let through, in the window. Empty if nothing of it is drawn.
Rect seenOf(RenderBox box) {
  var seen = MatrixUtils.transformRect(box.getTransformTo(null), Offset.zero & box.size);
  for (RenderObject child = box; child.parent != null; child = child.parent!) {
    final parent = child.parent!;
    if (!parent.paintsChild(child)) return Rect.zero;
    if (parent.describeApproximatePaintClip(child) case final clip?) seen = seen.intersect(MatrixUtils.transformRect(parent.getTransformTo(null), clip));
  }
  return seen.width > 0 && seen.height > 0 ? seen : Rect.zero;
}

/// The shadow of something that lies `down` above the rest. `blur` is as in CSS.
BoxShadow shadowOf(Colours colours, {double down = 6, double blur = 18}) =>
    BoxShadow(color: colours.shadow, offset: Offset(0, down), blurRadius: (blur / 2 - 0.5) * sqrt(3));

/// The panel that all of them are, with words as in the page.
class Raised extends StatelessWidget {
  const Raised({super.key, required this.child, this.round = Shapes.roundPanel});
  final Widget child;
  final double round;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Container(
      decoration: BoxDecoration(
        color: colours.card, border: Border.all(color: colours.tagEdge, width: Shapes.line), borderRadius: BorderRadius.circular(round),
        boxShadow: [shadowOf(colours)],
      ),
      child: DefaultTextStyle(
        style: look.words(size: Fonts.calm, line: Fonts.line),
        child: ClipRRect(borderRadius: BorderRadius.circular(round - Shapes.line), child: child),
      ),
    );
  }
}

/// What can be seen of the place that `opener` stands in.
Rect areaOf(FocusNode opener, Size window) {
  var area = Offset.zero & window;
  for (var one = opener.context?.findRenderObject(); one?.parent != null; one = one.parent) {
    final parent = one!.parent!, clip = parent.describeApproximatePaintClip(one);
    if (clip != null && clip.isFinite) area = area.intersect(MatrixUtils.transformRect(parent.getTransformTo(null), clip));
  }
  return area.width > 0 && area.height > 0 ? area : Offset.zero & window;
}
