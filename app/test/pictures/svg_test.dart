import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:cakrawala_app/pictures/svg.dart';
import 'package:cakrawala_app/pictures/picture_of.dart';
import 'package:cakrawala_app/pictures/xml.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

Uint8List bytesOf(String text) => utf8.encode(text);

/// With the usual start, around these parts.
String svg(String inside, {String more = ''}) => '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 100 100" $more>$inside</svg>';

Future<List<String>> missingIn(String inside) async {
  final (:drawing, :wrong) = await readSvg(bytesOf(svg('<rect width="9" height="9"/>$inside')));
  expect(wrong, null);
  addTearDown(drawing!.dispose);
  return drawing.missing;
}

/// On white, as RGBA.
Future<Uint8List> pixelsOf(ui.Image image) async {
  final recorder = ui.PictureRecorder();
  Canvas(recorder)
    ..drawColor(const Color(0xffffffff), BlendMode.src)
    ..drawImage(image, Offset.zero, Paint());
  final whole = await recorder.endRecording().toImage(image.width, image.height);
  return (await whole.toByteData())!.buffer.asUint8List();
}

/// The colour at a place from 0 to 100 of a square drawing.
Future<Color> at(String inside, double x, double y, {String more = ''}) async {
  final (:drawing, :wrong) = await readSvg(bytesOf(svg(inside, more: more)));
  expect(wrong, null, reason: inside);
  final image = await drawing!.toImage(200), pixels = await pixelsOf(image), i = ((y * 2).floor() * image.width + (x * 2).floor()) * 4;
  drawing.dispose();
  return Color.fromARGB(pixels[i + 3], pixels[i], pixels[i + 1], pixels[i + 2]);
}

