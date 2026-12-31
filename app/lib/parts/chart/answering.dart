// A picture that says what is under the pointer, or what the arrow keys choose. Until one of them
// comes, it is only a picture.

import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../core/door.dart' show Signal;
import '../../hold.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../far.dart';
import '../marking.dart';
import '../press.dart' show RingPainter;
import '../saving/passing.dart';
import 'closer.dart' show Part;
import 'figure.dart';
import 'letters.dart';
import 'painting.dart';
import 'paper.dart';
import 'pieces.dart';
import 'plot.dart';
import 'pointer.dart';
import 'tip.dart';
import 'words.dart' show Told, rowsOf;

class Answering extends StatefulWidget {
  const Answering({super.key, required this.plot, required this.title, this.ask, this.isCloser = false, this.onCloser});

  final Plot plot;
  final String title;

  /// Gives what else the row of a point has.
  final AskRow? ask;

  /// Whether only a part of the chart shows.
  final bool isCloser;

  /// Shows only a part of it, or all of it again. Without it, a drag is not for the chart.
  final void Function(Part? part)? onCloser;

  @override
  State<Answering> createState() => _AnsweringState();
}

/// What is chosen now. `kept` is the one whose box stays until somebody closes it.
class _Now extends ChangeNotifier {
  int? over, kept;
  ({double from, double to})? drag;
  int? get at => kept ?? over;

  void set({required int? over, required int? kept, required ({double from, double to})? drag, bool isQuiet = false}) {
    if (over == this.over && kept == this.kept && drag == this.drag) return;
    this
      ..over = over
      ..kept = kept
      ..drag = drag;
    if (!isQuiet) notifyListeners();
  }
}

const _how = 'Use the arrow keys to go through the values. Enter keeps one', _closer = ', plus looks closer, and minus shows all';

/// So long the pointer has to stay on a point before its row is asked for.
const _rest = Duration(milliseconds: 250);

class _AnsweringState extends State<Answering> {
  final _now = _Now(), _telt = ValueNotifier<Telt?>(null), _hold = Hold(), _focus = FocusNode();
  Awake? _own;
  Awake get _awake => _own ??= Awake(widget.plot);

  /// Where the pointer is, if nobody has looked there yet.
  Offset? _place;
  bool _isAsked = false, _hasRing = false;

  /// What else the row of the chosen one has, and what ends the question for it. Both have its number,
  /// because of a cloud each point is made again whenever somebody wants it.
  (int, List<Said>)? _others;
  int? _rested;
  Timer? _timer;
  Signal? _signal;

  /// Where and when the last press ended.
  (Offset, Duration)? _last;

  @override
  void initState() {
    super.initState();
    _now.addListener(_say);
  }

