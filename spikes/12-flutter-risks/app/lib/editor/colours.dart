// Which part of a code is a word of the language, a text, a number or a comment. One pass over
// all lines, with what is still open at the end of a line carried into the next one.

/// A part of a line, and what it is: 'word', 'text', 'number', 'comment' or nothing.
typedef Part = (String, String?);

class Language {
  Language._(this._parts, String words, {Map<String, (RegExp, String)> ends = const {}, bool ignoresCase = false})
      : _words = words.split(' ').toSet(), _ignoresCase = ignoresCase, _ends = ends;

  /// The names of the groups say what a part is. `open` begins something that can go on in other lines.
  final RegExp _parts;
  final Set<String> _words;
  final bool _ignoresCase;

  /// How each thing that can go on ends, and what it is.
  final Map<String, (RegExp, String)> _ends;

  static Language? of(String file) => switch (file.split('.').last.toLowerCase()) { 'sql' => sql, 'py' => python, 'r' => r, 'sh' || 'bash' || 'ps1' => shell, _ => null };

  static const _number = r'(?<number>\b(?:0[xX][\da-fA-F_]+|\d[\d_]*(?:\.[\d_]*)?(?:[eE][+-]?\d+)?)\b)';
  static const _name = r'(?<name>[\p{L}_][\p{L}\d_]*)';

  static final sql = Language._(
    RegExp("(?<comment>--.*)|(?<open>/\\*)|(?<text>'(?:[^']|'')*')|(?<begun>')|(?<plain>\"[^\"]*\")|$_number|$_name", unicode: true),
    'select from where group by order having limit offset as on using join inner left right full outer cross semi anti asof lateral natural union all except intersect distinct with recursive '
    'case when then else end and or not in is null true false between like ilike similar exists any some cast try_cast over partition rows range groups unbounded preceding following current row '
    'filter within qualify window values insert into update set delete create table view temp temporary replace if drop alter asc desc nulls first last interval date time timestamp '
    'integer int bigint double decimal varchar boolean float struct map pivot unpivot sample exclude columns describe explain',
    ends: {'/*': (RegExp(r'\*/'), 'comment'), "'": (RegExp("'"), 'text')}, ignoresCase: true,
  );

  static final python = Language._(
    RegExp('(?<comment>#.*)|(?:\\b[rRbBfFuUtT]{1,2})?(?<open>"""|\'\'\')|(?<text>(?:\\b[rRbBfFuUtT]{1,2})?(?:"(?:[^"\\\\]|\\\\.)*"?|\'(?:[^\'\\\\]|\\\\.)*\'?))|$_number|$_name', unicode: true),
    'def return if elif else for while in not and or is None True False import from as with try except finally raise class lambda yield global nonlocal pass break continue assert del async await match case',
    ends: {'"""': (RegExp(r'(?:[^\\]|^)(?:\\\\)*"""|^"""'), 'text'), "'''": (RegExp(r"(?:[^\\]|^)(?:\\\\)*'''|^'''"), 'text')},
  );

  static final r = Language._(
    RegExp('(?<comment>#.*)|(?<text>"(?:[^"\\\\]|\\\\.)*"?|\'(?:[^\'\\\\]|\\\\.)*\'?)|$_number|(?<name>[\\p{L}.][\\p{L}\\d._]*)', unicode: true),
    'if else for while repeat function return next break in TRUE FALSE NULL NA NaN Inf library require',
  );

  static final shell = Language._(
    RegExp('(?<comment>(?:^|(?<=\\s))#.*)|(?<text>"(?:[^"\\\\]|\\\\.)*"|\'[^\']*\')|(?<begun>["\'])|(?<plain>\\\$?[\\w./-]*[./-][\\w./-]*)|$_number|$_name', unicode: true),
    'if then else elif fi for while until do done case esac in function return exit export local set unset echo cd param foreach process begin end',
    ends: {'"': (RegExp(r'(?:[^\\]|^)(?:\\\\)*"'), 'text'), "'": (RegExp("'"), 'text')},
  );

  List<List<Part>> colour(Iterable<String> lines) {
    final all = <List<Part>>[];
    String? open;
    for (final line in lines) {
      final parts = <Part>[];
      var at = 0;
      void add(int to, String? kind) {
        if (to > at) {
          final text = line.substring(at, to);
          parts.isNotEmpty && parts.last.$2 == kind ? parts.last = (parts.last.$1 + text, kind) : parts.add((text, kind));
        }
        at = to;
      }

      while (at < line.length) {
        if (open != null) {
          final (end, kind) = _ends[open]!;
          final found = end.firstMatch(line.substring(at));
          add(found == null ? line.length : at + found.end, kind);
          if (found == null) break;
          open = null;
          continue;
        }
        final found = _parts.allMatches(line, at).firstOrNull;
        if (found == null) break;
        add(found.start, null);
        String? of(String name) => found.groupNames.contains(name) ? found.namedGroup(name) : null;
        open = of('open') ?? of('begun');
        final name = of('name');
        add(found.end, open != null ? _ends[open]!.$2 : name != null ? (_words.contains(_ignoresCase ? name.toLowerCase() : name) ? 'word' : null)
            : of('comment') != null ? 'comment' : of('text') != null ? 'text' : of('number') != null ? 'number' : null);
      }
      add(line.length, null);
      all.add(parts);
    }
    return all;
  }
}