void main() {
  group('like in Chrome', () {
    // How far the colours are apart, from 0 to 255 over the whole picture. The edges of letters and
    // lines are never quite the same. Those of R are without their words, whose letters are not here.
    const apart = {
      'graphviz': 1.5, 'illustrator': 0.5, 'inkscape': 1.0, 'many-kinds': 1.5, 'matplotlib-four': 0.5, 'matplotlib-pie': 0.5, 'matplotlib-polar': 1.0, 'matplotlib-words': 1.5, 'matplotlib-triangles': 1.0, 'r-cairo': 1.0, 'r-svglite': 0.5, 'r-svglite-mask': 0.5, 'signs-on-lines': 0.5,
    };
    for (final MapEntry(key: name, value: most) in apart.entries) {
      testWidgets(name, (tester) async {
        await tester.runAsync(() async {
          await letters();
          final (:drawing, :wrong) = await readSvg(await File('test/pictures/files/$name.svg').readAsBytes());
          expect([wrong, drawing?.missing], [null, isEmpty]);
          final own = await drawing!.toImage(480), codec = await ui.instantiateImageCodec(await File('test/pictures/files/$name.png').readAsBytes());
          final other = (await codec.getNextFrame()).image, a = await pixelsOf(own), b = await pixelsOf(other);
          if (Platform.environment['SEE'] case final folder?) {
            File('$folder/svg-$name.png')
              ..createSync(recursive: true)
              ..writeAsBytesSync((await own.toByteData(format: ui.ImageByteFormat.png))!.buffer.asUint8List());
          }
          expect([own.width, own.height], [other.width, other.height]);
          var sum = 0;
          for (var i = 0; i < a.length; i++) {
            sum += (a[i] - b[i]).abs();
          }
          final mean = sum / (a.length * 3 / 4);
          printOnFailure('$name: $mean');
          if (Platform.environment['SEE'] != null) debugPrint('$name: $mean');
          expect(mean, lessThan(most));
        });
      });
    }
  });

  const red = Color(0xffff0000), green = Color(0xff008000), blue = Color(0xff0000ff), white = Color(0xffffffff);

  testWidgets('what stands closer to a part counts more', (tester) async {
    await tester.runAsync(() async {
      const rules = '<style>rect{fill:green} .a{fill:blue} #b{fill:red} g rect{fill:pink} @media print{rect{fill:black}}</style>';
      expect(await at('<rect width="100" height="100" fill="red"/>', 50, 50), red);
      expect(await at('$rules<rect width="100" height="100" fill="red"/>', 50, 50), green);
      expect(await at('$rules<rect class="x a" width="100" height="100"/>', 50, 50), blue);
      expect(await at('$rules<rect class="a" id="b" width="100" height="100"/>', 50, 50), red);
      expect(await at('$rules<rect class="a" id="b" style="fill: #008000 !important" width="100" height="100"/>', 50, 50), green);
      expect(await at('<g fill="blue" color="red"><rect width="50" height="100"/><rect x="50" width="50" height="100" fill="currentColor"/></g>', 75, 50), red);
      expect(await missingIn(rules), ['some rules of its styles']);
    });
  });

  testWidgets('a rule for a part in another one', (tester) async {
    await tester.runAsync(() async {
      // R writes its plots like this.
      const rules = '<style>.plot path, .plot rect{fill:none;stroke:none} .plot g.words path{fill:inherit} svg > g > rect.near{fill:blue} g > .far{fill:blue}</style>';
      const whole = 'width="100" height="100"', path = '<path d="M0 0H100V100H0z"/>';
      expect(await at('$rules<rect $whole fill="red"/><g class="plot"><g>$path<rect $whole/></g></g>', 50, 50), red);
      expect(await at('$rules<g class="plot"><g class="words" fill="green">$path</g></g>', 50, 50), green);
      expect(await at('$rules<g class="words" fill="green">$path</g>', 50, 50), green);
      expect(await at('$rules<g><rect class="near" $whole/></g>', 50, 50), blue);
      expect(await at('$rules<g><a><rect class="near far" fill="green" $whole/></a></g>', 50, 50), green);
      // What a `use` shows is where it is written.
      expect(await at('$rules<rect $whole fill="blue"/><g class="plot"><path id="p" d="M0 0H100V100H0z"/></g><use href="#p" fill="red"/>', 50, 50), blue);
      expect(await missingIn(rules), isEmpty);
      expect(await missingIn('<style>a b c d e f g h i{fill:red} g ~ rect{fill:red} rect:hover{fill:red} g[id]{fill:red}</style>'), ['some rules of its styles']);
    });
  });

  testWidgets('places, sizes and turns', (tester) async {
    await tester.runAsync(() async {
      const square = '<rect width="10" height="10" fill="red"';
      expect(await at('$square transform="translate(40,40) scale(2)"/>', 55, 55), red);
      expect(await at('$square transform="translate(40,40) scale(2)"/>', 35, 55), white);
      expect(await at('$square transform="rotate(180 25 25)"/>', 45, 45), red);
      expect(await at('$square transform="matrix(1 0 0 1 80 80)"/>', 85, 85), red);
      expect(await at('<rect x="1cm" y="0.1in" width="50%" height="10pt" fill="red"/>', 80, 20), red);
      expect(await at('<path d="M10 10h20v20h-20zm50 0h20v20H60z" fill="red"/>', 70, 20), red);
      expect(await at('<path d="M0 0h100v100h-100zM20 20h60v60h-60z" fill-rule="evenodd" fill="red"/>', 50, 50), white);
      expect(await at('<path d="M10 50a40 40 0 0180 0z" fill="red"/>', 50, 20), red);
      expect(await at('<path d="M0 0L100 0 100 100 0 100z L 5 q" fill="red"/>', 50, 50), red, reason: 'it goes as far as it can be read');
    });
  });

  testWidgets('what it has from another part', (tester) async {
    await tester.runAsync(() async {
      expect(await at('<defs><rect id="r" width="20" height="20"/></defs><use xlink:href="#r" x="40" y="40" fill="red"/>', 50, 50), red);
      expect(await at('<rect width="100" height="100" fill="url(#nothing) blue"/>', 50, 50), blue);
      expect(await at('<rect width="100" height="100" fill="green"/><rect width="100" height="100" fill="url(#nothing)"/>', 50, 50), green);
      expect(await at('<linearGradient id="a"><stop stop-color="red"/></linearGradient><rect width="100" height="100" fill="url(#a)"/>', 50, 50), red);
      expect(await at('<clipPath id="c"><circle cx="50" cy="50" r="10"/></clipPath><rect clip-path="url(#c)" width="100" height="100" fill="red"/>', 50, 50), red);
      expect(await at('<clipPath id="c"/><rect clip-path="url(#c)" width="100" height="100" fill="red"/>', 50, 50), white);
    });
  });

  testWidgets('a pattern starts at its own place and has no seams', (tester) async {
    await tester.runAsync(() async {
      String pattern(String inside, {String more = 'x="10" width="40"'}) =>
          '<pattern id="p" patternUnits="userSpaceOnUse" $more height="99.7">$inside</pattern><rect width="100" height="100" fill="blue"/><rect width="100" height="100" fill="url(#p)"/>';
      final one = pattern('<rect width="5" height="100" fill="red"/>');
      expect([await at(one, 12, 50), await at(one, 2, 50), await at(one, 20, 50), await at(one, 52, 50)], [red, blue, blue, red]);
      // Where one tile ends and the next starts, in the middle of a point.
      final full = pattern('<rect width="100" height="100" fill="red"/>', more: 'width="7.13"');
      for (var i = 0; i < 40; i++) {
        expect(await at(full, 40 + i / 2, 50), red);
      }
    });
  });

  testWidgets('a mask hides what is dark in it', (tester) async {
    await tester.runAsync(() async {
      // On blue, a red part with this mask.
      String masked(String mask, {String more = '', String part = '<rect width="100" height="100" fill="red" mask="url(#m)"/>'}) =>
          '<mask id="m" $more>$mask</mask><rect width="100" height="100" fill="blue"/>$part';
      const half = '<rect width="50" height="100" fill="white"/>';
      expect([await at(masked(half), 20, 50), await at(masked(half), 80, 50)], [red, blue]);
      expect(await at(masked('<rect width="100" height="100"/>'), 50, 50), blue, reason: 'black hides');
      expect(await at(masked('<rect width="100" height="100"/>', more: 'mask-type="alpha"'), 50, 50), red);
      expect(await at(masked('<rect width="100" height="100"/>', more: 'style="mask-type: alpha"'), 50, 50), red);
      expect((await at(masked('<rect width="100" height="100" fill="white" fill-opacity=".5"/>'), 50, 50)).r, closeTo(0.5, 0.01));
      expect((await at(masked('<rect width="100" height="100" fill="lime"/>'), 50, 50)).r, closeTo(0.715, 0.01));
      expect(await at(masked(half, part: '<g mask="url(#m)" opacity=".999"><rect width="100" height="100" fill="red"/><circle/></g>'), 80, 50), blue);
      expect(await at(masked(half, part: '<g transform="translate(50)"><rect width="100" height="100" fill="red" mask="url(#m)"/></g>'), 80, 50), red);
      // Its own place and size, and those of the part.
      expect(await at(masked('<rect width="100" height="100" fill="white"/>', more: 'x="0" width=".5"'), 80, 50), blue);
      expect(await at(masked('<rect width="100" height="100" fill="white"/>', more: 'maskUnits="userSpaceOnUse" x="0" y="0" width="50" height="100"'), 80, 50), blue);
      expect(await at(masked('<rect width=".5" height="1" fill="white"/>', more: 'maskContentUnits="objectBoundingBox"'), 20, 50), red);
      expect(await at(masked('<rect width=".5" height="1" fill="white"/>', more: 'maskContentUnits="objectBoundingBox"'), 80, 50), blue);
      // One in another, and one that is not there.
      final both = '<mask id="n"><rect height="50" width="100" fill="white"/></mask>${masked(half, more: 'mask="url(#n)"')}';
      expect([await at(both, 20, 20), await at(both, 20, 80), await at(both, 80, 20)], [red, blue, blue]);
      expect(await at('<rect width="100" height="100" fill="red" mask="url(#m)"/>', 50, 50), red);
      expect(await missingIn(masked(half)), isEmpty);
    });
  });

  testWidgets('filters for shadows, colours and parts that are put together', (tester) async {
    await tester.runAsync(() async {
      // A square from 20 to 60 with this filter, on white.
      String filtered(String steps, {String more = 'color-interpolation-filters="sRGB"', String fill = 'red'}) =>
          '<filter id="f" x="-1" y="-1" width="3" height="3" $more>$steps</filter><rect x="20" y="20" width="40" height="40" fill="$fill" filter="url(#f)"/>';
      expect(await at('<rect width="9" height="9"/>${filtered('')}', 40, 40), white, reason: 'one without steps shows nothing');
      final moved = filtered('<feOffset dx="30"/>');
      expect([await at(moved, 25, 40), await at(moved, 80, 40)], [white, red]);
      final shadow = filtered('<feGaussianBlur in="SourceAlpha" stdDeviation="2"/><feOffset dx="20" dy="20"/><feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge>');
      expect([await at(shadow, 40, 40), (await at(shadow, 70, 70)).r < 0.05, await at(shadow, 90, 40)], [red, true, white]);
      final short = await at(filtered('<feDropShadow dx="20" dy="20" stdDeviation="1" flood-color="blue" flood-opacity=".5"/>'), 70, 70);
      expect([short.r, short.b], [closeTo(0.5, 0.01), 1]);
      final blurred = await at(filtered('<feGaussianBlur stdDeviation="4"/>'), 20, 40);
      expect(blurred.g, closeTo(0.5, 0.05));
      expect(await at(filtered('<feColorMatrix values="0 0 0 0 0  0 0 0 0 0  1 0 0 0 0  0 0 0 1 0"/>'), 40, 40), blue);
      expect(await at(filtered('<feColorMatrix type="hueRotate" values="0"/>'), 40, 40), red);
      // With light: half as much of it still looks quite bright.
      const half = '<feColorMatrix values=".5 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 1 0"/>';
      expect((await at(filtered(half), 40, 40)).r, closeTo(0.5, 0.01));
      expect((await at(filtered(half, more: ''), 40, 40)).r, closeTo(0.735, 0.01));
      expect((await at(filtered('<feComponentTransfer><feFuncA type="linear" slope=".5"/></feComponentTransfer>'), 40, 40)).g, closeTo(0.5, 0.01));
      expect(await at(filtered('<feFlood flood-color="blue"/><feComposite in2="SourceAlpha" operator="in"/>'), 40, 40), blue);
      expect(await at(filtered('<feFlood flood-color="blue"/><feComposite in2="SourceAlpha" operator="in"/>'), 70, 40), white);
      expect(await at(filtered('<feFlood flood-color="blue" result="b"/><feBlend mode="multiply" in="SourceGraphic" in2="b"/>'), 40, 40), const Color(0xff000000));
      // Cairo puts two parts of the file together, for an R plot with a picture in it.
      final both = filtered(
        '<feImage href="#one" result="a"/><feImage href="#two" result="b"/><feComposite in="a" in2="b" operator="arithmetic" k1="0" k2="1" k3="1" k4="0"/>', fill: 'black',
      );
      expect(await at('<defs><rect id="one" x="20" y="20" width="20" height="40" fill="red"/><rect id="two" x="40" y="20" width="20" height="40" fill="blue"/></defs>$both', 30, 40), red);
      expect(await at('<defs><rect id="one" x="20" y="20" width="20" height="40" fill="red"/><rect id="two" x="40" y="20" width="20" height="40" fill="blue"/></defs>$both', 50, 40), blue);
      expect(await at('<rect width="50" height="50" filter="url(#none)" fill="red"/>', 20, 20), red);
      expect(await missingIn(shadow + both), isEmpty);
    });
  });

  testWidgets('its size and proportions', (tester) async {
    await tester.runAsync(() async {
      Future<Size> size(String start) async {
        final (:drawing, :wrong) = await readSvg(bytesOf('<svg xmlns="http://www.w3.org/2000/svg" $start><rect width="5" height="5"/></svg>'));
        expect(wrong, null);
        addTearDown(drawing!.dispose);
        return drawing.size;
      }

      expect(await size('width="72pt" height="1in"'), const Size(96, 96));
      expect(await size('viewBox="0 0 20 10"'), const Size(20, 10));
      expect(await size('viewBox="0 0 20 10" width="100%"'), const Size(20, 10));
      expect(await size('viewBox="0 0 20 10" height="100"'), const Size(200, 100));
      expect(await size(''), const Size(300, 150));
    });
  });

  testWidgets('what it does not show is said', (tester) async {
    await tester.runAsync(() async {
      expect(await missingIn(''), isEmpty);
      expect(await missingIn('<filter id="f"><feTurbulence/></filter><g filter="url(#f)"><path d="M0 0h9" marker-end="url(#x)"/></g><g filter="blur(2px)"/>'), ['filters']);
      expect(await missingIn('<mask id="m" maskContentUnits="objectBoundingBox"/><g mask="url(#m)"/><g mask="linear-gradient(red, blue)"/>'), ['a mask by the size of a group', 'masks of another kind']);
      expect(await missingIn('<script>alert(1)</script><foreignObject><p>x</p></foreignObject>'), ['parts of a web page', 'scripts']);
      expect(await missingIn('<image href="https://example.org/a.png" width="9" height="9"/><image href="/etc/a.png"/><image href="file:///a.png"/>'), ['pictures from outside']);
      expect(await missingIn('<use href="other.svg#a"/>'), ['parts of other files']);
      expect(await missingIn('<image href="data:image/png;base64,AAAA"/>'), ['a picture that is broken']);
      expect(await missingIn('<image href="data:image/svg+xml;base64,AAAA"/>'), ['a picture of a kind that is not known']);
      expect(await missingIn('<rect width="9" height="9"><animate attributeName="x"/></rect><mesh/>'), ['"mesh"']);
      expect(await missingIn('<x:thing xmlns:x="http://example.org"><x:y/></x:thing>'), isEmpty);
    });
  });

  testWidgets('a hostile one ends with a reason, and soon', (tester) async {
    await tester.runAsync(() async {
      final others = <String>[];
      Future<void> ends(String name, String text, String? why, {int more = 2}) async {
        if (Platform.environment['ONLY'] case final only? when only != name) return;
        final watch = Stopwatch()..start();
        final (:drawing, :wrong) = await readSvg(bytesOf(text));
        final read = watch.elapsedMilliseconds;
        (await drawing?.toImage(1200))?.dispose();
        drawing?.dispose();
        if (Platform.environment['SEE'] != null) debugPrint('$name: $read ms, $wrong, ${watch.elapsedMilliseconds - read} ms to paint');
        if (wrong == why && watch.elapsedMilliseconds <= 10000) return;
        // Tests run a few times slower than the app, and on a busy computer much slower. One that is too slow is so each time.
        if (more > 0) return ends(name, text, why, more: more - 1);
        others.add('$name: $wrong, ${watch.elapsedMilliseconds} ms');
      }

      const full = 'width="100" height="100"', over = 'too much of it lies on each other';
      final wild = 'M0 0${[for (var i = 0; i < 20000; i++) 'L${i * 7919 % 100} ${i * 6101 % 100}'].join()}';
      const many = 'it has too many parts', deep = 'it is too deep', inItself = 'a part of it is in itself';
      final laughs = [for (var i = 1; i < 10; i++) '<!ENTITY l$i "${'&l${i - 1};' * 10}">'].join();
      await ends('laughs', '<!DOCTYPE svg [<!ENTITY l0 "ha">$laughs]><svg xmlns="http://www.w3.org/2000/svg"><text>&l9;</text></svg>', 'it uses &l9; and does not say in plain words what that is');
      await ends('long words', '<!DOCTYPE svg [<!ENTITY a "${'x' * 1000}">]>${svg('<text>${'&a;' * 100000}</text>')}', 'it is too large');
      await ends('a file', '<!DOCTYPE svg [<!ENTITY a SYSTEM "file:///etc/passwd">]>${svg('<text>&a;</text>')}', 'it uses &a; and does not say in plain words what that is');
      await ends('deep', svg('${'<g>' * 100000}<rect width="9" height="9"/>${'</g>' * 100000}'), deep);
      await ends('many', svg('<g/>' * 200000), many);
      await ends('spaces', svg('<g xmlns:a="b" ${[for (var i = 0; i < 200; i++) 'xmlns:p$i="u"'].join(' ')}/>'), many);
      await ends('itself', svg('<g id="a"><rect width="9" height="9"/><use href="#a"/></g>'), inItself);
      await ends('each other', svg('<g id="a"><use href="#b"/></g><g id="b"><use href="#a"/></g>'), inItself);
      await ends('symbols', svg('<symbol id="a"><use href="#a"/></symbol><use href="#a"/>'), inItself);
      await ends('clips', svg('<clipPath id="a" clip-path="url(#a)"><rect width="9" height="9"/></clipPath><rect clip-path="url(#a)" width="9" height="9"/>'), inItself);
      await ends('gradients', svg('<linearGradient id="a" href="#b"/><linearGradient id="b" href="#a"/><rect fill="url(#a)" width="9" height="9"/>'), inItself);
      await ends('patterns', svg('<pattern id="a" width="1" height="1"><rect fill="url(#a)" width="9" height="9"/></pattern><rect fill="url(#a)" width="9" height="9"/>'), inItself);
      await ends('masks', svg('<mask id="a"><rect mask="url(#b)" width="9" height="9"/></mask><mask id="b" mask="url(#a)"/><rect mask="url(#a)" width="9" height="9"/>'), inItself);
      final masks = [for (var i = 1; i < 30; i++) '<mask id="m$i">${'<rect mask="url(#m${i - 1})" width="9" height="9"/>' * 2}</mask>'].join();
      await ends('laughs with masks', svg('<mask id="m0"><rect width="9" height="9"/></mask>$masks<rect mask="url(#m29)" width="9" height="9"/>'), null);
      await ends('filters', svg('<filter id="a"><feImage href="#r"/></filter><rect id="r" filter="url(#a)" width="9" height="9"/>'), inItself);
      final steps = [for (var i = 1; i < 30; i++) '<feMerge result="r$i">${'<feMergeNode in="r${i - 1}"/>' * 10}</feMerge>'].join();
      await ends('laughs with filters', svg('<filter id="a"><feOffset result="r0"/>$steps</filter><rect filter="url(#a)" width="9" height="9"/>'), null);
      final shown = [for (var i = 1; i < 30; i++) '<filter id="f$i"><feImage href="#g${i - 1}" result="a"/><feMerge>${'<feMergeNode in="a"/>' * 10}</feMerge></filter><g id="g$i" filter="url(#f$i)"/>'].join();
      await ends('laughs with pictures', svg('<rect id="g0" width="9" height="9"/>$shown'), over);
      // A sign with itself on a line of its own has none there, as in a browser.
      await ends('signs', svg('<marker id="a"><path marker-start="url(#a)" d="M0 0h9" stroke="red"/></marker><path marker-start="url(#a)" d="M0 0h9" stroke="red"/>'), null);
      await ends('many signs', svg('<marker id="a"><circle r="3"/></marker><path marker-mid="url(#a)" stroke="red" fill="none" d="$wild"/>'), null);
      await ends('many signs of many parts', svg('<marker id="a">${'<circle r="3"/>' * 100}</marker><path marker-mid="url(#a)" stroke="red" fill="none" d="$wild"/>'), over);
      await ends('large signs', svg('<marker id="a" markerWidth="100" markerHeight="100"><rect $full fill-opacity=".5"/></marker><path marker-mid="url(#a)" d="$wild" fill="none" stroke="red"/>'), over);
      final uses = [for (var i = 1; i < 12; i++) '<g id="u$i">${'<use href="#u${i - 1}"/>' * 10}</g>'].join();
      await ends('laughs with use', svg('<g id="u0"><rect width="1" height="1"/></g>$uses'), many);
      await ends('unclosed', '<svg xmlns="http://www.w3.org/2000/svg"><g>', 'it is not whole, or it is no SVG');
      await ends('another kind', '<html xmlns="http://www.w3.org/1999/xhtml"/>', 'it is no SVG');
      await ends('empty', '', 'it is not whole, or it is no SVG');
      await ends('nothing in it', svg(''), 'there is nothing in it');
      await ends('only a script', svg('<script/>'), 'there is nothing in it but scripts');
      await ends('no size', '<svg xmlns="http://www.w3.org/2000/svg" width="0" height="5"/>', 'it has no size');
      await ends('thin', '<svg xmlns="http://www.w3.org/2000/svg" width="1e30" height="1e-30"><rect width="1" height="1"/></svg>', 'it has no size that can be shown');
      // These can be drawn, but not with everything.
      const line = '<path d="M0 0H100000" stroke="red"';
      await ends('dashes', svg('$line stroke-dasharray="0.00001"/>' * 100), null);
      await ends('tiles', svg('<pattern id="p" width=".00001" height=".00001"><rect width="1" height="1"/></pattern><rect fill="url(#p)" stroke="red" width="99" height="99"/>'), null);
      await ends('numbers', svg('<rect x="-1e999" width="1e999" height="1e999" transform="scale(1e200)"/><circle r="1e308"/><path d="M1e400 1e400L-1e400 5e5000a1e300 1e300 0 1 1 5 5" stroke="red"/><text font-size="1e300">x</text>'), null);
      await ends('spaces in values', svg('<rect width="9" height="9" fill="url(#a${' ' * 1000000}" transform="${'matrix(' * 100000}" stroke-width="${' ' * 1000000}"/>'), null);
      await ends('styles', svg('<style>${'a' * 1000000}${'/*' * 500000}</style><rect width="9" height="9"/>'), null);
      await ends('rules', svg('<style>${'.a{fill:red}' * 5000}</style>${'<rect class="a" width="9" height="9"/>' * 2000}'), many);
      await ends('rules in each other', svg('<style>${[for (var i = 0; i < 900; i++) 'g g g g g g g rect{x:y}'].join()}</style>${'<g>' * 150}${'<rect width="9" height="9"/>' * 2000}${'</g>' * 150}'), many);
      // Small files that would take minutes to paint.
      await ends('large layers', svg('<g opacity=".5"><rect $full/><rect width="50" height="50"/></g>' * 5000), over);
      await ends('large areas', svg('<rect $full fill-opacity=".5"/>' * 20000), over);
      await ends('large gradients', svg('<radialGradient id="a"><stop stop-color="red"/><stop offset="1"/></radialGradient>${'<rect $full fill="url(#a)"/>' * 9000}'), over);
      await ends('large pattern', svg('<pattern id="p" width="2" height="2" patternUnits="userSpaceOnUse">${'<rect $full fill-opacity=".1"/>' * 1000}</pattern><rect $full fill="url(#p)"/>'), many);
      await ends('large words', svg('<text font-size="100" fill-opacity=".5" letter-spacing="-60">${'x' * 100000}</text>'), over);
      await ends('wild lines', svg('<path id="a" fill="none" stroke="red" stroke-width=".3" d="${wild.substring(0, 800)}"/>${'<use href="#a"/>' * 9000}'), over);
      await ends('long line again', svg('<path id="a" d="$wild"/>${'<use href="#a"/>' * 5000}'), over);
      await ends('long clip again', svg('<clipPath id="a"><path d="$wild"/></clipPath>${'<rect clip-path="url(#a)" width="5" height="5"/>' * 5000}'), over);
      // Curves that cross each other many thousand times.
      String curves(int turn) => 'M0 0${[for (var i = 0; i < 400; i++) 'C${i * turn % 100} ${i * 31 % 100} ${i * 17 % 100} 0 ${i * 13 % 100} 99'].join()}z';
      await ends('crossed clips', svg('<clipPath id="a"><path d="${curves(37)}"/><path d="${curves(53)}"/><path d="${curves(71)}"/></clipPath><rect clip-path="url(#a)" $full/>'), null);
      await ends('large dashes', svg('<path d="${'M0 0L100 100L100 0L0 100' * 200}" stroke="red" fill="none" stroke-width="50" stroke-dasharray=".5"/>' * 5), null);
      await ends('long line', svg('<path d="$wild" fill="none" stroke="red"/>'), null);
      await ends('large masks', svg('<mask id="m"><rect $full fill="white"/></mask>${'<rect $full mask="url(#m)"/>' * 5000}'), over);
      await ends('group masks', svg('<mask id="m"><rect width="9" height="9" fill="white"/></mask>${'<g mask="url(#m)"><rect width="9" height="9"/></g>' * 20000}'), null);
      const blur = '<filter id="b" x="-9" y="-9" width="99" height="99"><feGaussianBlur stdDeviation="1e9"/></filter>';
      await ends('blurs', svg('$blur${'<g filter="url(#b)"><rect width="9" height="9"/></g>' * 5000}'), over);
      await ends('large blurs', svg('$blur${'<rect $full filter="url(#b)"/>' * 5000}'), over);
      await ends('layers', svg('<g opacity=".5"><rect width="9" height="9"/></g>' * 20000), null);
      // What a filter does is counted for each step, for each time that it is painted, and for each part that has it.
      const small = '<rect width="1" height="1" filter="url(#a)"/>';
      String doubled(String step, int count) => [for (var i = 1; i < count; i++) '<$step result="r$i"><feMergeNode in="r${i - 1}"/><feMergeNode in="r${i - 1}"/></$step>'].join();
      await ends('doubled nothing', svg('<filter id="a"><feMerge result="r0"/>${doubled('feMerge', 34)}</filter>$small'), null);
      await ends('many steps', svg('<filter id="a">${'<feOffset/>' * 5000}</filter>${small * 5000}'), null);
      await ends('steps in each other', svg('<filter id="a">${'<feOffset/>' * 99000}</filter>$small'), null);
      await ends('steps of another kind', svg('<filter id="a">${'<g/>' * 90000}<feOffset/></filter>${small * 9000}'), null);
      // A long value is read once, or never.
      final long = '0 ' * 200000;
      await ends('long colours', svg('<filter id="a"><feColorMatrix values="$long"/></filter>${small * 3000}'), null);
      await ends('long blurs', svg('<filter id="a"><feGaussianBlur stdDeviation="$long"/></filter>${small * 3000}'), null);
      await ends('long styles in filters', svg('<filter id="a"><feFlood style="${'a:b;' * 100000}"/></filter>${small * 1000}'), null);
      await ends('long styles', svg('<g id="b" style="${'a:b;' * 100000}"><rect width="9" height="9"/></g>${'<use href="#b"/>' * 3000}'), null);
      final wide = 'M0 0${'L9 9L5 0' * 1000}';
      await ends('long boxes', svg('<marker id="a" viewBox="0 0 9 9 $long"><circle r="3"/></marker><path marker-mid="url(#a)" d="$wide"/>'), null);
      await ends('long turns', svg('<marker id="a" orient="$long"><circle r="3"/></marker><path marker-mid="url(#a)" d="$wide"/>'), null);
      // Classes are cut apart once.
      final classes = 'b ' * 260000;
      await ends('long classes', svg('<style>${[for (var i = 0; i < 1000; i++) '.b .c$i path{x:y}'].join()}</style><g class="$classes"><path d="M0 0h9v9z"/></g>'), null);
      // A wide blur is more than the place where it shows.
      String blurred(int times, String size, String deviation) => '<filter id="a" filterUnits="userSpaceOnUse" width="$size" height="$size">${'<feGaussianBlur stdDeviation="$deviation"/>' * times}</filter>';
      await ends('wide blurs', svg('${blurred(4, '1', '500')}${small * 10}'), over);
      await ends('many layers', svg('<filter id="a"><feColorMatrix result="a"/><feMerge>${'<feMergeNode in="a"/>' * 45}</feMerge></filter>${small * 5000}'), null);
      // A thin place that is turned is as large as the upright one around it.
      const thin = '<rect x="-20" y="-20" width="140" height=".01" filter="url(#a)"/>';
      await ends('thin and turned', svg('<filter id="a"><feFlood/><feBlend mode="luminosity" in2="SourceGraphic"/></filter><g transform="rotate(41 50 50) translate(0 50)">${thin * 1000}</g>'), over);
      await ends('thick letters', svg('<g transform="translate(50 0) rotate(93) scale(1 .01)">${'<text x="50" y="50" stroke="red" stroke-width="1e4" stroke-linejoin="round">abab</text>' * 40}</g>'), null);
      expect(others, isEmpty);
    });
  });

  testWidgets('a filter counts and paints as far as something is in it', (tester) async {
    await tester.runAsync(() async {
      // Matplotlib makes each triangle of a surface like this, and one without a size of its own.
      const mixed = '<filter id="a"><feComposite in="SourceGraphic" in2="b" operator="arithmetic" k2="1" k3="1"/></filter>'
          '<filter id="b"><feColorMatrix values="1 0 0 0 0 0 1 0 0 0 0 0 1 0 0 1 1 1 1 0"/></filter>';
      final parts = [for (var i = 0; i < 400; i++) '<g filter="url(#b)"><path d="M${i % 20 * 5} ${i ~/ 20 * 5}h5v5z" filter="url(#a)"/><path d="M${i % 20 * 5} ${i ~/ 20 * 5}v5h5z" filter="url(#a)"/></g>'];
      expect(await missingIn('$mixed${parts.join()}'), isEmpty);
      // One that is turned is painted without a limit, so nothing may be cut from the other one.
      const inside = '<path d="M20 60L25 30L30 60" fill="none" stroke="red" stroke-width="3" stroke-miterlimit="20"/><text x="40" y="50" font-size="20">fgj</text>'
          '<path d="M70 20h20" stroke="blue" stroke-width="4" stroke-linecap="square"/><g transform="translate(60 60) scale(2)"><rect width="9" height="9" opacity=".5"/></g>';
      for (final steps in [
        '<feOffset dx="9" dy="-7"/>', '<feGaussianBlur stdDeviation="3"/>', '<feDropShadow dx="-8" dy="8" stdDeviation="2" flood-color="green"/>', '<feGaussianBlur stdDeviation="2 0"/><feOffset dx="5"/>',
        '<feColorMatrix values="1 0 0 0 0 0 1 0 0 0 0 0 1 0 0 0 0 0 1 .5"/>', '<feComponentTransfer><feFuncA type="linear" slope=".5" intercept=".3"/></feComponentTransfer>',
        '<feOffset dx="9" result="a"/><feGaussianBlur in="SourceGraphic" stdDeviation="1"/><feBlend in="a" mode="multiply"/>',
      ]) {
        Future<Uint8List> drawn(String turn) async {
          final (:drawing, :wrong) = await readSvg(bytesOf(svg('<filter id="a" color-interpolation-filters="sRGB">$steps</filter><g filter="url(#a)"$turn>$inside</g>')));
          expect([wrong, drawing!.missing], [null, isEmpty]);
          addTearDown(drawing.dispose);
          return pixelsOf(await drawing.toImage(300));
        }

        final own = await drawn(''), other = await drawn(' transform="rotate(.0001)"');
        // An edge can be a bit different, and a part that is cut is many points.
        var different = 0;
        for (var i = 0; i < own.length; i++) {
          if ((own[i] - other[i]).abs() > 25) different++;
        }
        expect(different, lessThan(100), reason: steps);
      }
    });
  });

  testWidgets('many points at once', (tester) async {
    await tester.runAsync(() async {
      final points = [for (var i = 0; i < 20000; i++) '<use xlink:href="#p" x="${i % 100}" y="${i ~/ 200}" style="fill: #1f77b4; stroke: #1f77b4"/>'].join('\n');
      final watch = Stopwatch()..start();
      var turns = 0;
      final others = Timer.periodic(const Duration(milliseconds: 1), (_) => turns++);
      final (:drawing, :wrong) = await readSvg(bytesOf(svg('<defs><path id="p" d="M0 1C.5 1 1 .5 1 0S.5 -1 0 -1-1 -.5-1 0-.5 1 0 1z"/></defs><g><g>$points</g></g>')));
      others.cancel();
      expect(wrong, null);
      expect(turns, greaterThan(10), reason: 'the window goes on while it is read');
      final read = watch.elapsedMilliseconds;
      (await drawing!.toImage(1200)).dispose();
      drawing.dispose();
      if (Platform.environment['SEE'] != null) debugPrint('20000 points: $read ms to read, ${watch.elapsedMilliseconds - read} ms to paint');
      expect(watch.elapsedMilliseconds, lessThan(8000));
    });
  });

  testWidgets('a plot with many long lines and one with many clips is not too much', (tester) async {
    await tester.runAsync(() async {
      final lines = [for (var n = 0; n < 1000; n++) 'M0 50${[for (var i = 0; i < 100; i += 2) 'L$i ${50 + (i * 7919 + n * 31) % 20}'].join()}'];
      expect(await missingIn(lines.map((one) => '<path d="$one" fill="none" stroke="red" stroke-width=".3" stroke-opacity=".5"/>').join()), isEmpty);
      const clip = '<clipPath id="c"><rect width="90" height="90"/></clipPath>';
      expect(await missingIn('$clip${'<g clip-path="url(#c)"><circle r="2" cx="50" cy="50" opacity=".5" stroke="red"/></g>' * 5000}'), isEmpty);
    });
  });

  testWidgets('any broken file gives a drawing or a reason', (tester) async {
    await tester.runAsync(() async {
      final random = Random(3), text = await File('test/pictures/files/many-kinds.svg').readAsString();
      const pieces = ['<', '>', '"', '/', '-', '1e9', '0', 'NaN', '%', 'url(#pair)', '<g>', '</g>', ' ', '&', ';', '#', '.', 'e', '\u0000', '😀', '<use href="#dots"/>'];
      for (var i = 0; i < 400; i++) {
        var broken = text;
        for (var n = random.nextInt(6); n >= 0; n--) {
          final from = random.nextInt(broken.length);
          broken = broken.replaceRange(from, min(broken.length, from + random.nextInt(8)), pieces[random.nextInt(pieces.length)]);
        }
        try {
          final (:drawing, :wrong) = await readSvg(bytesOf(broken));
          expect(drawing == null, wrong != null);
          drawing?.dispose();
        } on Object catch (error, stack) {
          fail('$broken\n$error\n$stack');
        }
      }
    });
  });

  test('a drawing is known by how it starts', () {
    for (final start in ['<svg ', '\ufeff<?xml version="1.0"?><!-- a remark --><svg>', '<!DOCTYPE svg PUBLIC "a">', '<svg:svg xmlns:svg="a">', '\n <svg/>']) {
      expect(isSvg(bytesOf(start)), true, reason: start);
    }
    for (final start in ['', 'svg', '\x89PNG', '<html><p>', '<!DOCTYPE html><html><svg></svg>', '<!-- <svg> --><html>', '<?xml version="1.0"?><html><svg/>', '{"a": "<svg>"}']) {
      expect(isSvg(bytesOf(start)), false, reason: start);
    }
  });

  test('other letters than UTF-8', () {
    final wide = BytesBuilder()..add([0xff, 0xfe]);
    for (final code in svg('<text>ä</text>').codeUnits) {
      wide.add([code & 255, code >> 8]);
    }
    expect(isSvg(wide.toBytes()), true);
    expect(readXml(textOf(wide.toBytes())).parts.single.words, 'ä');
    expect(readXml(textOf(latin1.encode('<?xml version="1.0" encoding="ISO-8859-1"?>${svg('<text>ä</text>')}'))).parts.single.words, 'ä');
  });

  testWidgets('the widget shows it in its proportions and says what it is', (tester) async {
    final handle = tester.ensureSemantics();
    final drawing = (await tester.runAsync(() => readSvg(bytesOf('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="20" height="10"/></svg>'))))!.drawing!;
    await show(tester, Center(child: SizedBox(width: 400, height: 400, child: PictureOf(drawing, label: 'the sales'))));
    expect(find.bySemanticsLabel('the sales'), findsOneWidget);
    expect(tester.getRect(find.byType(CustomPaint).last).size, const Size(400, 200));
    expect(tester.takeException(), isNull);
    await tester.pumpWidget(const SizedBox());
    drawing.dispose();
    handle.dispose();
  });
}
