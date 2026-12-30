// Takes out of a page what could reach the network. It is a result, so a stranger can have written
// it, also with data in the address of something to load. What shows it runs no scripts and may
// load nothing, but browsers still follow hints such as `preconnect`, which no policy stops. So
// only elements stay that show something by themselves.
//
// The page is not changed but written again: every `<` in the new one is from here. So it does not
// matter whether a browser reads the old one in another way than this file does.

import 'dart:convert';

import 'core/door.dart';
import 'core/server.dart';

Set<String> _setOf(String names) => names.trim().split(RegExp(r'\s+')).toSet();

final _html = _setOf('''html head body title style
  p div span a br hr wbr h1 h2 h3 h4 h5 h6 header footer main nav section article aside address
  hgroup blockquote pre code kbd samp var b strong i em u s small sub sup mark abbr cite q dfn
  time data del ins bdi bdo ruby rt rp ul ol li dl dt dd figure figcaption img details summary
  table caption colgroup col thead tbody tfoot tr th td label meter progress''');

final _drawing = _setOf('''svg g defs symbol use path rect circle ellipse line polyline polygon text tspan
  textpath title desc clippath mask pattern marker lineargradient radialgradient stop filter
  fegaussianblur feoffset feblend fecolormatrix fecomposite feflood femerge femergenode
  switch style a''');

/// Those of HTML that end a drawing in which they stand.
final _endsDrawing = _setOf('''b big blockquote body br center code dd div dl dt em embed h1 h2 h3 h4 h5 h6 head
  hr i img li listing menu meta nobr ol p pre ruby s small span strong strike sub sup table tt u ul var''');

/// Those that have nothing in them, and so no end.
final _empty = _setOf('area base br col embed hr img image input link meta param source track wbr bgsound basefont frame keygen');

/// Those with a text in which nothing else begins.
final _onlyText = _setOf('script style title textarea iframe noembed noframes xmp');

/// There is only one of each, and a browser adds them itself.
const _frame = {'html', 'head', 'body'};

/// All of these can hold an address, some of them several.
final _addresses = _setOf('''action archive attributionsrc background cite classid codebase data formaction
  href imagesrcset longdesc manifest ping poster profile src srcdoc srcset usemap''');

/// An attribute can have almost any name, also one like the start of an element.
final _name = RegExp(r'^[a-z][a-z0-9:._-]*$');

/// A browser that reads ahead could take this for the start of an element, wherever it is.
final _start = RegExp('<(?=[a-z/!?])', caseSensitive: false);

/// The parts of styles in which an escape stands for the sign: texts and comments, also without an
/// end. Outside of them, older pages have the signs of a comment in HTML around their styles.
final _inStyles = RegExp(
  r'''"(?:\\[^]|[^"\\\n])*(?:"|(?=\n)|\\?$)|'(?:\\[^]|[^'\\\n])*(?:'|(?=\n)|\\?$)|/\*[^]*?(?:\*/|$)|<!--|-->|<!\[CDATA\[|\]\]>|<(?=[a-z/!?])''',
  caseSensitive: false,
);

/// Other ways to write the four signs that matter here.
final _written = RegExp(r'&(?:(lt|gt|quot|apos)|#0*(60|62|34|39)(?!\d)|#x0*(3c|3e|22|27)(?![\da-f]));?', caseSensitive: false);
const _signs = {
  'lt': '<', '60': '<', '3c': '<', 'gt': '>', '62': '>', '3e': '>', 'quot': '"', '34': '"', '22': '"', 'apos': "'", '39': "'", '27': "'",
};

String _plain(String text) =>
    text.contains('&') ? text.replaceAllMapped(_written, (found) => _signs[(found[1] ?? found[2] ?? found[3])!.toLowerCase()]!) : text;

/// Means the same, and nobody can take a part of it for an element.
String _cleanStyles(String text) => _plain(text).replaceAllMapped(_inStyles, (found) {
  final part = found[0]!;
  if (part == '<') return '< ';
  return part == '<!--' || part == '-->' || part == ']]>' || part.startsWith('<!') ? '' : part.replaceAll('<', r'\3c ');
});

