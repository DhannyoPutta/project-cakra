// Reads the XML of a picture that anybody may have made.
//
// It never opens another file or address, and nothing in the text can make it larger than it is: an
// entity stands for plain words only, never for other entities.

import 'dart:convert';
import 'dart:typed_data';

/// Why it cannot be read, as the end of "It cannot be shown: …".
class Unreadable implements Exception {
  const Unreadable(this.why);
  final String why;
  @override
  String toString() => why;
}

/// `name` and the names in `values` have no prefix. What is from another language than SVG is not here.
class Part {
  Part(this.name, this.values);
  final String name;
  final Map<String, String> values;

  /// The one that it is in.
  Part? around;

  /// Parts and words, as they come.
  final List<Object> inside = [];

  /// Only the parts. Asked for once all of it is read, and then often.
  late final List<Part> parts = inside.whereType<Part>().toList(growable: false);
  String get words => inside.whereType<String>().join();
}

const mostBytes = 12 * 1024 * 1024, mostParts = 100000, _deepest = 200, _mostValues = 300;

/// Values that can be long. Any other is read again and again, and one that is so long has no meaning.
const _long = {'d', 'points', 'style', 'href', 'class', 'x', 'y', 'dx', 'dy'}, _usualLength = 1000;
const _svg = 'http://www.w3.org/2000/svg', _links = 'http://www.w3.org/1999/xlink';

/// From UTF-8 or UTF-16, or the old letters of Windows if it says so.
String textOf(Uint8List bytes) {
  if (bytes.length > mostBytes) throw const Unreadable('it is too large');
  if (bytes.length >= 2 && (bytes[0] == 0xff && bytes[1] == 0xfe || bytes[0] == 0xfe && bytes[1] == 0xff)) {
    final isLittle = bytes[0] == 0xff, data = ByteData.sublistView(bytes);
    // Once there and back, so that halves of letters are gone.
    final codes = [for (var i = 2; i + 1 < bytes.length; i += 2) data.getUint16(i, isLittle ? Endian.little : Endian.big)];
    return utf8.decode(utf8.encode(String.fromCharCodes(codes)));
  }
  final start = latin1.decode(Uint8List.sublistView(bytes, 0, bytes.length < 200 ? bytes.length : 200));
  final isOld = RegExp('encoding=["\'](?:iso-8859-1|latin1|windows-1252|us-ascii)["\']', caseSensitive: false).hasMatch(start);
  return isOld ? latin1.decode(bytes) : utf8.decode(bytes, allowMalformed: true);
}

/// The first bytes of a drawing: it may start with remarks and what kind of XML it is.
bool isSvg(Uint8List bytes) {
  final start = Uint8List.sublistView(bytes, 0, bytes.length < 4096 ? bytes.length : 4096);
  final isWide = start.length > 1 && (start[0] == 0xff && start[1] == 0xfe || start[0] == 0xfe && start[1] == 0xff);
  final text = isWide ? textOf(start) : utf8.decode(start, allowMalformed: true);
  var rest = text.replaceFirst('\ufeff', '').trimLeft();
  while (rest.startsWith('<?') || rest.startsWith('<!--')) {
    final end = rest.startsWith('<?') ? '?>' : '-->', at = rest.indexOf(end);
    if (at < 0) return false;
    rest = rest.substring(at + end.length).trimLeft();
  }
  // A page can have drawings further down, and stays a page.
  return RegExp(r'<(?:[\w.-]+:)?svg[\s>/]|<!DOCTYPE\s+(?:[\w.-]+:)?svg\b').matchAsPrefix(rest) != null;
}

/// The outermost part. Throws `Unreadable`.
Part readXml(String text) => _Xml(text).read();

class _Xml {
  _Xml(this.text);
  final String text;
  int _at = 0, _count = 0, _added = 0;
  final _entities = <String, String>{};

  static final _name = RegExp(r'[^\s<>=/"' "'" r'!?&;]+'), _space = RegExp(r'\s*');
  static const _broken = Unreadable('it is not whole, or it is no SVG');

  Part read() {
    Part? root;
    // What each prefix stands for, in the parts that are open.
    final open = <({Part? part, String name, Map<String, String> spaces})>[];
    var spaces = const <String, String>{};
    while (_at < text.length) {
      final next = text.indexOf('<', _at), end = next < 0 ? text.length : next;
      if (end > _at) {
        final words = text.substring(_at, end), holder = open.lastOrNull?.part;
        if (holder != null) {
          holder.inside.add(_plain(words));
        } else if (open.isEmpty && words.replaceAll('\ufeff', '').trim().isNotEmpty) {
          throw _broken;
        }
        _at = end;
      }
      if (next < 0) break;
      if (text.startsWith('<!--', _at)) {
        _after('-->');
      } else if (text.startsWith('<![CDATA[', _at)) {
        final from = _at + 9;
        _after(']]>');
        open.lastOrNull?.part?.inside.add(text.substring(from, _at - 3));
      } else if (text.startsWith('<?', _at)) {
        _after('?>');
      } else if (text.startsWith('<!DOCTYPE', _at) && root == null) {
        _kind();
      } else if (text.startsWith('</', _at)) {
        _at += 2;
        final name = _word();
        _skip();
        if (open.isEmpty || open.last.name != name || !_take('>')) throw _broken;
        open.removeLast();
        spaces = open.lastOrNull?.spaces ?? const {};
      } else {
        _at++;
        final name = _word();
        if (++_count > mostParts) throw const Unreadable('it has too many parts');
        if (root != null && open.isEmpty) throw _broken;
        final values = _values();
        final isClosed = _take('/');
        if (!_take('>')) throw _broken;
        final own = {
          for (final MapEntry(:key, :value) in values.entries) if (key == 'xmlns') '': value else if (key.startsWith('xmlns:')) key.substring(6): value,
        };
        if (own.isNotEmpty) spaces = {...spaces, ...own};
        if (spaces.length > 100) throw const Unreadable('it has too many parts');
        final part = _partOf(name, values, spaces, open.isEmpty);
        // What is in another language is left out with all that is in it.
        final isKept = part != null && (open.isEmpty || open.last.part != null);
        if (isKept) {
          part.around = open.lastOrNull?.part;
          root == null ? root = part : part.around!.inside.add(part);
        } else if (open.isEmpty) {
          throw const Unreadable('it is no SVG');
        }
        if (!isClosed) {
          if (open.length >= _deepest) throw const Unreadable('it is too deep');
          open.add((part: isKept ? part : null, name: name, spaces: spaces));
        } else {
          spaces = open.lastOrNull?.spaces ?? const {};
        }
      }
    }
    if (root == null || open.isNotEmpty) throw _broken;
    return root;
  }

