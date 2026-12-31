// Something where some places say more: when the pointer comes to one, or an arrow key goes there,
// a box beside it says so.

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../marking.dart';
import '../press.dart' show RingPainter;
import '../saving/passing.dart';
import 'letters.dart';
import 'tip.dart';
import 'words.dart' show Told;

class Pointing extends StatefulWidget {
  const Pointing({super.key, required this.of, required this.words, required this.keys, required this.tell, required this.builder, this.most});

  /// Another one makes what was chosen before wrong.
  final Object of;

  /// What a screen reader says of all of it.
  final String words;

  /// Every place, in the order of the arrow keys. It is in a `Spoken`.
  final List<String> Function() keys;
  final Told? Function(String key) tell;

  /// `room` is how wide it can be without scrolling to the side.
  final Widget Function(BuildContext context, double room) builder;

  /// How high it can be. What is higher scrolls, and else it only scrolls to the side.
  final double? most;

  @override
  State<Pointing> createState() => _PointingState();
}

/// Says that a place of the `Pointing` around it has this key. Of two in each other, the inner one counts.
class Spoken extends StatelessWidget {
  const Spoken(this.at, {super.key, required this.child});
  final String at;
  final Widget child;

  @override
  Widget build(BuildContext context) => MetaData(metaData: _Place(at), behavior: HitTestBehavior.opaque, child: child);
}

class _Place {
  const _Place(this.key);
  final String key;
}

/// A painter that knows itself where its places are.
abstract interface class Places {
  /// Which one is there, in its own pixels.
  String? keyAt(Offset at);
  Rect? placeOf(String key);
}

class _PointingState extends State<Pointing> {
  final _telt = ValueNotifier<Telt?>(null), _focus = FocusNode(), _scroll = ScrollController(), _all = GlobalKey();
  String? _chosen;
  Rect _box = Rect.zero;
  bool _hasRing = false;

  RenderBox get _render => _all.currentContext!.findRenderObject()! as RenderBox;

  @override
  void didUpdateWidget(Pointing old) {
    super.didUpdateWidget(old);
    if (identical(old.of, widget.of)) return;
    _chosen = null;
    WidgetsBinding.instance.addPostFrameCallback((_) => mounted && _chosen == null ? _telt.value = null : null);
  }

  @override
  void dispose() {
    _telt.dispose();
    _focus.dispose();
    _scroll.dispose();
    super.dispose();
  }

  void _forget() {
    if (_chosen == null) return;
    setState(() => _chosen = null);
    _telt.value = null;
  }

  String? _keyAt(Offset local) {
    final result = BoxHitTestResult();
    _render.hitTest(result, position: local);
    for (final entry in result.path) {
      final target = entry.target;
      if (target is RenderMetaData && target.metaData is _Place) return (target.metaData as _Place).key;
      if (target is RenderCustomPaint && target.painter is Places) {
        final key = (target.painter! as Places).keyAt((entry as BoxHitTestEntry).localPosition);
        if (key != null) return key;
      }
    }
    return null;
  }

  /// Where it is in all of this, also if it scrolled away.
  Rect? _placeOf(String key) {
    Rect? found;
    void look(RenderObject one) {
      if (found != null) return;
      if (one is RenderMetaData && one.metaData is _Place && (one.metaData as _Place).key == key) {
        found = MatrixUtils.transformRect(one.getTransformTo(_render), Offset.zero & one.size);
      } else if (one is RenderCustomPaint && one.painter is Places) {
        if ((one.painter! as Places).placeOf(key) case final own?) found = MatrixUtils.transformRect(one.getTransformTo(_render), own);
      }
      if (found == null) one.visitChildren(look);
    }

    look(_render);
    return found;
  }

  void _choose(String? key, {bool isKeyboard = false}) {
    if (key == _chosen) return;
    if (key == null) return _forget();
    // Never while a pointer is there, because all would move away under it.
    if (isKeyboard) _bring(key);
    final box = _placeOf(key), told = widget.tell(key);
    if (box == null || told == null) return _forget();
    setState(() {
      _chosen = key;
      _box = box;
    });
    _telt.value = (
      told: told, at: (x: box.center.dx, y: box.top), isBelow: false, wide: _render.size.width, paper: paperOf(Look.of(context).colours), onClose: null,
    );
  }