  @override
  void didUpdateWidget(Answering old) {
    super.didUpdateWidget(old);
    if (identical(old.plot, widget.plot)) return;
    // Widgets are built now, so nobody may be told. All below is built again anyway.
    _own = null;
    _place = null;
    _now.set(over: null, kept: null, drag: null, isQuiet: true);
    _forget();
    WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _say() : null);
  }

  @override
  void dispose() {
    _forget();
    _hold.dispose();
    _focus.dispose();
    _now.dispose();
    _telt.dispose();
    super.dispose();
  }

  Hit? get _hit => switch (_now.at) { null => null, final at => _awake.hits[at] };

  Told _toldOf(int at) {
    final own = _awake.hits[at].tell(), others = _others;
    return others == null || others.$1 != at ? own : (head: own.head, rows: [...own.rows, for (final one in others.$2) ...rowsOf(one)]);
  }

  /// Puts the box where it belongs now.
  void _say() {
    final at = _now.at, hit = _hit;
    if (at != _rested) _askFor(at, hit);
    _telt.value = hit == null || _now.drag != null
        ? null
        : (
            told: _toldOf(at!), at: hit.at, isBelow: hit.isBelow?.call() ?? false, wide: widget.plot.width, paper: paperOf(Look.of(context).colours),
            onClose: _now.kept == null ? null : _close,
          );
  }

  void _forget() {
    _timer?.cancel();
    _signal?.abort();
    _timer = null;
    _signal = null;
    _rested = null;
    _others = null;
  }

  /// The app has only what it draws, so the rest of a row comes from the core, and never while the
  /// pointer only passes.
  void _askFor(int? at, Hit? hit) {
    _forget();
    _rested = at;
    final ask = widget.ask, row = hit?.row;
    if (ask == null || row == null) return;
    _timer = Timer(_rest, () async {
      final signal = _signal = Signal();
      try {
        final said = await ask(row, signal);
        if (signal.isOver || !mounted) return;
        _others = (at!, said);
        _say();
      } on Object {
        // Without an answer, the box says what it said before.
      }
    });
  }

  void _sleep() {
    _place = null;
    _now.set(over: null, kept: _now.kept, drag: _now.drag);
    if (_now.at == null) _own = null;
  }

  void _close() => _now.set(over: null, kept: null, drag: _now.drag);

  /// At most once for each frame, however often a mouse says where it is.
  void _lookAt(Offset place) {
    _place = place;
    if (_isAsked) return;
    _isAsked = true;
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      _isAsked = false;
      if (_place case final place? when mounted) _now.set(over: _awake.find(place.dx, place.dy), kept: _now.kept, drag: _now.drag);
    });
  }

  void _showPart(Part? part) => part == null ? null : widget.onCloser?.call(part);

  /// A press keeps the box that is there now, and a drag chooses what to look at.
  void _press(PointerDownEvent event) {
    _focus.requestFocus();
    _lookAt(event.localPosition);
    final plot = widget.plot, onCloser = widget.onCloser, from = event.localPosition.dx;
    double? to;
    var isDrag = false, isOut = false;
    // On the canvas, all of it can be smaller or larger than it was drawn.
    Offset placeOf(PointerEvent event) => (context.findRenderObject()! as RenderBox).globalToLocal(event.position);
    var at = event.localPosition;
    _hold.begin(
      event,
      move: (now) {
        at = placeOf(now);
        isDrag |= (now.position - event.position).distance >= unsteady;
        // With a finger, one moves the page like this.
        if (plot.partOf == null || onCloser == null || event.kind == PointerDeviceKind.touch || (to == null && (at.dx - from).abs() < unsteady)) return;
        to = at.dx.clamp(0, plot.right);
        _place = null;
        _now.set(over: null, kept: null, drag: (from: from, to: to!));
      },
      drop: () {
        isOut = !identical(plot, widget.plot);
        if (isOut) return;
        if (to != null) return _showPart(plot.partOf!(from, to!));
        // Whoever drags the card of a chart does not mean what is on it.
        if (onCloser == null && isDrag) return;
        final last = _last, time = SchedulerBinding.instance.currentSystemFrameTimeStamp;
        _last = (at, time);
        final isTwice = last != null && (last.$1 - at).distance < unsteady && time - last.$2 < kDoubleTapTimeout;
        if (isTwice) {
          _last = null;
          _now.set(over: _now.over, kept: null, drag: null);
          if (widget.isCloser) onCloser?.call(null);
        } else {
          _now.set(over: _now.over, kept: _awake.find(at.dx, at.dy), drag: null);
        }
      },
      end: () => _now.set(over: _now.over, kept: _now.kept, drag: null),
    );
  }

  void _choose(int at) => _now.set(over: at, kept: _now.kept == null ? null : at, drag: _now.drag);

  /// One further, or the first or last one.
  int? _next(int by) {
    final last = _awake.hits.length - 1, at = _now.at;
    if (last < 0) return null;
    return (at == null ? (by > 0 ? 0 : last) : at + by).clamp(0, last);
  }

  void _go(int by) {
    if (_next(by) case final next?) _choose(next);
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey, at = _now.at, plot = widget.plot, last = _awake.hits.length - 1;
    if (key == LogicalKeyboardKey.escape && at != null) {
      _close();
    } else if (event.character == '-' && widget.isCloser) {
      widget.onCloser?.call(null);
    } else if (at != null && (key == LogicalKeyboardKey.enter || key == LogicalKeyboardKey.numpadEnter)) {
      _now.set(over: _now.over, kept: _now.kept == null ? at : null, drag: null);
    } else if (at != null && event.character == '+') {
      final x = _awake.hits[at].at.x;
      _showPart(plot.partOf?.call(x - plot.right / 4, x + plot.right / 4));
    } else {
      final next = last < 0 ? null : key == LogicalKeyboardKey.arrowLeft ? _next(-1) : key == LogicalKeyboardKey.arrowRight ? _next(1)
          : key == LogicalKeyboardKey.home ? 0 : key == LogicalKeyboardKey.end ? last : null;
      if (next == null) return KeyEventResult.ignored;
      _choose(next);
    }
    return KeyEventResult.handled;
  }

  String _valueAt(int? at) => at == null ? '$_how${widget.onCloser == null ? '' : _closer}' : saidOf(_toldOf(at));

  @override
  Widget build(BuildContext context) {
    final Answering(:plot, :title) = widget;
    final paper = paperOf(Look.of(context).colours);
    final size = Size(plot.width, plot.height);
    final picture = Stack(children: [
      PlotPicture(plot: plot, paper: paper),
      Positioned.fill(child: Passing(child: IgnorePointer(child: RepaintBoundary(child: CustomPaint(painter: _OverPainter(_now, () => _hit, plot, paper)))))),
    ]);
    return ListenableBuilder(
      // Only the words for a screen reader are built again. The rest paints itself.
      listenable: _telt,
      builder: (context, child) {
        final at = _now.at;
        // Until somebody chooses one, nobody has to know which there are.
        final before = at == null ? null : _next(-1), after = at == null ? null : _next(1);
        return Semantics(
          container: true, slider: true, focusable: true, focused: _focus.hasFocus, label: 'Chart: $title', value: _valueAt(at),
          increasedValue: _valueAt(after), decreasedValue: _valueAt(before), onIncrease: () => _go(1), onDecrease: () => _go(-1), child: child,
        );
      },
      child: Focus(
        focusNode: _focus, onKeyEvent: _onKey, includeSemantics: false,
        onFocusChange: (hasFocus) {
          setState(() => _hasRing = hasFocus && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty);
          if (!hasFocus) _sleep();
        },
        child: MouseRegion(
          opaque: false, onExit: (_) => _sleep(),
          child: OwnHands(isDragged: true, child: Listener(
            behavior: HitTestBehavior.opaque, onPointerDown: _press, onPointerHover: (event) => _lookAt(event.localPosition),
            child: CustomPaint(
              foregroundPainter: _hasRing ? RingPainter(Look.of(context).colours.main, round: Shapes.roundWell, away: Gaps.xs) : null,
              child: Telling(now: _telt, child: SizedBox.fromSize(size: size, child: picture)),
            ),
          )),
        ),
      ),
    );
  }
}

