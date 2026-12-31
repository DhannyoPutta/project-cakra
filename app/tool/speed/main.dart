// How fast the app is, with its real board and a core that is made up. It types, moves and drags by itself, writes
// `speed.json` into the folder that it is given, and ends:
//
//   flutter build linux --release -t tool/speed/main.dart     or windows, with `windows.sh`
//   cakrawala-app FOLDER [ROUNDS]                             FOLDER has the café in `cafe.json` (`test/cafe.json`)
//   python3 say.py FOLDER/speed.json                          what it found, in short
//
// The numbers are for marks 3, 4 and 5 of `spikes/12-flutter-risks` and for the canvas. All times are in milliseconds.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:cakrawala_app/board.dart';
// ignore: invalid_use_of_visible_for_testing_member
import 'package:cakrawala_app/canvas/canvas.dart' show Canvas, CanvasState;
import 'package:cakrawala_app/canvas/view.dart' as canvas show boxInWindow;
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/desk.dart';
import 'package:cakrawala_app/editor/editor.dart' show CodeEditor, CodeLineSelection;
import 'package:cakrawala_app/frame.dart';
import 'package:cakrawala_app/panel/areas.dart' show Arrangement, Part, tabs;
import 'package:cakrawala_app/panel/arranging.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/story/on_board.dart' show Telling;
import 'package:cakrawala_app/terminal/ears.dart';
import 'package:cakrawala_app/xterm/core/buffer/line.dart' show BufferLine;
import 'package:cakrawala_app/xterm/utils/circular_buffer.dart' show IndexAwareCircularBuffer;
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;

import 'frames.dart';
import 'made_up.dart';
import 'system.dart';

/// 200 letters as somebody writes them.
const _written = 'select city, sum(total_eur) as total from orders where day >= 2026 and not is_test group by city order by total desc limit 20; '
    'then compare it with the week before and see which city sells more than I';

/// The window, and whether it shows nothing for now. What was there stays, but nobody draws it.
final _shown = ValueNotifier<Widget>(const SizedBox());
final _isEmpty = ValueNotifier(false);

/// Everything that went wrong. Then no number counts.
final _problems = <String>[];

Speed get _speed => Speed.it;
System get _system => _speed.system;

Future<void> main(List<String> words) async {
  Speed.it;
  final folder = words.first, rounds = int.parse(words.elementAtOrNull(1) ?? '3'), clock = Stopwatch()..start();
  void write(Json result) {
    // Whoever waits for it never sees a half of it.
    File('$folder/speed.part').writeAsStringSync(const JsonEncoder.withIndent(' ').convert(result), flush: true);
    File('$folder/speed.part').renameSync('$folder/speed.json');
  }

  FlutterError.onError = (details) => _problems.add('${details.exception}\n${details.stack}'.split('\n').take(12).join('\n'));
  _speed.platformDispatcher.onError = (error, stack) {
    _problems.add('$error\n$stack'.split('\n').take(12).join('\n'));
    return true;
  };
  Timer(Duration(minutes: rounds + 2), () {
    write({'problems': [..._problems, 'it did not come to its end']});
    exit(1);
  });
  runApp(App(child: ValueListenableBuilder(
    valueListenable: _isEmpty, child: ValueListenableBuilder(valueListenable: _shown, builder: (_, child, _) => child),
    builder: (_, isEmpty, child) => Offstage(offstage: isEmpty, child: child),
  )));
  await _speed.endOfFrame;
  final all = _All(jsonDecode(File('$folder/cafe.json').readAsStringSync()) as Json);
  try {
    _onePicture = await picture();
    for (var round = 0; round < rounds; round++) {
      await all.round();
    }
    await all.together();
    await all.prove();
  } on Object catch (error, stack) {
    _problems.add('$error\n$stack');
  }
  await _speed.hearAll();
  final view = _speed.platformDispatcher.views.first;
  write({
    'computer': {
      'system': Platform.operatingSystemVersion, 'cores': Platform.numberOfProcessors, 'is_release': kReleaseMode, 'times_per_second': view.display.refreshRate,
      'window': '${view.physicalSize.width.round()} x ${view.physicalSize.height.round()}', 'scale': view.devicePixelRatio,
      // Then each frame also tells a screen reader what is there. Linux always asks for that, Windows only with one.
      'is_read_aloud': _speed.semanticsEnabled,
    },
    'rounds': rounds, 'took_seconds': clock.elapsed.inSeconds, 'problems': _problems, ...all.results,
  });
  exit(_problems.isEmpty ? 0 : 1);
}

