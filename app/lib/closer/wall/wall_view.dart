// The wall itself. It is painted, and only what shows: with half a million files, a widget for each
// would be far too many.

import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/press.dart' show RingPainter;
import '../../parts/scrolled.dart' show Barred, Note;
import '../../state.dart' show inGroups;
import 'plan.dart';
import 'thumbs.dart';
import 'told.dart';
import 'wall_lens.dart';

class WallView extends StatefulWidget {
  const WallView(this.lens, {super.key});
  final WallLens lens;

  @override
  State<WallView> createState() => _WallViewState();
}

class _WallViewState extends State<WallView> {
  final _way = ScrollController(), _focus = FocusNode();
  late Wall _wall;
  Size _room = Size.zero;
  Plan? _of;
  double _tile = 0;
  bool _isRinged = false;
  ({int place, Duration when})? _pressed;
  double _scale = 1;

  WallLens get _lens => widget.lens;

  @override
  void initState() {
    super.initState();
    _way.addListener(_onScroll);
    _hear(_lens);
  }

  void _hear(WallLens lens) {
    lens.toTop.addListener(_toTop);
    lens.goTo.addListener(_goTo);
    lens.bring.addListener(_bring);
  }

  void _unhear(WallLens lens) {
    lens.toTop.removeListener(_toTop);
    lens.goTo.removeListener(_goTo);
    lens.bring.removeListener(_bring);
  }

  @override
  void didUpdateWidget(WallView old) {
    super.didUpdateWidget(old);
    if (old.lens == _lens) return;
    _unhear(old.lens);
    _hear(_lens);
    _of = null;
  }