/// What is written can be read in another way than it was meant, so it is cleaned until it stays.
String cleanPage(String text) {
  var now = text.replaceAll('\r\n', '\n').replaceAll('\r', '\n').replaceAll(RegExp('[\u0000\uFEFF]'), '');
  for (var tries = 0; tries < 5; tries++) {
    final clean = _Cleaner(now).clean();
    if (clean == now) return clean;
    now = clean;
  }
  throw const Refusal('trouble', 'This page is written in a way that cannot be shown safely');
}

/// Cleans a page that is a result, and gives it to the core. What comes back is where it can be
/// opened, once.
Future<String> openPage(Server server, String step, String? result, {Signal? signal}) async {
  final page = utf8.decode(await server.fetchFile(step, result, signal: signal), allowMalformed: true);
  final said = await server.door.post('/api/page', cleanPage(page), type: 'text/plain; charset=utf-8', signal: signal);
  return (said as Json)['path'];
}

/// The elements that are open, so that one finds at once whether an element is among them.
class _Open {
  /// `isDrawn` says whether it is a part of a drawing.
  final _all = <({String name, bool isDrawn})>[];
  final _many = <String, int>{};

  bool has(String name) => (_many[name] ?? 0) > 0;

  /// Whether what comes next is a part of a drawing. A title in one can hold words with marks.
  bool get isInDrawing => _all.isNotEmpty && _all.last.isDrawn && _all.last.name != 'title' && _all.last.name != 'desc';

  void add(String name, {required bool isDrawn}) {
    _all.add((name: name, isDrawn: isDrawn));
    _many[name] = (_many[name] ?? 0) + 1;
  }

  String _drop() {
    final name = _all.removeLast().name;
    _many[name] = _many[name]! - 1;
    return name;
  }

  /// Closes this one, and all in it.
  void close(String name) {
    while (_drop() != name) {}
  }

  /// Closes the drawing, and gives what that takes.
  String closeDrawing() {
    final ends = StringBuffer();
    while (isInDrawing) {
      ends.write('</${_drop()}>');
    }
    return ends.toString();
  }
}

class _Cleaner {
  _Cleaner(this._text);

  final String _text;
  final _out = StringBuffer();
  final _open = _Open();
  var _at = 0;

  /// What does not stay goes with all that is in it. Until then, only this counts what is open.
  _Open? _gone;

  static final _tag = RegExp(r'<(/?)([a-z][^\s/>]*)', caseSensitive: false);
  static final _attribute = RegExp(r'''[\s/]*([^\s/>][^\s/>=]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"'][^\s>]*)?))?''');
  static final _room = RegExp(r'[\s/]*');

  String clean() {
    while (_at < _text.length) {
      final next = _text.indexOf('<', _at);
      _write(_text.substring(_at, next < 0 ? _text.length : next));
      if (next < 0) break;
      _at = next;
      final tag = _tag.matchAsPrefix(_text, _at);
      if (tag != null) {
        _element(tag);
      } else if (_text.startsWith('<!', _at) || _text.startsWith('<?', _at) || _text.startsWith('</', _at)) {
        _comment();
      } else {
        _write('&lt;');
        _at++;
      }
    }
    return '<!doctype html>\n${_out.toString().trim()}';
  }

  void _write(String text) => _gone == null ? _out.write(text) : null;

  /// Goes behind the next one of these, or to the end if there is none.
  void _skip(String end, int from) {
    final next = _text.indexOf(end, from);
    _at = next < 0 ? _text.length : next + end.length;
  }

  void _comment() {
    if (_open.isInDrawing && _text.startsWith('<![CDATA[', _at)) {
      final from = _at + 9;
      _skip(']]>', from);
      final end = _text.startsWith(']]>', _at - 3) && _at - 3 >= from ? _at - 3 : _at;
      return _write(_text.substring(from, end).replaceAll('&', '&amp;').replaceAll('<', '&lt;'));
    }
    if (!_text.startsWith('<!--', _at)) return _skip('>', _at);
    if (_text.startsWith('<!-->', _at)) {
      _at += 5;
    } else if (_text.startsWith('<!--->', _at)) {
      _at += 6;
    } else {
      _skip('-->', _at + 4);
    }
  }