/// One try of one part: its frames, its letters, and the empty window right before and right after it.
typedef _Try = ({Range before, Range part, List<Shown> letters, Range after});

/// What was measured, a list with all tries. The numbers are worked out at the end, when all frames are known.
class _All {
  _All(this._cafe);
  final Json _cafe;

  final _letters = <String, List<_Try>>{}, _frames = <String, List<_Try>>{}, _together = <String, String>{};
  final _arrived = <String, List<bool>>{};
  final _plain = <Shown>[], _late = <Shown>[];
  static const _delay = 20;

  Json get results {
    /// All tries, and those between two empty windows that ran without a pause. Nothing is left out.
    Json each(List<_Try> all, Json Function(List<_Try> some) of) {
      final quiet = [for (final one in all) if (_speed.isQuiet(one.before) && _speed.isQuiet(one.after)) one];
      return {
        'tries': [
          for (final one in all) {
            'is_quiet': quiet.contains(one), 'before': _speed.frames([one.before]), ...of([one]), 'after': _speed.frames([one.after]), 'later_than_empty': _speed.laterThanEmpty(one.before, one.part, one.after),
          },
        ],
        'all': of(all), 'quiet': of(quiet), 'quiet_tries': quiet.length,
      };
    }

    final plain = _speed.each(_plain), late = _speed.each(_late);
    // What is noise makes some of them slower, so the fast ones say the most.
    double fast(Iterable<double> all) => all.isEmpty ? 0 : (all.toList()..sort())[all.length ~/ 4];
    // The drawing is as long with the delay as without, but not always equally long.
    double untilDrawn(({double all, double took, double build, double raster}) one) => one.all - one.raster;
    final found = fast(late.map(untilDrawn)) - fast(plain.map(untilDrawn)), inBuild = fast(late.map((one) => one.build)) - fast(plain.map((one) => one.build));
    bool isRight(double found) => (found - _delay).abs() < 0.25 * _delay;
    final wrong = _speed.impossible([..._plain, ..._late, for (final all in _letters.values) for (final one in all) ...one.letters]);
    return {
      'proof': {
        'clocks_agree_to': hundredth(_speed.isExactTo), 'faster_than_possible': wrong,
        'late_by': _delay, 'found': hundredth(found), 'found_in_build': hundredth(inBuild), 'plain': said([for (final one in plain) one.all]),
        'late': said([for (final one in late) one.all]), 'is_right': wrong == 0 && isRight(found) && isRight(inBuild),
      },
      'letters': {
        for (final MapEntry(:key, value: all) in _letters.entries)
          key: {...each(all, (some) => _speed.latency([for (final one in some) ...one.letters])), 'arrived_once_in_order': ?_arrived[key]},
      },
      'frames': {for (final MapEntry(:key, value: all) in _frames.entries) key: each(all, (some) => _speed.frames([for (final one in some) one.part]))},
      'took': _took, 'put_together': _together,
    };
  }

  /// The empty window after the last part, and when that was.
  (Range, int)? _last;

  Future<Range> _empty() async {
    _isEmpty.value = true;
    await nap(30);
    final range = await _speed.play(const Duration(milliseconds: 250));
    _isEmpty.value = false;
    // What was there is drawn again.
    await nap(50);
    _last = (range, _speed.now);
    return range;
  }

