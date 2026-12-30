// A page that is a result. A stranger can have written it, and it can hold data that must not leave
// this computer.

import 'dart:convert';
import 'dart:math';

import 'package:cakrawala_app/clean.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

const address = 'http://127.0.0.1:9';
const hints = '''<link rel="preconnect" href="$address">
<link rel="preconnect" href="$address" crossorigin>
<link rel="dns-prefetch" href="$address">
<link rel="prerender" href="$address/a">
<link rel="prefetch" href="$address/a">
<link rel="stylesheet" href="$address/a">
<meta http-equiv="refresh" content="0;url=$address/a">''';

const report = '''<!doctype html>
<html><head><title>Report</title>
$hints
<style>@import "$address/a"; td { color: rgb(1, 2, 3); background: url($address/a) }</style>
</head><body>
<h1>Cups</h1>
<table><tr><td>é 42</td></tr></table>
<img src="$address/a" alt="far"><img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" alt="here">
<img srcset="data:image/gif;base64,R0lGODlhAQABAAAAACw= 1x, $address/a 2x" alt="two">
<img src='data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg"/>' alt="drawn">
<img src='data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg">
<link xmlns="http://www.w3.org/1999/xhtml" rel="preconnect" href="$address"/></svg>' alt="hint">
<p title='<link rel="preconnect" href="$address">' <link rel="preconnect">text</p>
<style><!-- h1 { color: rgb(4, 5, 6) } p::after { content: '<link rel="preconnect" href="$address">' } --></style>
<style>/* <b */ @media (100px<width) { h1 { margin-left: 7px } }</style>
<div style="width: 30px; background: url('data:image/svg+xml,<svg/>')" title="p<alpha">box</div>
<pre>






late</pre>
<a href="$address/a" ping="$address/a">far</a><a href="#here">here</a>
<iframe src="$address/a"></iframe><object data="$address/a"></object><embed src="$address/a">
<video src="$address/a" autoplay></video>
<svg><title><link rel="preconnect" href="$address"></title><image href="$address/a"/>
<style>&lt;/style&gt;&lt;link rel="preconnect" href="$address"&gt;</style><circle r="5" onclick="x()"/></svg>
<math><mtext><table><mglyph><style><!--</style><link rel="preconnect" href="$address">--></style></table></mtext></math>
<noscript><link rel="preconnect" href="$address"></noscript>
<script>document.title = "ran"</script>
</body></html>
''';

/// Only what is after the first line, which is always the same.
String body(String text) => cleanPage(text).substring('<!doctype html>\n'.length);

/// Every element that anybody could see in it, however they read it.
Set<String> seenIn(String page) =>
    {for (final found in RegExp(r'<[/!?]?([a-z][^\s/>]*)|<[/!?]', caseSensitive: false).allMatches(page)) (found[1] ?? found[0]!).toLowerCase()};

class _Files extends Door {
  _Files() : super('http://127.0.0.1:1/#key=abc');
  final sent = <(String, Object, String?)>[];

  @override
  Future<Uint8List> bytes(String path, {Signal? signal}) async => utf8.encode('<h1>é</h1><script>x</script>');

  @override
  Future<dynamic> post(String path, Object body, {String? type, Signal? signal}) async {
    sent.add((path, body, type));
    return {'path': '/result/1'};
  }
}