  @override
  void dispose() {
    _unhear(_lens);
    _way.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _toTop() => _way.hasClients ? _way.jumpTo(0) : null;

  void _goTo() {
    final place = _lens.goTo.value;
    if (place == null || !_way.hasClients || _lens.plan.many == 0) return;
    // A place in the first row of a group brings the name of the group too.
    final (:group, :at) = _wall.plan.find(min(place, _lens.plan.many - 1));
    _jump(at < _wall.across ? _wall.topOf(group) : _wall.spotOf(place).y);
  }

  void _bring() {
    final place = _lens.bring.value;
    if (place == null || !_way.hasClients) return;
    final top = _wall.spotOf(place).y, now = _way.offset, high = _room.height;
    if (top < now + Wall.head) _jump(top - Wall.head);
    if (top + _wall.size > now + high) _jump(top + _wall.size - high + Wall.gap);
    _lens.bring.value = null;
  }

  void _jump(double to) => _way.jumpTo(to.clamp(0, max(0.0, _wall.high - _room.height)));

  void _onScroll() => _seen();

  /// Says what shows, and asks for its pictures.
  void _seen() {
    final top = _way.hasClients ? _way.offset : 0.0, seen = _wall.seenIn(top, top + _room.height), lens = _lens;
    lens.sees(seen.from, seen.to);
    final names = lens.things.names;
    lens.thumbs.want([
      for (var place = seen.from; place < seen.to; place++) if (lens.plan.thingAt(place) case final thing when isPicture(names[thing])) thing,
    ], sizeFor(_wall.size * MediaQuery.devicePixelRatioOf(context)));
  }

  /// The wall for this room. Where somebody was stays in the middle when the tiles get another size.
  void _layOut(Size room) {
    if (room == _room && identical(_of, _lens.plan) && _tile == _lens.tile) return;
    final isSame = identical(_of, _lens.plan), was = _way.hasClients ? _way.offset : 0.0;
    final middle = isSame && _of!.many > 0 ? _wall.seenIn(was, was + _room.height).from : null;
    _wall = Wall(_lens.plan, wide: max(1, room.width - 2 * _side), tile: _lens.tile, hasHeads: _lens.order.group != null);
    _room = room;
    _of = _lens.plan;
    _tile = _lens.tile;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (middle != null && was > 0 && _way.hasClients) _jump(_wall.spotOf(min(middle, _of!.many - 1)).y);
      _seen();
    });
  }

  static const _side = Gaps.m;

  int? _placeAt(Offset at) => _wall.placeAt(at.dx - _side, at.dy);

  void _onDown(PointerDownEvent event) {
    if (event.buttons != kPrimaryButton) return;
    _focus.requestFocus();
    final place = _placeAt(event.localPosition), last = _pressed;
    _pressed = place == null ? null : (place: place, when: event.timeStamp);
    if (place == null) return;
    // The first click picks at once, and does not wait for a second one.
    if (last != null && last.place == place && event.timeStamp - last.when < kDoubleTapTimeout) {
      _pressed = null;
      return _lens.openPicked();
    }
    _lens.pickPlace(place);
  }

  void _onSignal(PointerSignalEvent event) {
    if (event is PointerScaleEvent) return _zoom(event.scale);
    final keys = HardwareKeyboard.instance;
    if (event is! PointerScrollEvent || !(keys.isControlPressed || keys.isMetaPressed)) return;
    // What is deepest takes it, so the wall does not scroll as well.
    GestureBinding.instance.pointerSignalResolver.register(event, (_) => _zoom(exp(-event.scrollDelta.dy / 400)));
  }

  void _zoom(double by) => _lens.tile *= by;

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent || _lens.plan.many == 0) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance;
    if (keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final at = _lens.pickedPlace, page = max(1, _room.height ~/ (_wall.size + Wall.gap) - 1);
    int? go(int across, int down) => at == null ? _lens.span.from.round() : _wall.step(at, across: across, down: down);
    int? pages(int way) {
      var place = at ?? _lens.span.from.round();
      for (var i = 0; i < page; i++) {
        place = _wall.step(place, down: way);
      }
      return place;
    }

    final next = switch (event.logicalKey) {
      LogicalKeyboardKey.arrowLeft => go(-1, 0),
      LogicalKeyboardKey.arrowRight => go(1, 0),
      LogicalKeyboardKey.arrowUp => go(0, -1),
      LogicalKeyboardKey.arrowDown => go(0, 1),
      LogicalKeyboardKey.pageUp => pages(-1),
      LogicalKeyboardKey.pageDown => pages(1),
      LogicalKeyboardKey.home => 0,
      LogicalKeyboardKey.end => _lens.plan.many - 1,
      _ => null,
    };
    if (next != null) {
      _lens.pickPlace(next, isShown: true);
      return KeyEventResult.handled;
    }
    if (event.logicalKey == LogicalKeyboardKey.enter && at != null) {
      _lens.openPicked();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  String get _said {
    final lens = _lens, picked = lens.pickedThing;
    return [
      lens.words, if (lens.order.group != null) 'in ${inGroups(lens.plan.groups.length)} groups',
      if (picked != null) 'Picked: ${lens.things.names[picked]}${lens.plan.pair != null && (isWrong(lens.plan.pair!, picked) ?? false) ? ', wrong' : ''}',
    ].join('. ');
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    if (_lens.plan.many == 0) {
      return Padding(padding: const EdgeInsets.all(Gaps.l), child: Note(_lens.things.names.isEmpty ? 'There are no files in this folder.' : 'No file fits to that.'));
    }
    return LayoutBuilder(builder: (context, box) {
      _layOut(box.biggest);
      return Semantics(
        container: true, label: 'The files', value: _said, hint: 'Arrow keys go from one to the next, Enter opens it',
        child: Focus(
          focusNode: _focus, autofocus: true, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
          child: CustomPaint(
            foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: Shapes.roundPanel, away: -Shapes.focus) : null,
            child: Barred(_way, child: Stack(children: [
              Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _WallPainter(
                _lens, _wall, look, _way, left: _side, isSmooth: MediaQuery.devicePixelRatioOf(context),
              )))),
              Positioned.fill(child: SingleChildScrollView(controller: _way, primary: false, child: Listener(
                behavior: HitTestBehavior.opaque, onPointerDown: _onDown, onPointerSignal: _onSignal,
                onPointerPanZoomStart: (_) => _scale = 1, onPointerPanZoomUpdate: (event) {
                  if (event.scale != _scale) _zoom(event.scale / _scale);
                  _scale = event.scale;
                },
                child: SizedBox(width: double.infinity, height: max(box.maxHeight, _wall.high)),
              ))),
            ])),
          ),
        ),
      );
    });
  }
}

class _WallPainter extends CustomPainter {
  _WallPainter(this.lens, this.wall, this.look, this.way, {required this.left, required this.isSmooth})
      : picked = lens.pickedThing, super(repaint: Listenable.merge([way, lens.thumbs]));

  final WallLens lens;
  final Wall wall;
  final Look look;
  final ScrollController way;
  final double left, isSmooth;
  final int? picked;

  @override
  void paint(Canvas canvas, Size size) {
    final top = way.hasClients ? way.offset : 0.0, plan = wall.plan, colours = look.colours;
    canvas
      ..clipRect(Offset.zero & size)
      ..translate(left, -top);
    final pixels = sizeFor(wall.size * isSmooth), back = Paint()..color = colours.card, photo = Paint()..filterQuality = FilterQuality.medium;
    final wrong = Paint()..color = colours.seriesOrange;
    for (final group in wall.groupsIn(top, top + size.height)) {
      final (:from, :to) = wall.placesIn(group, top, top + size.height);
      for (var place = from; place < to; place++) {
        final (:x, :y) = wall.spotOf(place);
        final box = Rect.fromLTWH(x, y, wall.size, wall.size), thing = plan.thingAt(place), image = lens.thumbs.of(thing, pixels);
        if (image == null) {
          canvas.drawRect(box, back);
          if (!isPicture(lens.things.names[thing]) || lens.thumbs.isBroken(thing)) _drawFile(canvas, box, thing);
        } else {
          canvas.drawImageRect(image, _middle(image), box, photo);
        }
        if (plan.pair != null && (isWrong(plan.pair!, thing) ?? false)) _drawWrong(canvas, box, wrong, thing);
        if (thing == picked) _drawPicked(canvas, box);
      }
      if (wall.hasHeads) _drawHead(canvas, size, group, top);
    }
  }

