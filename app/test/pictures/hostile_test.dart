// Makes drawings that try to hold up the window, out of all that a drawing can have, and looks how
// long each takes. A few of them each time. For more of them, and for one of them again:
//
// HOSTILE=300 flutter test test/pictures/hostile_test.dart     (for 300 seconds)
// HOSTILE_FROM=1234 flutter test test/pictures/hostile_test.dart

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:cakrawala_app/pictures/svg.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

const _largest = 1000000;

class Hostile {
  Hostile(int seed, this.pictures) : _random = Random(seed);
  final Random _random;

  /// One with everything in large numbers is refused at once. What is just not refused is what takes long.
  late final _boldness = 0.3 + 0.7 * _random.nextDouble();

  /// Addresses of pictures, small and large ones.
  final List<String> pictures;
  final _defs = StringBuffer(), _names = <String, List<String>>{};
  int _count = 0;

  bool _maybe([double share = 0.5]) => _random.nextDouble() < share;
  T _one<T>(List<T> all) => all[_random.nextInt(all.length)];

  /// From 1 to `most`, and as often a few as very many.
  int _many(int most) => exp(_random.nextDouble() * _boldness * log(max(1, most))).round();

  String _number() => _one(['0', '1', '.5', '-1', '9', '50', '99', '100', '1e3', '1e6', '1e9', '1e-3', '1e-9', '-50', '10%', '100%', '${_random.nextInt(100)}', '${_random.nextDouble() * 100}']);
  String _place() => '${_random.nextInt(1000) / 10}';

  /// A list that is mostly short.
  String _long(String Function() one, [int most = 200000]) => [for (var i = _many(_maybe(0.3) ? most : 20); i > 0; i--) one()].join(' ');