  void _element(Match tag) {
    final isEnd = tag[1] == '/', name = tag[2]!.toLowerCase();
    _at = tag.end;
    final attributes = <String, String>{};
    while (true) {
      _at = _room.matchAsPrefix(_text, _at)!.end;
      // One without an end is none.
      if (_at >= _text.length) return;
      if (_text[_at] == '>') break;
      final one = _attribute.matchAsPrefix(_text, _at)!;
      final value = one[2] ?? one[3] ?? one[4] ?? '';
      // The end of a quote is missing.
      if (one.end < _text.length && one[0]!.trimRight().endsWith('=') && one[2] == null && one[3] == null && _isQuote(one.end)) {
        _at = _text.length;
        return;
      }
      // Of two with the same name, a browser takes the first.
      attributes.putIfAbsent(one[1]!.toLowerCase(), () => value);
      _at = one.end;
    }
    final isClosed = _text[_at - 1] == '/';
    _at++;
    if (isEnd) {
      _end(name);
    } else {
      _begin(name, attributes, isClosed: isClosed);
    }
  }

  bool _isQuote(int at) => _text[at] == '"' || _text[at] == "'";

  void _end(String name) {
    final gone = _gone;
    if (gone != null && gone.has(name)) {
      gone.close(name);
      if (gone._all.isEmpty) _gone = null;
      return;
    }
    if (!_open.has(name)) {
      if (gone == null && _frame.contains(name)) _out.write('</$name>');
      return;
    }
    // What holds it ends, so it ends too.
    _gone = null;
    _open.close(name);
    _out.write('</$name>');
  }

  void _begin(String name, Map<String, String> attributes, {required bool isClosed}) {
    if (_gone case final gone?) {
      if (_empty.contains(name) || isClosed) return;
      if (_onlyText.contains(name)) {
        _inside(name);
      } else {
        gone.add(name, isDrawn: false);
      }
      return;
    }
    if (_open.isInDrawing && _endsDrawing.contains(name)) _out.write(_open.closeDrawing());
    final isDrawn = _open.isInDrawing || name == 'svg', hasNothing = isDrawn ? isClosed : _empty.contains(name);
    if (!(isDrawn ? _drawing : _html).contains(name)) {
      if (hasNothing || _empty.contains(name)) return;
      if (name == 'plaintext') {
        _at = _text.length;
      } else if (_onlyText.contains(name) && !isDrawn) {
        _inside(name);
      } else {
        _gone = _Open()..add(name, isDrawn: false);
      }
      return;
    }
    _out.write('<$name${_attributesOf(name, attributes)}>');
    if (hasNothing) {
      if (isDrawn) _out.write('</$name>');
    } else if (name == 'style') {
      _out.write('${_cleanStyles(_inside(name))}</style>');
    } else if (name == 'title' && !isDrawn) {
      _out.write('${_inside(name).replaceAll('<', '&lt;')}</title>');
    } else if (!_frame.contains(name)) {
      _open.add(name, isDrawn: isDrawn);
      // Each reading drops one empty line there.
      if (name == 'pre') _at = RegExp('\n*').matchAsPrefix(_text, _at)!.end;
    }
  }

  /// The text in an element with nothing but text, up to behind its end.
  String _inside(String name) {
    final from = _at, end = RegExp('</$name(?=[\\s/>])', caseSensitive: false).allMatches(_text, from).firstOrNull;
    if (end == null) {
      _at = _text.length;
      return _text.substring(from);
    }
    _skip('>', end.end);
    return _text.substring(from, end.start);
  }

  String _attributesOf(String kind, Map<String, String> attributes) {
    final all = StringBuffer();
    for (final MapEntry(key: name, value: given) in attributes.entries) {
      final what = name.split(':').last, value = _plain(given);
      final isPicture = kind == 'img' && name == 'src' && value.startsWith('data:image/');
      final isHere = isPicture || (what == 'href' && value.startsWith('#'));
      if (!_name.hasMatch(name) || name.startsWith('on') || what.startsWith('on') || (_addresses.contains(what) && !isHere)) continue;
      final clean = isPicture ? value.replaceAll('<', '%3C') : what == 'style' ? _cleanStyles(value) : value.replaceAll(_start, '< ');
      all.write(' $name="${clean.replaceAll('"', '&quot;')}"');
    }
    return all.toString();
  }
}
