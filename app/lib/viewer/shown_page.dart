// A page that a step made, in its place among the widgets.
//
// The page is not drawn by Flutter. It lies over everything that Flutter draws in its place, so whatever
// opens a menu or a question there says so with `above`, and the page hides for that time.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import 'viewer.dart';

class ShownPage extends StatefulWidget {
  const ShownPage(this.page, {super.key, required this.name, this.above, this.onBrowser, @visibleForTesting this.open = openViewer});

  /// The bytes of the page, as the core gives them.
  final Uint8List page;

  /// What a screen reader says about the place.
  final String name;

  /// True while something of the app has to be above the page.
  final ValueListenable<bool>? above;

  /// Opens the page in the browser of the user. Without it, there is no button for that.
  final VoidCallback? onBrowser;

  final Viewer? Function(Uint8List page) open;

  @override
  State<ShownPage> createState() => _ShownPageState();
}

/// After this, something is wrong. The first page of a day can take some seconds.
const _patience = Duration(seconds: 25);

class _ShownPageState extends State<ShownPage> {
  final _focus = FocusNode();
  Viewer? _viewer;
  StreamSubscription<String>? _said;
  Timer? _late;
  Placed? _placed;
  bool _isSeen = true, _isWatching = false;

  /// Whether the page itself has the keyboard, and not only its place here. Flutter takes the focus from
  /// everything while another window has it, and gives it back to the same widget after that.
  bool _hasKeys = false;

  /// Where the focus goes when the page has given the keyboard back. Flutter puts it on its first widget then.
  void Function()? _next;

  /// Somebody left the page with Escape, so its place gets the focus back but the page does not.
  bool _isLeft = false;

  /// `opening`, `shown`, `browser` (there is no viewer here), `missing` (no WebView2), `problem` or `ended`.
  String _now = 'opening';

  @override
  void initState() {
    super.initState();
    widget.above?.addListener(_hide);
    _open();
  }

  @override
  void didUpdateWidget(ShownPage old) {
    super.didUpdateWidget(old);
    if (old.above != widget.above) {
      old.above?.removeListener(_hide);
      widget.above?.addListener(_hide);
      _hide();
    }
    if (!identical(old.page, widget.page) && !listEquals(old.page, widget.page)) {
      _close();
      _open();
    }
  }

  @override
  void dispose() {
    widget.above?.removeListener(_hide);
    _close();
    _focus.dispose();
    super.dispose();
  }

  void _open() {
    final viewer = _viewer = widget.open(widget.page);
    _now = viewer == null ? 'browser' : 'opening';
    if (viewer == null) return;
    _placed = null;
    _isSeen = true;
    _said = viewer.said.listen(_hear, onDone: () => _stop('ended'));
    _late = Timer(_patience, () => _stop('problem'));
    _hide();
    if (!_isWatching) {
      _isWatching = true;
      WidgetsBinding.instance.addPostFrameCallback(_follow);
    }
  }

  void _close() {
    _late?.cancel();
    unawaited(_said?.cancel());
    _viewer?.close();
    _viewer = null;
    _next = null;
    _hasKeys = _isLeft = false;
  }

  /// It cannot go on. The words say why.
  void _stop(String how) {
    if (!mounted || _viewer == null) return;
    _close();
    setState(() => _now = how);
  }

  void _again() => setState(_open);

  void _hear(String line) {
    switch (line) {
      case 'shown':
        _late?.cancel();
        setState(() => _now = 'shown');
        if (_focus.hasPrimaryFocus) _give();
      case 'problem missing': _stop('missing');
      case 'focus': _hasKeys = true;
      case 'leave forward': _leave(_focus.nextFocus);
      case 'leave back': _leave(_focus.previousFocus);
      // The place keeps the focus, so that Tab goes on from here.
      case 'leave escape': _leave(() => _isLeft = !_focus.hasPrimaryFocus);
      case 'lost': _lose();
      default: if (line.startsWith('problem')) _stop('problem');
    }
  }

  void _leave(void Function() next) {
    _next = next;
    _viewer?.focus('app');
  }

  void _lose() {
    _hasKeys = false;
    final next = _next;
    _next = null;
    if (next == null) return;
    _focus.requestFocus();
    next();
  }

  void _give() {
    if (_now != 'shown' || _hasKeys || !_isSeen) return;
    _hasKeys = true;
    _viewer?.focus(HardwareKeyboard.instance.isShiftPressed ? 'back' : 'forward');
  }

  void _onFocus(bool has) {
    if (has && !_isLeft && _next == null) _give();
    _isLeft = false;
  }

  void _hide() {
    final isSeen = !(widget.above?.value ?? false);
    if (isSeen == _isSeen) return;
    _isSeen = isSeen;
    _viewer?.show(isSeen);
    if (!isSeen) _hasKeys = false;
  }

  /// After each frame, because what scrolls does not say so to what is in it. It asks for no frame itself.
  void _follow(Duration _) {
    if (!mounted || _viewer == null) {
      _isWatching = false;
      return;
    }
    WidgetsBinding.instance.addPostFrameCallback(_follow);
    final placed = _placeOf(context.findRenderObject(), View.of(context).devicePixelRatio);
    if (placed == null || placed == _placed) return;
    _placed = placed;
    _viewer?.place(placed);
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    final words = switch (_now) {
      'missing' => 'Pages are shown with WebView2 from Microsoft, and this computer does not have it.',
      'browser' => 'This page opens in your browser.',
      'ended' => 'The page has stopped.',
      'problem' => 'The page could not be shown here.',
      _ => null,
    };
    if (words == null) {
      return Focus(
        focusNode: _focus, onFocusChange: _onFocus,
        child: Semantics(label: widget.name, child: ColoredBox(color: look.colours.card, child: Center(child: _now == 'opening' ? Working(colour: look.colours.soft) : const SizedBox.expand()))),
      );
    }
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(Gaps.l),
        child: Column(
          mainAxisSize: MainAxisSize.min, spacing: Gaps.m,
          children: [
            Text(words, textAlign: TextAlign.center, style: look.words(size: Fonts.calm, colour: look.colours.soft)),
            Wrap(
              spacing: Gaps.s, runSpacing: Gaps.s,
              children: [
                if (_now == 'ended' || _now == 'problem') Button('Show it again', onPress: _again),
                if (widget.onBrowser case final open?) Button('Open in the browser', onPress: open, about: 'Open ${widget.name} in the browser'),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// Where this is in the window, and how much of it its surroundings let through. Null while it has no place.
Placed? _placeOf(RenderObject? at, double scale) {
  if (at is! RenderBox || !at.attached || !at.hasSize || at.size.isEmpty) return null;
  final toWindow = at.getTransformTo(null), whole = MatrixUtils.transformRect(toWindow, Offset.zero & at.size);
  var seen = whole;
  for (RenderObject child = at, parent; child.parent != null; child = parent) {
    parent = child.parent!;
    if (!parent.paintsChild(child)) seen = Rect.zero;
    if (parent.describeApproximatePaintClip(child) case final clip?) seen = seen.intersect(MatrixUtils.transformRect(parent.getTransformTo(null), clip));
  }
  if (seen.width <= 0 || seen.height <= 0) seen = Rect.zero;
  Place points(Rect of) => (left: (of.left * scale).round(), top: (of.top * scale).round(), right: (of.right * scale).round(), bottom: (of.bottom * scale).round());
  return (frame: points(seen), page: points(whole), zoom: (whole.width / at.size.width * 1000).round());
}