  /// Measures one part between two empty windows. If the last one was just now, it counts for both.
  Future<void> _try(String what, {Future<Range> Function()? move, Future<List<Shown>> Function()? type}) async {
    final before = switch (_last) { (final range, final at) when _speed.now - at < 100000 => range, _ => await _empty() };
    final first = _speed.frame, range = await move?.call(), letters = await type?.call() ?? const <Shown>[];
    final part = range ?? (first, _speed.frame);
    ((type == null ? _frames : _letters)[what] ??= []).add((before: before, part: part, letters: letters, after: await _empty()));
  }

  Future<void> round() async {
    await _type('sql', 'daily');
    await _type('python', 'forecast');
    await _shell();
    await _move('cafe', _cafe);
    await _move('many', many(_cafe, 50));
  }

  // Letters.

  /// Types them, a little unevenly, as hands and screens never agree. A frame belongs to a letter if it is the first one after it.
  Future<List<Shown>> _typeAll(String text, int every) async {
    final all = <Shown>[], uneven = Random(1), clock = Stopwatch()..start();
    var next = 0;
    for (final letter in text.split('')) {
      final came = _speed.now;
      _system.type(letter);
      final took = _speed.now - came, at = all.length;
      all.add((came: came, took: took, frame: null));
      _speed.addPostFrameCallback((_) => all[at] = (came: came, took: took, frame: _speed.frame));
      next += every - 5 + uneven.nextInt(11);
      await nap(max(0, next - clock.elapsedMilliseconds));
    }
    await nap(100);
    return all;
  }

  /// Before each, the same letters into a window that only draws a line for them.
  Future<void> _typeEmpty(String what, int every) async {
    _shown.value = const _Bare();
    await _until(() => _system.hasField);
    await _typeAll(_written.substring(0, 10), every);
    await _try('$what, empty window', type: () => _typeAll(_written.substring(0, 25), every));
    await _clear();
  }

  Future<void> _type(String what, String step) async {
    await _typeEmpty(what, 25);
    final board = await _open(_cafe);
    board.desk.showTab(step, 'Code');
    await _until(() => _find<CodeEditor>() != null);
    final editor = _widgetOf<CodeEditor>(), code = editor.controller;
    assert(code.lines.length == 5000);
    _press(_boxOf<CodeEditor>().center);
    await _until(() => _system.hasField);
    void newLine() => code
      ..select(CodeLineSelection.collapsed(index: 2509, offset: 0))
      ..newLine()
      ..select(CodeLineSelection.collapsed(index: 2509, offset: 0));
    newLine();
    await nap(50);
    await _typeAll(_written.substring(0, 20), 25);
    final lines = <String>[];
    // Nobody writes 200 letters into one line. The next 50 begin a new one.
    for (var i = 0; i < _written.length; i += 50) {
      newLine();
      await nap(30);
      await _try(what, type: () => _typeAll(_written.substring(i, min(i + 50, _written.length)), 25));
      lines.add(code.lines[2509].text);
    }
    (_arrived[what] ??= []).add(lines.join() == _written);
    await _clear();
  }

  // The terminal.