void main() {
  test('a page shows what is in it and nothing that asks somebody else', () {
    final page = cleanPage(report);
    const here = [
      '<h1>Cups</h1>', 'é 42', 'rgb(1, 2, 3)', 'data:image/gif', 'href="#here"', '<circle', '<pre>late', r"content: '\3c link", '(100px< width)',
      r"url('data:image/svg+xml,\3c svg/", 'alpha">box', 'svg+xml,%3Csvg',
    ];
    for (final one in here) {
      expect(page, contains(one));
    }
    final plain = page.replaceAll('&lt;', '<');
    for (final one in ['<link', '<meta', '<iframe', '<object', '<embed', '<video', '<script', '<image', '<math', 'onclick', 'ping', 'srcset']) {
      expect(plain, isNot(contains(one)));
    }
    expect([page, page], [startsWith('<!doctype html>\n<html><head><title>Report</title>'), endsWith('</body></html>')]);
  });

  test('what is not known goes with all that is in it, and what holds it stays', () {
    expect(body('<p>a<object><p>b<object>c</object></p></object>d</p>'), '<p>ad</p>');
    // Without an end, it is over with what holds it.
    expect(body('<div>a<form><b>b</div>c'), '<div>a</div>c');
    expect(body('a<input value="1">b<script>if (a<b) x("</p>")</script>c'), 'abc');
    expect(body('<ul><li>a<li>b</ul>'), '<ul><li>a<li>b</ul>');
    // Outside of a drawing, its parts are nothing.
    expect(body('<circle r="1"></circle><path>x</path>y'), 'y');
  });

  test('a drawing keeps its parts and its styles', () {
    expect(
      body('<svg viewBox="0 0 9 9"><defs><style><![CDATA[*{fill:red}]]></style></defs><use xlink:href="#a"/><use xlink:href="$address#a"/></svg>'),
      '<svg viewbox="0 0 9 9"><defs><style>*{fill:red}</style></defs><use xlink:href="#a"></use><use></use></svg>',
    );
    expect(body('<svg><text><![CDATA[a<b]]></text><g><p>out</p></svg>'), '<svg><text>a&lt;b</text><g></g></svg><p>out</p>');
    expect(body('<svg><title>a<b>c</b></title><foreignObject><p>x</p></foreignObject></svg>'), '<svg><title>a<b>c</b></title></svg>');
  });

  test('signs stay signs, however they were written', () {
    expect(body('1 < 2 &amp; 3 &lt; 4 &eacute;'), '1 &lt; 2 &amp; 3 &lt; 4 &eacute;');
    expect(body('<b title="&lt;link &#60;a &#x3C;b &#060c &LT;d &#600; &quot;">x</b>'), '<b title="< link < a < b < c < d &#600; &quot;">x</b>');
    expect(body('<b title=a"b>x</b>'), '<b title="a&quot;b">x</b>');
    expect(body('<p class=a class=b CLASS=c>x</p>'), '<p class="a">x</p>');
    // One that never ends is none.
    expect(body('a<b title="x'), 'a');
    expect(body('a<!-- <b> --!> -->b<!-->c<?x y?>d</ e>f<!x>g'), 'abcdfg');
  });

  test('an address is only a place in the page or a picture in it', () {
    const links = [
      'href="$address"', 'href=" #a"', 'href="javascript:x()"', 'background="$address"', 'cite="$address"',
      'onfocus="x()"', 'x:onclick="x()"', 'xlink:href="$address"',
    ];
    for (final one in links) {
      expect(body('<a $one>x</a>'), '<a>x</a>', reason: one);
    }
    for (final one in ['src="data:text/html,x"', 'src="$address"', 'srcset="$address 2x"', 'x:src="data:image/png,"']) {
      expect(body('<img $one>'), '<img>', reason: one);
    }
    expect(body('<p src="data:image/png,x">a</p>'), '<p>a</p>');
  });

  test('whatever somebody puts together, only known elements are in it, and it is over soon', () {
    const parts = [
      '<', '>', '"', "'", '/', '=', ' ', '\n', '&lt;', '&#60;', '<!--', '-->', '<![CDATA[', ']]>', '<svg>', '</svg>', '<math>', '</math>', '<title>',
      '</title>',
      '<style>', '</style>', '<style ', '<p', '<p>', '</p>', '<link rel=preconnect href=$address>', '<script>', '</script>', '<img src="data:image/svg+xml,',
      '<a title="',
      '<a title=\'', '<textarea>', '</textarea>', '<desc>', '<table>', '<iframe>', '<noscript>', '</noscript>', '<plaintext>',
      'link', 'script', '/*', '*/', r'\', '<pre>',
      '<br/>',
      '<image href=x>', '<foreignObject>', '<xmp>', '<b x=', '</', '<!', '<?', '\u0000',
    ];
    final known = seenIn(cleanPage('')), chance = Random(7);
    for (var i = 0; i < 20000; i++) {
      final text = [for (var n = chance.nextInt(14); n >= 0; n--) parts[chance.nextInt(parts.length)]].join();
      final String page;
      try {
        page = cleanPage(text);
      } on Refusal {
        // It never came to an end, so it is not shown.
        continue;
      }
      expect(cleanPage(page), page, reason: text);
      known.addAll(seenIn(page));
    }
    expect(known, {'doctype', 'svg', 'title', 'style', 'p', 'img', 'a', 'desc', 'table', 'pre', 'br', 'b'});
  });

  test('a page that is made to take long does not', () {
    for (final one in ['<p>', '</b>', '<b title="', '<!--', '/*', '<style>/*', '<svg><style>"', '<form>', '<svg>', '<![CDATA[', '<a b=', '<b ', '&#', r'"\']) {
      final time = Stopwatch()..start();
      for (final text in ['<style>${one * 50000}', one * 50000, '<p>' * 25000 + one * 25000]) {
        try {
          cleanPage(text);
        } on Refusal {
          // Also an answer.
        }
      }
      expect(time.elapsedMilliseconds, lessThan(5000), reason: one);
    }
  });

  test('the core gets the clean page and says where it is', () async {
    final door = _Files();
    expect(await openPage(Server(door, 1), 'report', 'output'), '/result/1');
    expect(door.sent, [('/api/page', '<!doctype html>\n<h1>é</h1>', 'text/plain; charset=utf-8')]);
  });
}