  static Part? _partOf(String name, Map<String, String> values, Map<String, String> spaces, bool isRoot) {
    final colon = name.indexOf(':'), space = spaces[colon < 0 ? '' : name.substring(0, colon)], own = colon < 0 ? name : name.substring(colon + 1);
    if (space == null ? colon >= 0 && !isRoot : space != _svg) return null;
    if (isRoot && own != 'svg') return null;
    return Part(own, {
      for (final MapEntry(:key, :value) in values.entries)
        if (value.length > _usualLength && !_long.contains(key) && !key.endsWith(':href')) ...const {}
        else if (!key.contains(':')) ...{if (key != 'xmlns') key: value}
        else if (key.endsWith(':href') && (spaces[key.substring(0, key.length - 5)] ?? _links) == _links) ...{if (!values.containsKey('href')) 'href': value}
        else if (key == 'xml:space') 'space': value,
    });
  }

  String _word() {
    final found = _name.matchAsPrefix(text, _at);
    if (found == null) throw _broken;
    _at = found.end;
    return found[0]!;
  }

  void _skip() => _at = _space.matchAsPrefix(text, _at)!.end;

  bool _take(String sign) {
    if (!text.startsWith(sign, _at)) return false;
    _at += sign.length;
    return true;
  }

  void _after(String end) {
    final found = text.indexOf(end, _at);
    if (found < 0) throw _broken;
    _at = found + end.length;
  }

  Map<String, String> _values() {
    final values = <String, String>{};
    while (true) {
      _skip();
      if (_at >= text.length) throw _broken;
      if (text[_at] == '>' || text[_at] == '/') return values;
      if (values.length >= _mostValues) throw const Unreadable('it has too many parts');
      final name = _word();
      _skip();
      if (!_take('=')) throw _broken;
      _skip();
      values[name] = _plain(_quoted());
    }
  }

  String _quoted() {
    final quote = _at < text.length ? text[_at] : '';
    if (quote != '"' && quote != "'") throw _broken;
    final end = text.indexOf(quote, _at + 1);
    if (end < 0) throw _broken;
    final value = text.substring(_at + 1, end);
    _at = end + 1;
    return value;
  }

  /// `<!DOCTYPE svg … [ … ]>`. Of what is in it, only a name for some words counts, as Illustrator
  /// writes it. Another file is never opened.
  void _kind() {
    _at += 9;
    var isIn = false;
    while (_at < text.length) {
      final sign = text[_at];
      if (sign == '"' || sign == "'") {
        _quoted();
      } else if (text.startsWith('<!--', _at)) {
        _after('-->');
      } else if (isIn && text.startsWith('<!ENTITY', _at)) {
        _at += 8;
        _skip();
        // One with a %, or from another file, has no words here.
        if (!_take('%')) {
          final name = _word();
          _skip();
          if (_at < text.length && (text[_at] == '"' || text[_at] == "'")) {
            final value = _quoted();
            final isPlain = value.length <= 1000 && !value.contains('&') && !value.contains('<') && !value.contains('%');
            if (isPlain && _entities.length < 100) _entities.putIfAbsent(name, () => value);
          }
        }
      } else {
        _at++;
        if (sign == '[') isIn = true;
        if (sign == ']') isIn = false;
        if (sign == '>' && !isIn) return;
      }
    }
    throw _broken;
  }

  static const _usual = {'lt': '<', 'gt': '>', 'amp': '&', 'quot': '"', 'apos': "'", 'nbsp': '\u00a0'};
  static final _reference = RegExp('&(#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[^\\s;&<]{1,100});');

  String _plain(String words) {
    if (!words.contains('&')) return words;
    return words.replaceAllMapped(_reference, (match) {
      final name = match[1]!;
      if (name.startsWith('#')) {
        final code = name[1] == 'x' || name[1] == 'X' ? int.parse(name.substring(2), radix: 16) : int.parse(name.substring(1));
        return code == 0 || code > 0x10ffff || code >= 0xd800 && code < 0xe000 ? '\ufffd' : String.fromCharCode(code);
      }
      final value = _usual[name] ?? _entities[name];
      if (value == null) throw Unreadable('it uses &$name; and does not say in plain words what that is');
      _added += value.length;
      if (_added > mostBytes) throw const Unreadable('it is too large');
      return value;
    });
  }
}