  Future<void> _shell() async {
    await _typeEmpty('terminal', 30);
    final board = await _open(_cafe, hasTerminal: true), core = board.core;
    board.desk.shell!.takesFocus = true;
    board.desk.showOfProject('Terminal');
    await _until(() => _system.hasField && core.hasShell);
    core.print('\$ ');
    await _typeAll('warm up', 30);
    await _until(() => core.typed.length == 7);
    // é and ü are one key each, on some keyboards.
    const words = 'echo café für München';
    for (final every in [25, 60, 120]) {
      core.typed.clear();
      await _try('terminal, $every ms', type: () => _typeAll(words, every));
      await _until(() => core.typed.length >= words.length);
      final screen = board.desk.shell!.terminal.buffer.getText();
      // A line that is full ends in the middle of the words, and its last space is not told.
      String bare(String text) => text.replaceAll(RegExp(r'\s'), '');
      final isSent = '${core.typed}' == words, isShown = bare(words).allMatches(bare(screen)).length == [25, 60, 120].indexOf(every) + 1;
      if (!isSent || !isShown) _problems.add('at $every ms the core got `${core.typed}`, and the terminal shows `$screen`');
      (_arrived['terminal, $every ms'] ??= []).add(isSent && isShown);
    }
    // As much at once as the core sends of a program that does not stop.
    final all = outputOf(10000), done = Completer<void>();
    final parts = [for (var i = 0; i < all.length; i += 65536) core.pack(all.substring(i, min(i + 65536, all.length)))];
    late final int took;
    await _try('10,000 lines', move: () async {
      final playing = _speed.play(const Duration(seconds: 3), (_) {
        if (!done.isCompleted && _isAtEnd(board.desk.shell!.terminal.buffer.lines)) done.complete();
      });
      // From a frame that was there before, so that the first wait counts too.
      await _speed.endOfFrame;
      await _speed.endOfFrame;
      final after = _speed.frame - 1, clock = Stopwatch()..start();
      for (final part in parts) {
        core.send(part);
        // Each part is a message of its own, so a frame can come between two.
        await Future<void>.delayed(Duration.zero);
      }
      await Future.any([done.future, playing]);
      took = clock.elapsedMilliseconds;
      await _speed.endOfFrame;
      return (after, _speed.frame);
    });
    if (!done.isCompleted) _problems.add('10,000 lines did not arrive in the terminal');
    (_took['10,000 lines'] ??= []).add(took);
    await _clear();
  }

  /// Only the last lines are read. All of them in each frame would be measured too.
  bool _isAtEnd(IndexAwareCircularBuffer<BufferLine> lines) => [for (var i = max(0, lines.length - 3); i < lines.length; i++) '${lines[i]}'].any((line) => line.contains('[9999]'));

  final _took = <String, List<int>>{};

  // The canvas.