  String _path() {
    final n = _many(_maybe(0.4) ? 60000 : 50), kind = _random.nextInt(7), step = _random.nextInt(97) + 1;
    return 'M0 0${[for (var i = 1; i <= n; i++) switch (kind) {
      0 => 'L${i * 7919 % 100} ${i * 6101 % 100}',
      1 => 'L${(i * 100 / n).toStringAsFixed(3)} ${i.isEven ? 0 : 100}',
      2 => 'C${i * step % 100} ${i * 31 % 100} ${i * 17 % 100} 0 ${i * 13 % 100} 99',
      3 => 'A${_number().replaceAll('%', '')} 50 ${i % 90} ${i % 2} 1 ${i * step % 100} ${i * 7 % 100}',
      4 => 'M${i * step % 100} ${i * 6101 % 100}h1v1z',
      5 => 'M${i * step % 100} 0V100',
      _ => 'h${i.isEven ? 100 : -100}',
    }].join()}';
  }

  String? _url(String kind) => switch (_names[kind]) { null => null, final names => 'url(#${_one(names)})' };

  String _turn() => switch (_random.nextInt(5)) {
    0 => 'scale(${_one(['.01', '.5', '2', '100', '1e6'])})', 1 => 'rotate(${_random.nextInt(360)} 50 50)', 2 => 'skewX(${_one(['10', '80', '89.99'])})',
    3 => 'translate(${_place()} ${_place()})', _ => 'matrix(${_one(['1', '100'])} 0 0 ${_one(['1', '.01'])} 0 0)',
  };

  /// How a part looks: in values of its own, in a style, or by a rule.
  String _look({double share = 0.25}) {
    final all = <String, String>{};
    void add(String name, String? Function() value) {
      if (_maybe(share)) if (value() case final value?) all[name] = value;
    }

    add('fill', () => _maybe() ? _url('pattern') : _maybe() ? _url('fade') : _one(['red', 'none', 'none', 'rgba(9,9,9,.5)', '#12345678']));
    add('stroke', () => _maybe(0.3) ? _url('fade') : _one(['red', 'blue', 'rgba(9,9,9,.5)', 'none']));
    add('stroke-width', () => _one(['.1', '1', '5', '50', '1e4', '10%']));
    add('stroke-linejoin', () => _one(['round', 'miter', 'bevel']));
    add('stroke-dasharray', () => _one(['1', '5 5', '.01', '0 1', '100', _long(() => '1', 400)]));
    add('fill-opacity', () => '.5');
    add('fill-rule', () => 'evenodd');
    add('opacity', () => '.${_random.nextInt(9)}');
    add('clip-path', () => _url('clip'));
    add('mask', () => _url('mask'));
    add('filter', () => _url('filter'));
    add('marker-mid', () => _url('marker'));
    add('marker-start', () => _url('marker'));
    add('transform', () => _maybe(0.1) ? _long(_turn, 40) : _turn());
    add('font-size', () => _one(['1', '10', '100', '1e5']));
    add('font-family', () => _maybe(0.3) ? _long(() => 'f${_random.nextInt(999)},', 150) : 'serif');
    add('letter-spacing', () => _one(['-5', '0', '100']));
    if (_maybe(0.1)) all['a'] = 'b;' * _many(100000);
    final asStyle = _maybe(0.3);
    return [
      if (_maybe(0.3)) 'class="${_long(() => 'c${_random.nextInt(50)}', 20000)}"',
      asStyle ? 'style="${all.entries.map((one) => '${one.key}:${one.value}').join(';')}"' : all.entries.map((one) => '${one.key}="${one.value}"').join(' '),
    ].join(' ');
  }

  String _shape() => switch (_random.nextInt(11)) {
    0 || 1 => '<rect width="${_one(['1', '9', '100', '1e6'])}" height="${_one(['1', '100'])}" ${_look()}/>',
    2 => '<circle cx="${_place()}" cy="${_place()}" r="${_one(['1', '50', '1e5'])}" ${_look()}/>',
    3 || 4 || 5 => '<path d="${_path()}" ${_look()}/>',
    6 => '<polyline points="${_long(_place, 100000)}" ${_look()}/>',
    7 => '<line x2="${_number()}" y2="${_number()}" ${_look(share: 0.5)}/>',
    8 => '<text x="${_long(_place, 20000)}" dy="${_long(() => '1', 20)}" ${_look()}>${_words()}</text>',
    9 => '<image width="${_one(['1', '100'])}" height="${_one(['1', '100'])}" href="${_one(pictures)}" ${_look(share: 0.1)}/>',
    _ => '<svg viewBox="${_number()} 0 ${_one(['1', '100'])} 100" width="${_number()}">${_inside(2)}</svg>',
  };

  String _words() {
    final n = _many(_maybe(0.3) ? 100000 : 30), kind = _random.nextInt(5);
    return switch (kind) {
      0 => 'x' * n, 1 => ' ' * n, 2 => 'a<tspan dx="1">b</tspan>' * (n ~/ 10 + 1), 3 => String.fromCharCodes([for (var i = 0; i < n ~/ 3 + 1; i++) 0x300 + i * 7 % 0xa000]),
      _ => 'a${'\u0301' * n}',
    };
  }

  /// Parts that can stand anywhere, some of them the same ones again and again.
  String _inside(int most) => [
    for (var i = 1 + _random.nextInt(most); i > 0; i--) switch (_names['part']) {
      final names? when _maybe(0.6) => '<use href="#${_one(names)}" x="${_random.nextInt(9)}" ${_maybe(0.2) ? _look(share: 0.1) : ''}/>' * _many(_maybe(0.3) ? 20000 : 20),
      _ => _maybe(0.2) ? _shape() * _many(200) : _shape(),
    },
  ].join();

  String _step() => switch (_random.nextInt(9)) {
    0 => '<feGaussianBlur stdDeviation="${_one(['.1', '1', '5', '50', '1e9', '50 0', '0 500'])}"', 1 => '<feOffset dx="${_number()}"', 2 => '<feFlood flood-color="red"',
    3 => '<feColorMatrix type="${_one(['saturate', 'matrix', 'luminanceToAlpha'])}" values="${_maybe() ? '.5' : ''}"', 4 => '<feBlend mode="${_one(['multiply', 'normal', 'luminosity'])}" in2="${_result()}"',
    5 => '<feComposite operator="${_one(['in', 'out', 'atop', 'over', 'xor'])}" in2="${_result()}"', 6 => '<feDropShadow',
    7 when _names['part'] != null => '<feImage href="#${_one(_names['part']!)}"', _ => '<feMerge',
  };
  String _result() => _one(['SourceGraphic', 'SourceAlpha', 'r0', 'r1', 'r2', 'r3']);

  void _define() {
    final kind = _one(['pattern', 'fade', 'clip', 'mask', 'filter', 'filter', 'marker', 'part', 'part', 'part']), id = 'n${_count++}';
    final units = _maybe() ? 'userSpaceOnUse' : 'objectBoundingBox';
    final text = switch (kind) {
      'pattern' => '<pattern id="$id" patternUnits="$units" width="${_one(['.1', '1', '5', '100'])}" height="${_one(['.1', '1', '5', '100'])}" ${_maybe(0.3) ? 'patternTransform="${_turn()}"' : ''}>${_inside(2)}</pattern>',
      'fade' => '<${_one(['linear', 'radial'])}Gradient id="$id" gradientUnits="$units" spreadMethod="${_one(['pad', 'repeat', 'reflect'])}" ${_names['fade'] != null && _maybe() ? 'href="#${_one(_names['fade']!)}"' : ''}>'
          '${_maybe() ? [for (var i = 0, n = _many(_maybe(0.2) ? 10000 : 5); i <= n; i++) '<stop offset="${i / n}" stop-color="${_one(['red', 'blue', '#1234'])}"/>'].join() : ''}'.let((text) => '$text</${text.substring(1, 15)}>'),
      'clip' => '<clipPath id="$id" clipPathUnits="$units" ${_maybe(0.2) && _names['clip'] != null ? 'clip-path="${_url('clip')}"' : ''}>${_maybe(0.3) ? _shape() * _many(500) : _inside(4)}</clipPath>',
      'mask' => '<mask id="$id" maskUnits="$units" maskContentUnits="$units">${_inside(3)}</mask>',
      'filter' => '<filter id="$id" filterUnits="$units" ${_maybe(0.3) ? 'x="-9" y="-9" width="99" height="99"' : ''} ${_maybe(0.3) ? 'color-interpolation-filters="sRGB"' : ''}>${[
        for (var i = 0, n = _many(_maybe(0.1) ? 150 : 8); i < n; i++) _step().let((step) => step.startsWith('<feMerge')
            ? '$step result="r${i % 4}">${'<feMergeNode in="${_result()}"/>' * _many(30)}</feMerge>' : '$step in="${_result()}" result="r${i % 4}"/>'),
      ].join()}</filter>',
      'marker' => '<marker id="$id" orient="auto" markerWidth="${_one(['1', '3', '100'])}" viewBox="0 0 100 100" ${_maybe(0.3) ? 'markerUnits="userSpaceOnUse"' : ''}>${_inside(2)}</marker>',
      _ => '<g id="$id" ${_look(share: 0.15)}>${_inside(3)}</g>',
    };
    if (_defs.length + text.length > _largest * 0.8) return;
    _defs.write(kind == 'part' ? '<defs>$text</defs>' : text);
    (_names[kind] ??= []).add(id);
  }

  String get drawing {
    for (var i = _random.nextInt(14); i >= 0; i--) {
      _define();
    }
    final rules = !_maybe(0.3) ? '' : '<style>${[
      for (var i = _many(3000); i > 0; i--)
        '${[for (var n = _random.nextInt(5); n > 0; n--) _one(['g', '.c${_random.nextInt(50)}', '*', 'svg >'])].join(' ')} ${_one(['rect', 'path', '.c${_random.nextInt(50)}'])}{${_one(['fill:red', 'opacity:.9', 'stroke:blue'])}}',
    ].join()}</style>';
    final body = StringBuffer();
    for (var i = _random.nextInt(4); i >= 0; i--) {
      final text = _inside(3), deep = _maybe(0.2) ? _many(190) : 0, group = '<g ${_look(share: 0.1)}>';
      final whole = '${group * deep}$text${'</g>' * deep}';
      if (_defs.length + body.length + whole.length < _largest) body.write(whole * (_maybe(0.3) ? _many((_largest - _defs.length - body.length) ~/ whole.length) : 1));
    }
    final size = _one(['viewBox="0 0 100 100"', 'viewBox="0 0 100 100"', 'viewBox="0 0 1000 1000"', 'viewBox="0 0 1 1"', 'viewBox="0 0 100 1"', 'width="100" height="100"']);
    return '<svg xmlns="http://www.w3.org/2000/svg" $size>$rules$_defs$body</svg>';
  }
}

