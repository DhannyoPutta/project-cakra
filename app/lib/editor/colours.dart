// Which part of a code is a word of the language, a text, a number or a comment. One pass over
// all lines, with what is still open at the end of a line carried into the next one.

/// A part of a line, and what it is: 'word', 'text', 'number', 'comment' or nothing.
typedef Part = (String, String?);

class Language {
  Language._(this._parts, String words, {this.comment = '#', String numbers = '', String calls = '', Map<String, (RegExp, String)> ends = const {}, bool ignoresCase = false})
      : _words = {for (final word in words.split(' ')) word: 'word', for (final word in numbers.split(' ')) word: 'number'}, _calls = calls.split(' ').toSet(),
        _ignoresCase = ignoresCase, _ends = ends;

  /// The names of the groups say what a part is. `open` begins something that can go on in other lines.
  final RegExp _parts;
  final Map<String, String> _words;
  final bool _ignoresCase;

  /// Functions, which look like words of the language where they are called. Elsewhere the same name is a column.
  final Set<String> _calls;

  /// How each thing that can go on ends, and what it is.
  final Map<String, (RegExp, String)> _ends;

  /// What makes the rest of a line a comment.
  final String comment;

  static Language? of(String file) => switch (file.split('.').last.toLowerCase()) {
    'sql' => sql, 'py' => python, 'r' => r, 'sh' || 'bash' || 'zsh' => shell, 'ps1' => powerShell, _ => null,
  };

  static final _opens = RegExp(r'\s*\(');
  static const _number = r'(?<number>\b(?:0[xX][\da-fA-F_]+|\d[\d_]*(?:\.[\d_]*)?(?:[eE][+-]?\d+)?)\b)';
  static const _name = r'(?<name>[\p{L}_][\p{L}\d_]*)';

  static final sql = Language._(
    RegExp("(?<comment>--.*)|(?<open>/\\*|\\\$\\\$)|(?<text>'(?:[^']|'')*')|(?<begun>')|(?<quoted>\"[^\"]*\")|$_number|$_name", unicode: true),
    'select from where group by order having limit offset as on using join inner left right full outer cross semi anti asof lateral natural union all except intersect distinct with recursive '
    'case when then else end and or not in is between like ilike similar exists any some cast try_cast over partition rows range groups unbounded preceding following current row '
    'filter within qualify window values insert into update set delete create table view temp temporary replace if drop alter asc desc nulls first last interval pivot unpivot sample exclude columns describe explain '
    'analyse analyze array asymmetric at authorization binary both check collate collation column concurrently constraint default deferrable do fetch for foreign freeze '
    'glob initially isnull lambda leading notnull only overlaps pivot_longer pivot_wider placing positional primary references returning show summarize symmetric '
    'tablesample to trailing unique unpack variadic verbose current_date current_time current_timestamp localtime localtimestamp begin commit rollback transaction attach '
    'detach use install load copy export import pragma call prepare execute deallocate truncate merge matched conflict nothing returns macro schema sequence materialized '
    'cube rollup grouping sets ties others respect ignore escape',
    ends: {'/*': (RegExp(r'\*/'), 'comment'), r'$$': (RegExp(r'\$\$'), 'text'), "'": (RegExp("'"), 'text')}, comment: '--', numbers: 'true false null', ignoresCase: true,
    calls: 'abs avg ceil coalesce concat count date_trunc dense_rank exp extract first_value floor greatest lag last_value lead least length ln lower max median min mod ntile nullif '
        'power quantile range rank replace round row_number sqrt stddev strftime strptime substring sum trim unnest upper variance '
        'array_agg bit_length ceiling char_length character_length corr covar_pop covar_samp cume_dist nth_value octet_length overlay percent_rank position '
        'regr_avgx regr_avgy regr_count regr_intercept regr_r2 regr_slope regr_sxx regr_sxy regr_syy stddev_pop stddev_samp translate var_pop var_samp',
  );