  Future<void> _move(String what, Json project) async {
    final board = await _open(project);
    await nap(500);
    // ignore: invalid_use_of_visible_for_testing_member
    final state = _stateOf<CanvasState>(), scene = state.scene, box = _boxOf<Canvas>(), middle = box.topLeft + scene.sizeAbove.center(Offset.zero);
    const time = Duration(milliseconds: 800);
    double wave(Duration at) => sin(at.inMicroseconds / 250000);
    // A good mouse says 500 times in a second where it is.
    Future<Range> move(Duration time, void Function(Duration at) say) {
      var before = Duration.zero;
      return _speed.play(time, (at) {
        final times = ((at - before).inMilliseconds / 2).round().clamp(1, 10);
        for (var i = 1; i <= times; i++) {
          say(before + (at - before) * (i / times));
        }
        before = at;
      });
    }

    void zoom(double by) => GestureBinding.instance.handlePointerEvent(PointerScaleEvent(kind: PointerDeviceKind.trackpad, position: middle, scale: by));
    void turn(Offset by) => GestureBinding.instance.handlePointerEvent(PointerScrollEvent(kind: PointerDeviceKind.trackpad, position: middle, scrollDelta: by));
    // From far away, where all of them show, to where one reads them, and back.
    final far = scene.view.zoom;
    var last = far;
    void sweep(Duration at) {
      final next = far * pow(1.1 / far, (1 - cos(at.inMicroseconds / 500000 * pi)) / 2);
      zoom(next / last);
      last = next;
    }

    // A moment after it stands still, the cards are drawn sharp again. That belongs into no empty window.
    const rest = Duration(milliseconds: 300);
    await move(time ~/ 2, sweep);
    await nap(300);
    await _try('$what, zoom', move: () async {
      final range = await move(time * 1.25, sweep);
      await nap(300);
      return range;
    });
    // Close, far and close again. It ends as close as one can still read the cards, so that most of them have all their words.
    for (final to in [0.62, far, 0.62]) {
      await _try('$what, zoom ends', move: () {
        zoom(to / scene.view.zoom);
        return _speed.play(rest);
      });
    }
    // How far it goes depends only on the time. Per message of the mouse, a quick screen would lose all cards out of sight.
    var gone = Offset.zero;
    await _try('$what, move', move: () => move(time, (at) {
      final next = Offset(300 * wave(at), 150 * wave(at * 1.7));
      turn(next - gone);
      gone = next;
    }));

    // The one that is the closest to the middle.
    Offset gripOf(String name) => box.topLeft + canvas.boxInWindow(scene.view, scene.boxes[name]!).topCenter + const Offset(0, 8);
    double farOf(String name) => (gripOf(name) - middle).distance;
    final held = scene.cards.map((card) => card.name).reduce((one, other) => farOf(one) <= farOf(other) ? one : other);
    var at = gripOf(held);
    void hand(PointerEvent event) => GestureBinding.instance.handlePointerEvent(event);
    void grab() => hand(PointerDownEvent(pointer: 1, kind: PointerDeviceKind.mouse, position: at = gripOf(held)));
    void go(Offset to) {
      hand(PointerMoveEvent(pointer: 1, kind: PointerDeviceKind.mouse, buttons: kPrimaryButton, position: to, delta: to - at));
      at = to;
    }

    // Nobody can press on what is out of sight, and then no number means anything.
    if (!box.contains(gripOf(held))) throw StateError('no card of $what is in sight');
    void letGo() => hand(PointerUpEvent(pointer: 1, kind: PointerDeviceKind.mouse, position: at));

    await _try('$what, drag', move: () async {
      grab();
      final from = at, range = await move(time, (at) => go(from + Offset(120 * wave(at), 60 * wave(at * 1.7))));
      letGo();
      return range;
    });
    await _until(() => board.core.project['placed'] == 1);
    for (var i = 0; i < 4; i++) {
      final way = Offset(i.isEven ? 90 : -90, 0), before = scene.boxes[held]!.topLeft, told = board.core.project['placed'];
      await _try('$what, land', move: () async {
        grab();
        final start = at;
        await _speed.play(const Duration(milliseconds: 100), (time) => go(start + way * (time.inMilliseconds / 100)));
        go(start + way);
        // It is let go, the core is told, and says the whole project again.
        var isHeld = true;
        return _speed.play(const Duration(milliseconds: 250), (_) {
          if (isHeld) letGo();
          isHeld = false;
        });
      });
      // A slow computer may need longer than what is measured.
      await _until(() => board.core.project['placed'] != told);
      await nap(50);
      if (scene.boxes[held]!.topLeft == before) _problems.add('$held did not land in $what');
    }
    if (board.core.project['placed'] != 5) _problems.add('the core of $what was told of ${board.core.project['placed']} cards and not of 5');
    await _clear();
  }

  // Text that is put together step by step, as input programs do it on Linux and Windows.