extension<T> on T {
  R let<R>(R Function(T) then) => then(this);
}

/// A plain picture of this size, as an address.
Future<String> _picture(int side) async {
  final recorder = ui.PictureRecorder();
  Canvas(recorder).drawCircle(Offset(side / 2, side / 2), side / 2, Paint());
  final image = await recorder.endRecording().toImage(side, side), bytes = await image.toByteData(format: ui.ImageByteFormat.png);
  return 'data:image/png;base64,${base64.encode(bytes!.buffer.asUint8List())}';
}

/// How long it takes to paint a place once that lets half of what is behind it through, times 100.
Future<double> _usual() async {
  final recorder = ui.PictureRecorder(), canvas = Canvas(recorder), paint = Paint()..color = const Color(0x80ff0000);
  for (var i = 0; i < 100; i++) {
    canvas.drawRect(const Rect.fromLTWH(0, 0, 1200, 1200), paint);
  }
  final watch = Stopwatch()..start();
  (await recorder.endRecording().toImage(1200, 1200)).dispose();
  return watch.elapsedMicroseconds / 1000;
}

void main() {
  final environment = Platform.environment, seconds = int.parse(environment['HOSTILE'] ?? '0'), from = int.parse(environment['HOSTILE_FROM'] ?? '1');
  testWidgets('drawings that anybody could make to hold up the window do not', (tester) async {
    await tester.runAsync(() async {
      final pictures = [await _picture(2), await _picture(2500)], whole = Stopwatch()..start(), slow = <String>[], notes = environment['HOSTILE_NOTES'];
      await _usual();
      var drawn = 0, seed = from;
      for (; seconds > 0 ? whole.elapsed.inSeconds < seconds : seed < from + (environment['HOSTILE_FROM'] == null ? 60 : 1); seed++) {
        final text = Hostile(seed, pictures).drawing, bytes = utf8.encode(text);
        if (notes != null) {
          File('$notes/now.txt').writeAsStringSync('$seed');
          if (environment['HOSTILE_FROM'] != null && seconds == 0) File('$notes/$seed.svg').writeAsStringSync(text);
        }
        if (bytes.length > _largest * 1.1) continue;
        final before = ProcessInfo.currentRss;
        // How long nothing else had its turn, and not how long it was read in all.
        final watch = Stopwatch()..start();
        var held = 0, last = 0;
        void turn() {
          held = max(held, watch.elapsedMilliseconds - last);
          last = watch.elapsedMilliseconds;
        }

        final turns = Timer.periodic(const Duration(milliseconds: 1), (_) => turn());
        final (:drawing, :wrong) = await readSvg(bytes);
        turn();
        turns.cancel();
        final read = watch.elapsedMilliseconds;
        (await drawing?.toImage(1200))?.dispose();
        drawing?.dispose();
        final painted = watch.elapsedMilliseconds - read;
        if (drawing != null) drawn++;
        final memory = (ProcessInfo.currentRss - before) ~/ 1048576;
        // The other work of the computer counts for both.
        if (held > 1000 || painted > 1000 || memory > 500) {
          final usual = await _usual(), line = '$seed: ${bytes.length ~/ 1000} KB, held $held ms, read $read ms, painted $painted ms (usual ${usual.round()}), $memory MB more, ${wrong ?? drawing?.missing}';
          if (notes != null) File('$notes/slow.txt').writeAsStringSync('$line\n', mode: FileMode.append);
          if (held > 3000 || painted > max(4000, usual * 5) || memory > 1500) slow.add(line);
        }
      }
      if (seconds > 0) debugPrint('${seed - from} drawings, $drawn of them drawn');
      expect(slow, isEmpty);
    });
  }, timeout: const Timeout(Duration(hours: 1)));
}