  /// The square in the middle of a picture. All of it shows on the right when it is picked.
  Rect _middle(ui.Image image) {
    final wide = image.width.toDouble(), high = image.height.toDouble(), side = min(wide, high);
    return Rect.fromLTWH((wide - side) / 2, (high - side) / 2, side, side);
  }

  /// An orange line below it, also on the smallest tiles, and what the guess was where there is room.
  void _drawWrong(Canvas canvas, Rect box, Paint paint, int thing) {
    final guess = lens.plan.pair!.guess.wordOf(thing);
    if (box.width < 72 || guess == null) {
      canvas.drawRect(Rect.fromLTRB(box.left, box.bottom - max(2, min(4, box.width * 0.12)), box.right, box.bottom), paint);
      return;
    }
    final words = _words('✕ ${lastOf(guess)}', box.width - Gaps.s, look.colours.onLight, Fonts.small);
    canvas.drawRect(Rect.fromLTRB(box.left, box.bottom - words.height - 4, box.right, box.bottom), paint);
    words.paint(canvas, Offset(box.left + Gaps.xs, box.bottom - words.height - 2));
    words.dispose();
  }

  void _drawPicked(Canvas canvas, Rect box) {
    Paint line(Color colour, double wide) => Paint()
      ..color = colour
      ..style = PaintingStyle.stroke
      ..strokeWidth = wide;
    // Two of them, because a picture can have any colour.
    canvas
      ..drawRect(box.deflate(1.5), line(look.colours.main, 3))
      ..drawRect(box.deflate(3.5), line(look.colours.panel, 1));
  }

  /// A file that is no picture: its ending, and its name where there is room.
  void _drawFile(Canvas canvas, Rect box, int thing) {
    if (box.width < 34) return;
    final name = lastOf(lens.things.names[thing]), dot = name.lastIndexOf('.'), ending = dot < 0 ? 'file' : name.substring(dot + 1);
    final large = _words(ending, box.width - Gaps.s, look.colours.soft, box.width < 60 ? Fonts.small : Fonts.look, isCode: true);
    final small = box.width < 90 ? null : _words(name, box.width - Gaps.s, look.colours.soft, Fonts.small);
    final high = large.height + (small?.height ?? 0);
    large.paint(canvas, Offset(box.center.dx - large.width / 2, box.center.dy - high / 2));
    small?.paint(canvas, Offset(box.center.dx - small.width / 2, box.center.dy - high / 2 + large.height));
    large.dispose();
    small?.dispose();
  }

  /// It stays at the top while its group shows.
  void _drawHead(Canvas canvas, Size size, int index, double top) {
    final group = wall.plan.groups[index], from = wall.topOf(index), end = from + Wall.head + wall.rowsOf(group) * (wall.size + Wall.gap);
    final y = min(max(from, top), end - Wall.head), colours = look.colours;
    canvas.drawRect(Rect.fromLTWH(-left, y, size.width, Wall.head), Paint()..color = colours.page.withValues(alpha: 0.92));
    final many = group.members.length, wrong = group.wrong;
    final name = _words(group.name ?? 'without a group', size.width * 0.6, colours.text, Fonts.calm, weight: Fonts.strong);
    final said = _words(
      [inGroups(many), if (wrong > 0) '${inGroups(wrong)} wrong'].join(', '), size.width * 0.35, colours.soft, Fonts.small);
    name.paint(canvas, Offset(0, y + (Wall.head - name.height) / 2));
    said.paint(canvas, Offset(name.width + Gaps.s, y + (Wall.head - said.height) / 2));
    name.dispose();
    said.dispose();
  }

  TextPainter _words(String words, double wide, Color colour, double size, {bool isCode = false, FontWeight weight = Fonts.plain}) => TextPainter(
    text: TextSpan(text: words, style: look.words(size: size, colour: colour, isCode: isCode, weight: weight)),
    textDirection: TextDirection.ltr, maxLines: 1, ellipsis: '…',
  )..layout(maxWidth: max(1, wide));

  @override
  bool shouldRepaint(_WallPainter old) => old.wall != wall || old.look != look || old.picked != picked;
}