  Future<void> together() async {
    final cafe = await _open(_cafe, hasTerminal: true), core = cafe.core;
    const pause = 25;
    Future<void> steps(List<String> all) async {
      for (final one in all) {
        _system.compose(one);
        await nap(pause);
      }
    }

    const nihon = ['n', 'に', 'にh', 'にほ', 'にほn', 'にほん', '日本'], nihao = ['n', 'ni', 'ni h', 'ni ha', 'ni hao'];
    final ways = <String, (String, Future<void> Function())>{
      'Japanese, all at once': ('日本', () async {
        await steps(nihon);
        _system.commit('日本');
      }),
      // GTK empties it first, then gives the word, then says that nothing is open.
      'Japanese, as on Linux': ('日本', () async {
        await steps(nihon);
        _system
          ..compose('')
          ..commit('日本')
          ..done();
      }),
      // Windows gives the word while it is still open, and ends it with another message.
      'Japanese, as on Windows': ('日本', () async {
        await steps(nihon);
        _system
          ..commit('日本', keeps: true)
          ..done();
      }),
      'Chinese, two words without a pause': ('你好世界', () async {
        await steps(nihao);
        _system
          ..commit('你好', keeps: true)
          ..done()
          ..compose('s');
        await nap(pause);
        await steps(['sh', 'shi', 'shi j', 'shi jie']);
        _system
          ..commit('世界', keeps: true)
          ..done();
      }),
      'Chinese, and a letter right after it': ('你好a', () async {
        await steps(nihao);
        _system
          ..commit('你好')
          ..type('a');
      }),
      // The terminal clears its field then.
      'a letter half a second after the others': ('lsx', () async {
        for (final letter in ['l', 's']) {
          _system.type(letter);
        }
        await nap(505);
        _system.type('x');
      }),
      'Japanese, slowly, right after a letter': ('a日本', () async {
        _system.type('a');
        await steps(nihon);
        await nap(600);
        _system.commit('日本');
      }),
      'given up': ('', () async {
        await steps(nihon.sublist(0, 4));
        _system
          ..compose('')
          ..done();
      }),
    };
    // The system hears of the app only a little later.
    for (final late in [0, 15]) {
      _system.late = Duration(milliseconds: late);
      final end = late == 0 ? '' : ', slow system';
      cafe.desk.showTab('daily', 'Code');
      await _until(() => _find<CodeEditor>() != null);
      _press(_boxOf<CodeEditor>().center);
      await _until(() => _system.hasField);
      await nap(100);
      final code = _widgetOf<CodeEditor>().controller;
      for (final MapEntry(key: name, value: (wanted, act)) in ways.entries) {
        code
          ..select(CodeLineSelection.collapsed(index: 2509, offset: 0))
          ..newLine()
          ..select(CodeLineSelection.collapsed(index: 2509, offset: 0))
          ..insert('ab')
          ..select(CodeLineSelection.collapsed(index: 2509, offset: 1));
        await nap(50);
        await act();
        await nap(80);
        final line = code.lines[2509].text;
        _together['editor: $name$end'] = line == 'a${wanted}b' && !code.composing.isValid ? 'once and whole' : 'WRONG: $line';
      }
      cafe.desk.shell!.takesFocus = true;
      cafe.desk.showOfProject('Terminal');
      await _until(() => _system.hasField && cafe.desk.shell!.focus.hasFocus);
      await nap(100);
      for (final MapEntry(key: name, value: (wanted, act)) in ways.entries) {
        core.typed.clear();
        await act();
        await nap(80);
        _together['terminal: $name$end'] = '${core.typed}' == wanted ? 'once and whole' : 'WRONG: ${core.typed}';
      }
    }
    _system.late = Duration.zero;
    await _clear();
  }

  // Whether the numbers can be believed.

  Future<void> prove() async {
    _shown.value = const _Bare();
    await _until(() => _system.hasField);
    await _typeAll(_written.substring(0, 10), 60);
    // In turns, so that whatever else the computer does meets both.
    for (var i = 0; i < 10; i++) {
      _speed.delay = i.isOdd ? _delay * 1000 : 0;
      (i.isOdd ? _late : _plain).addAll(await _typeAll(_written.substring(0, 8), 60));
    }
    _speed.delay = 0;
    await _clear();
  }
}

/// The board of one project, with the panel at the right, so that it shows many lines.
typedef _Opened = ({Desk desk, MadeUp core});