class _OverPainter extends CustomPainter {
  _OverPainter(this.now, this.hit, this.plot, this.paper) : super(repaint: now);
  final _Now now;
  final Hit? Function() hit;
  final Plot plot;
  final Paper paper;

  @override
  void paint(Canvas canvas, Size size) {
    final pieces = [
      if (now.drag case (:final from, :final to)) ...draggedOf(from, to, plot, paper) else if (hit() case final hit?) ...chosenOf(hit, plot, paper),
    ];
    for (final piece in pieces) {
      piece.paint(canvas);
    }
  }

  @override
  bool shouldRepaint(_OverPainter old) => !identical(old.plot, plot) || !identical(old.paper, paper);
}

class _PlotPainter extends Pieced {
  _PlotPainter(this.near, this.far, this.isFar) : super(repaint: isFar);
  final List<Piece> near, far;
  final ValueListenable<bool> isFar;

  @override
  List<Piece> get pieces => isFar.value ? far : near;
  @override
  bool shouldRepaint(_PlotPainter old) => !identical(old.near, near) || old.isFar != isFar;
}

/// All that does not move. It is a layer of its own, and a cloud of points is one image in it.
class PlotPicture extends StatefulWidget {
  const PlotPicture({super.key, required this.plot, required this.paper});
  final Plot plot;
  final Paper paper;

  @override
  State<PlotPicture> createState() => _PlotPictureState();
}

class _PlotPictureState extends State<PlotPicture> {
  double _sharp = 0;
  ui.Image? _cloud;

  /// From far away, only some of the same pieces show. Their lines are read only once.
  ({List<Piece> near, List<Piece> far})? _pieces;

  ({List<Piece> near, List<Piece> far}) _piecesNow() {
    final PlotPicture(:plot, :paper) = widget;
    _cloud?.dispose();
    final cloud = _cloud = hasCloud(plot) ? cloudOf(plot, paper, _sharp) : null;
    final points = [if (cloud != null) ImagePiece((x: 0, y: 0, wide: cloud.width / _sharp, high: cloud.height / _sharp), cloud)], marks = marksOf(plot, paper);
    final near = [...linesOf(plot, paper), ...points, ...marks];
    GroupPiece(near).prepare();
    return (near: near, far: [...points, ...withoutWords(marks)]);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final sharp = MediaQuery.devicePixelRatioOf(context);
    if (sharp == _sharp) return;
    _sharp = sharp;
    _pieces = null;
  }

  @override
  void didUpdateWidget(PlotPicture old) {
    super.didUpdateWidget(old);
    if (!identical(old.plot, widget.plot) || !identical(old.paper, widget.paper)) _pieces = null;
  }

  @override
  void dispose() {
    _cloud?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final (:near, :far) = _pieces ??= _piecesNow();
    return RepaintBoundary(child: CustomPaint(size: Size(widget.plot.width, widget.plot.height), painter: _PlotPainter(near, far, Far.heardIn(context))));
  }
}