  static final python = Language._(
    RegExp('(?<comment>#.*)|(?:\\b[rRbBfFuUtT]{1,2})?(?<open>"""|\'\'\')|(?<text>(?:\\b[rRbBfFuUtT]{1,2})?(?:"(?:[^"\\\\]|\\\\.)*"?|\'(?:[^\'\\\\]|\\\\.)*\'?))|$_number|$_name', unicode: true),
    'def return if elif else for while in not and or is import from as with try except finally raise class lambda yield global nonlocal pass break continue assert del async await match case', numbers: 'None True False',
    ends: {'"""': (RegExp(r'(?:[^\\]|^)(?:\\\\)*"""|^"""'), 'text'), "'''": (RegExp(r"(?:[^\\]|^)(?:\\\\)*'''|^'''"), 'text')},
  );

  static final r = Language._(
    RegExp('(?<comment>#.*)|(?<text>"(?:[^"\\\\]|\\\\.)*"?|\'(?:[^\'\\\\]|\\\\.)*\'?)|$_number|(?<name>[\\p{L}.][\\p{L}\\d._]*)', unicode: true),
    'if else for while repeat function return next break in TRUE FALSE NULL NA NaN Inf library require',
  );

  static final shell = Language._(
    RegExp('(?<comment>(?:^|(?<=\\s))#.*)|(?<text>"(?:[^"\\\\]|\\\\.)*"|\'[^\']*\')|(?<begun>["\'])|(?<plain>\\\$?[\\w./-]*[./-][\\w./-]*)|$_number|$_name', unicode: true),
    'if then else elif fi for while until do done case esac in function return exit export local set unset echo cd',
    ends: {'"': (RegExp(r'(?:[^\\]|^)(?:\\\\)*"'), 'text'), "'": (RegExp("'"), 'text')},
  );

  static final powerShell = Language._(
    RegExp('(?<open><#)|(?<comment>#.*)|(?<text>"(?:[^"`]|`.|"")*"|\'[^\']*\')|(?<begun>["\'])|(?<plain>\\\$[\\w:]+|-?[\\p{L}_][\\p{L}\\d_]*-[\\w-]+)|(?<number>\\b\\d[\\d.]*(?:[kmgtp]b)?\\b)|$_name', unicode: true, caseSensitive: false),
    'if else elseif switch foreach for while do until in break continue return function filter param begin process end try catch finally throw trap exit class enum using hidden static',
    ends: {'<#': (RegExp('#>'), 'comment'), '"': (RegExp(r'(?:[^`]|^)(?:``)*"'), 'text'), "'": (RegExp("'"), 'text')}, ignoresCase: true,
  );

  /// The parts of one line, and what is left open at its end. [open] is what the line before left.
  (List<Part>, String?) colourLine(String line, String? open) {
    final parts = <Part>[];
    int at = 0;
    void add(int to, String? kind) {
      if (to > at) {
        final text = line.substring(at, to);
        parts.isNotEmpty && parts.last.$2 == kind ? parts.last = (parts.last.$1 + text, kind) : parts.add((text, kind));
      }
      at = to;
    }

    while (at < line.length) {
      if (open != null) {
        final isNested = open.startsWith('/*');
        final (end, kind) = _ends[isNested ? '/*' : open]!;
        final found = end.firstMatch(line.substring(at)), inner = isNested ? line.indexOf('/*', at) : -1;
        // One comment can be in another. Each of them has to end.
        if (inner >= 0 && (found == null || inner < at + found.start)) {
          add(inner + 2, kind);
          open = '$open/*';
          continue;
        }
        add(found == null ? line.length : at + found.end, kind);
        if (found == null) break;
        open = isNested && open.length > 2 ? open.substring(2) : null;
        continue;
      }
      final found = _parts.allMatches(line, at).firstOrNull;
      if (found == null) break;
      add(found.start, null);
      String? of(String name) => found.groupNames.contains(name) ? found.namedGroup(name) : null;
      open = of('open') ?? of('begun');
      final written = of('name'), name = _ignoresCase ? written?.toLowerCase() : written;
      add(found.end, open != null ? _ends[open]!.$2 : name != null ? _words[name] ?? (_calls.contains(name) && _opens.matchAsPrefix(line, found.end) != null ? 'word' : null)
          : of('comment') != null ? 'comment' : (of('text') ?? of('quoted')) != null ? 'text' : of('number') != null ? 'number' : null);
    }
    add(line.length, null);
    return (parts, open);
  }

  List<List<Part>> colour(Iterable<String> lines) {
    final all = <List<Part>>[];
    String? open;
    for (final line in lines) {
      final (parts, left) = colourLine(line, open);
      all.add(parts);
      open = left;
    }
    return all;
  }
}