Future<_Opened> _open(Json project, {bool hasTerminal = false}) async {
  final core = MadeUp(_onePicture)..project = {...project, 'places': <String, dynamic>{}, 'placed': 0};
  final state = ValueNotifier(Project(core.project));
  core.onState = (text) => state.value = Project(jsonDecode(text) as Json);
  final areas = Part.split('row', [Part.cards(), Part.tabs(tabs)], const [1, 1]), arranging = Arranging(core, Arrangement.of(areas, isHidden: false));
  final server = Server(core, 1, ears: Ears.of(core).hear), telling = Telling(), leaving = <int, Future<bool> Function(void Function() show)>{};
  _shown.value = ValueListenableBuilder(valueListenable: state, builder: (_, state, _) => Board(
    at: 1, state: state, server: server, arranging: arranging, hasTerminal: hasTerminal, isTelling: telling, leaving: leaving, isUnderTab: true,
  ));
  await _until(() => _find<Board>() != null);
  await nap(100);
  // Only the board knows its desk.
  return (desk: ((_find<Board>()! as StatefulElement).state as dynamic).desk as Desk, core: core);
}

late Uint8List _onePicture;

Future<void> _clear() async {
  _shown.value = const SizedBox();
  await _speed.endOfFrame;
  await nap(50);
}

Future<void> _until(bool Function() isSo) async {
  for (var i = 0; i < 300; i++) {
    if (isSo()) return;
    await nap(10);
  }
  throw StateError('it waited 3 seconds for nothing');
}

Element? _find<T extends Widget>() {
  Element? found;
  void look(Element one) => one.widget is T ? found ??= one : one.visitChildren(look);
  _speed.rootElement!.visitChildren(look);
  return found;
}

T _widgetOf<T extends Widget>() => _find<T>()!.widget as T;
S _stateOf<S extends State>() {
  S? found;
  void look(Element one) => one is StatefulElement && one.state is S ? found ??= one.state as S : one.visitChildren(look);
  _speed.rootElement!.visitChildren(look);
  return found!;
}

Rect _boxOf<T extends Widget>() {
  final box = _find<T>()!.renderObject! as RenderBox;
  return box.localToGlobal(Offset.zero) & box.size;
}

void _press(Offset at) => GestureBinding.instance
  ..handlePointerEvent(PointerDownEvent(pointer: 9, kind: PointerDeviceKind.mouse, position: at))
  ..handlePointerEvent(PointerUpEvent(pointer: 9, kind: PointerDeviceKind.mouse, position: at));

/// Takes letters and draws a line for each, and nothing else.
class _Bare extends StatefulWidget {
  const _Bare();
  @override
  State<_Bare> createState() => _BareState();
}

class _BareState extends State<_Bare> with TextInputClient {
  final _count = ValueNotifier(0);
  TextInputConnection? _connection;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _connection ??= TextInput.attach(this, TextInputConfiguration(viewId: View.of(context).viewId))
      ..show()
      ..setEditingState(TextEditingValue.empty);
  }

  @override
  void dispose() {
    _connection?.close();
    _count.dispose();
    super.dispose();
  }

  @override
  void updateEditingValue(TextEditingValue value) => _count.value += 1;
  @override
  TextEditingValue? get currentTextEditingValue => null;
  @override
  AutofillScope? get currentAutofillScope => null;
  @override
  void performAction(TextInputAction action) {}
  @override
  void performPrivateCommand(String action, Json data) {}
  @override
  void updateFloatingCursor(RawFloatingCursorPoint point) {}
  @override
  void showAutocorrectionPromptRect(int start, int end) {}
  @override
  void connectionClosed() {}

  @override
  Widget build(BuildContext context) => CustomPaint(painter: _Lines(_count), size: Size.infinite);
}

class _Lines extends CustomPainter {
  _Lines(this.count) : super(repaint: count);
  final ValueNotifier<int> count;
  @override
  void paint(ui.Canvas canvas, Size size) => canvas.drawRect(Rect.fromLTWH(3.0 * (count.value % 200), 0, 1, 16), Paint()..color = const Color(0xff3b82f6));
  @override
  bool shouldRepaint(_Lines old) => false;
}