  void _bring(String key) {
    final box = _placeOf(key);
    if (box == null || !_scroll.hasClients) return;
    final position = _scroll.position, isHigh = widget.most != null;
    final (from, to, all) = isHigh ? (box.top, box.bottom, _render.size.height) : (box.left, box.right, _render.size.width);
    final by = from < 0 ? from : to > all ? to - all : 0.0;
    if (by != 0) _scroll.jumpTo((position.pixels + by).clamp(position.minScrollExtent, position.maxScrollExtent));
    // The parts around it scroll too, up to the window.
    _all.currentContext!.findRenderObject()!.showOnScreen(rect: _placeOf(key));
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.escape && _chosen != null) {
      _forget();
      return KeyEventResult.handled;
    }
    final keys = widget.keys(), last = keys.length - 1, at = _chosen == null ? null : keys.indexOf(_chosen!);
    final next = key == LogicalKeyboardKey.arrowLeft ? (at ?? last + 1) - 1 : key == LogicalKeyboardKey.arrowRight ? (at ?? -1) + 1
        : key == LogicalKeyboardKey.home ? 0 : key == LogicalKeyboardKey.end ? last : null;
    if (next == null || last < 0) return KeyEventResult.ignored;
    _choose(keys[next.clamp(0, last)], isKeyboard: true);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours;
    return Semantics(
      container: true, label: widget.words, focusable: true, focused: _focus.hasFocus,
      child: Focus(
        focusNode: _focus, onKeyEvent: _onKey, includeSemantics: false,
        onFocusChange: (hasFocus) {
          setState(() => _hasRing = hasFocus && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty);
          if (!hasFocus) _forget();
        },
        child: MouseRegion(
          opaque: false, onExit: (_) => _forget(),
          child: OwnHands(hasWords: true, child: Listener(
            behavior: HitTestBehavior.opaque, onPointerHover: (event) => _choose(_keyAt(event.localPosition)),
            onPointerDown: (event) {
              _focus.requestFocus();
              _choose(_keyAt(event.localPosition));
            },
            child: Telling(
              now: _telt,
              child: Stack(
                clipBehavior: Clip.none,
                children: [
                  CustomPaint(
                    key: _all, foregroundPainter: _hasRing ? RingPainter(colours.main, round: 0, away: Gaps.xs) : null,
                    child: NotificationListener<ScrollUpdateNotification>(
                      onNotification: (_) {
                        // The keyboard scrolls first and chooses after that.
                        _forget();
                        return false;
                      },
                      child: LayoutBuilder(builder: (context, room) => ConstrainedBox(
                        constraints: BoxConstraints(maxHeight: widget.most ?? double.infinity),
                        child: SingleChildScrollView(
                          controller: _scroll, scrollDirection: widget.most == null ? Axis.horizontal : Axis.vertical, child: widget.builder(context, room.maxWidth),
                        ),
                      )),
                    ),
                  ),
                  if (_chosen != null)
                    Positioned.fromRect(
                      rect: _box.inflate(Shapes.lineChosen),
                      child: Passing(child: IgnorePointer(
                        child: DecoratedBox(
                          decoration: BoxDecoration(
                            border: Border.all(color: colours.frame, width: Shapes.lineChosen), borderRadius: BorderRadius.circular(Shapes.roundWell + Shapes.lineChosen),
                          ),
                        ),
                      )),
                    ),
                  // A screen reader says what is chosen as soon as it is.
                  ValueListenableBuilder(
                    valueListenable: _telt,
                    builder: (context, now, _) => Semantics(liveRegion: true, label: now == null ? '' : saidOf(now.told), child: const SizedBox()),
                  ),
                ],
              ),
            ),
          )),
        ),
      ),
    );
  }
}
