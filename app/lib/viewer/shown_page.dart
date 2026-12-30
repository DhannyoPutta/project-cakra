// A page that a step made, in its place among the widgets.
//
// The page is not drawn by Flutter. It is a window of its own over everything that Flutter draws in its
// place. So it hides while something with an `Over` around it is on it, such as an open menu.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/above.dart';
import '../parts/button.dart';
import 'viewer.dart';

class ShownPage extends StatefulWidget {
  const ShownPage(this.page, {super.key, required this.name, this.onBrowser, @visibleForTesting this.open = openViewer});

  /// The bytes of the page, as the core gives them.
  final Uint8List page;

  /// What a screen reader says about the place.
  final String name;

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
  bool _isSeen = true, _isWatching = false, _isVisible = true;
  double _scale = 1;

  /// Whether the page itself has the keyboard, and not only its place here. Flutter takes the focus from
  /// everything while another window has it, and gives it back to the same widget after that.
  bool _hasKeys = false;

  /// Where the focus goes when the page has given the keyboard back. Flutter puts it on its first widget then.
  void Function()? _next;

  /// Somebody left the page with Escape, so its place gets the focus back but the page does not.
  bool _isLeft = false;

  /// `opening`, `shown`, `browser` (there is no viewer here), `missing` (no WebView2), `late`, `problem` or `ended`.
  String _now = 'opening';

  @override
  void initState() {
    super.initState();
    _open();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _isVisible = Visibility.of(context);
    _scale = MediaQuery.devicePixelRatioOf(context);
  }

  @override
  void didUpdateWidget(ShownPage old) {
    super.didUpdateWidget(old);
    if (!identical(old.page, widget.page) && !listEquals(old.page, widget.page)) {
      _close();
      _open();
    }
  }

  @override
  void dispose() {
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
    _late = Timer(_patience, () => _stop('late'));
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

  void _see(bool isSeen) {
    if (isSeen == _isSeen) return;
    _isSeen = isSeen;
    _viewer?.show(isSeen);
    if (!isSeen) _hasKeys = false;
  }

  /// After each frame, because what scrolls does not say so to what is in it, and neither does what opens
  /// above it. It asks for no frame itself.
  void _follow(Duration _) {
    if (!mounted || _viewer == null) {
      _isWatching = false;
      return;
    }
    WidgetsBinding.instance.addPostFrameCallback(_follow);
    final box = context.findRenderObject();
    if (box is! RenderBox || !box.attached || !box.hasSize || box.size.isEmpty) return;
    final seen = _isVisible ? seenOf(box) : Rect.zero, placed = _placeOf(box, seen, _scale);
    if (placed != _placed) {
      _placed = placed;
      _viewer?.place(placed);
    }
    _see(!Over.covers(seen, box));
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    final words = switch (_now) {
      'missing' => 'Pages are shown with WebView2 from Microsoft, and this computer does not have it.',
      'browser' => widget.onBrowser == null ? 'Pages show only in the app for Windows so far.' : 'This page opens in your browser.',
      'ended' => 'The page has stopped.',
      // Mostly a page that keeps the browser counting, such as one with 130,000 boxes inside of each other.
      'late' => 'This page took too long to open, so it was stopped. It may be too large, or its script never ends.',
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
                if (_now case 'ended' || 'late' || 'problem') Button('Show it again', onPress: _again),
                if (widget.onBrowser case final open?) Button('Open in the browser', onPress: open, about: 'Open ${widget.name} in the browser'),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// In points of the screen. `seen` is what its surroundings let through.
Placed _placeOf(RenderBox at, Rect seen, double scale) {
  final whole = MatrixUtils.transformRect(at.getTransformTo(null), Offset.zero & at.size);
  Place points(Rect of) => (left: (of.left * scale).round(), top: (of.top * scale).round(), right: (of.right * scale).round(), bottom: (of.bottom * scale).round());
  return (frame: points(seen), page: points(whole), zoom: (whole.width / at.size.width * 1000).round());
}
