// The earlier runs of the project, as the core says them (`crates/cli/src/board/past.rs`), and
// what stands about them in the app. Knows nothing of widgets.

import '../compare/different.dart';
import '../core/door.dart';
import '../names.dart';
import '../parts/days.dart';
import '../state.dart';

/// A run, or a version that somebody had before an older one came back.
extension type Past(Json json) {
  int get id => json['id'];

  /// When it began, in seconds since 1970.
  num get at => json['at'];

  /// Such as `4 s`. Nothing if it never came to its end.
  String? get took => json['took'];
  String? get grade => json['grade'];

  /// Kept for good.
  bool get hasStar => json['has_star'];

  /// Not a run, but what was there before an older one came back.
  bool get isKept => json['is_kept'];
}

/// How a value went from one run to the next.
extension type MovedValue(Json json) {
  String get name => json['name'];
  String? get before => json['before'];
  String get now => json['now'];
}

/// A run in the list.
extension type PastRow(Json json) implements Past {
  bool get isNow => json['is_now'];

  /// What is different from the run before, each in pieces.
  List<List<Piece>> get changes => [for (final change in json['changes'] as List) listOf(change, Piece.new)];

  /// The steps that went wrong, with a word each.
  List<String> get bad => (json['bad'] as List).cast();
  List<MovedValue> get values => listOf(json['values'], MovedValue.new);
}

extension type Room(Json json) {
  String get taken => json['taken'];

  /// The part of it that belongs to runs with a star.
  String? get stars => json['stars'];
  String? get limit => json['limit'];
  bool get isOver => json['is_over'];
}

extension type PastList(Json json) {
  List<PastRow> get runs => listOf(json['runs'], PastRow.new);
  bool get hasMore => json['has_more'];

  /// How many there are in all.
  int get count => json['count'];

  /// There were runs, and nobody can look at them any more.
  bool get wasCleared => json['was_cleared'];

  /// Whether there was time to read all values.
  bool get isWhole => json['is_whole'];
  Room get room => Room(json['room']);

  PastList _with(Json changed) => PastList({...json, ...changed});
  PastList withRoom(Json room) => _with({'room': room});
  PastList withStar(int id, bool hasStar) =>
      _with({'runs': [for (final run in runs) run.id == id ? {...run.json, 'has_star': hasStar} : run.json]});
}

/// The project as it was in a run.
extension type Then(Json json) implements Project {
  Past get past => Past(json['past']);
}

/// The state as one of an earlier run, or nothing if it is the one of now.
Then? thenOf(Project state) => state.json.containsKey('past') ? Then(state.json) : null;

/// The newer part of the list came again. What was shown below it stays.
PastList joined(PastList? old, PastList next) {
  final last = next.runs.lastOrNull;
  if (old == null || last == null || !next.hasMore) return next;
  final before = old.runs, from = before.indexWhere((run) => run.id == last.id);
  if (from < 0 || from == before.length - 1) return next;
  return next._with({'runs': [...next.runs, ...before.skip(from + 1)], 'has_more': old.hasMore});
}

/// With older ones below.
PastList longer(PastList old, PastList next) {
  final before = old.runs, last = before.lastOrNull;
  return next._with({
    'runs': [...before, for (final run in next.runs) if (last == null || run.id < last.id) run],
    'is_whole': old.isWhole && next.isWhole,
  });
}

/// Such as `today`, or `20 December`, seen from `now`.
String _dayOf(DateTime date, DateTime now) {
  // Not every day has 24 hours, but every day of this calendar.
  final ago = DateTime.utc(now.year, now.month, now.day).difference(DateTime.utc(date.year, date.month, date.day)).inDays;
  if (ago == 0) return 'today';
  if (ago == 1) return 'yesterday';
  final whole = dayWords(date.toIso8601String().substring(0, 10));
  return date.year == now.year ? whole.substring(0, whole.lastIndexOf(' ')) : whole;
}

/// `whole` stands in a sentence, and `short` where there is little room.
typedef When = ({String day, String time, String whole, String short});

When whenOf(num at, [DateTime? now]) {
  final date = DateTime.fromMillisecondsSinceEpoch((at * 1000).floor()), day = _dayOf(date, now ?? DateTime.now());
  String two(int number) => '$number'.padLeft(2, '0');
  final time = '${two(date.hour)}:${two(date.minute)}', whole = day.startsWith(RegExp(r'\d')) ? '$time on $day' : '$time $day';
  return (day: day, time: time, whole: whole, short: day == 'today' ? time : whole);
}

/// The runs of each day, under its name.
List<({String day, List<PastRow> runs})> byDay(List<PastRow> runs, [DateTime? now]) {
  final days = <({String day, List<PastRow> runs})>[];
  for (final run in runs) {
    final day = large(whenOf(run.at, now).day);
    if (days.lastOrNull?.day != day) days.add((day: day, runs: []));
    days.last.runs.add(run);
  }
  return days;
}

/// What is said below the list.
String roomWords(PastList list) {
  final room = list.room, of = room.limit == null ? ', without a limit' : ' of ${room.limit}';
  return '${count(list.count, 'run')}, ${room.taken}$of${room.stars == null ? '' : ', ${room.stars} of it for runs with a star'}';
}

/// What stands there while there is no run to show.
String noRunsWords(PastList list) =>
    'Every run is listed here, with what changed since the one before. '
    '${list.wasCleared ? 'The history was cleared, and nothing has run since.' : 'This project has not run yet.'}';

/// How long a run took and how heavy it was, at the end of its line. `isRunning` is whether it can
/// still be going on. Nothing for what was no run.
({String words, String? tone, String? grade})? costOf(PastRow run, {required bool isRunning}) {
  if (run.isKept) return null;
  final took = run.took;
  if (took != null) return (words: took, tone: null, grade: run.grade);
  return isRunning ? (words: 'running', tone: 'medium', grade: null) : (words: 'broke off', tone: 'note', grade: null);
}

/// What came of a step in an earlier run, as a sentence.
String howItWent(Standing standing) {
  final word = standing.word, more = standing.more;
  return switch (standing.is_) {
    'data' => 'This is data. It does not run.',
    'inside' => 'It $more, so it had no result of its own.',
    'unknown' => 'The run was over before this step had its turn.',
    _ when word == 'done' => 'It ran and took $more.',
    _ when word == 'unchanged' => 'Its earlier result still fit, so it did not run.',
    _ => '${large(word)}${more.isEmpty ? '' : ': $more'}.',
  };
}

/// Why there is no result of a step to look at.
String whyNothingThen(Step step) => step.standing.is_ == 'up_to_date'
    ? 'The history does not keep ${step.results.length > 1 ? 'these results' : 'this result'} any more.'
    : howItWent(step.standing);

/// What bringing a run back would do.
extension type Back(Json json) {
  /// Which question it is.
  String get id => json['id'];
  Past get run => Past(json['run']);
  List<String> _names(String field) => (json[field] as List).cast();
  List<String> get changed => _names('changed');
  List<String> get added => _names('new');

  /// How many files with places of cards change.
  int get cards => json['cards'];

  /// The same for the colours of wires.
  int get wires => json['wires'] ?? 0;

  /// Files of the project now that the run did not have. They stay.
  List<String> get stays => _names('stays');

  /// Files whose text the history does not have.
  List<String> get missing => _names('missing');
  String? get fits => json['fits'];
  bool get isEmpty => json['is_empty'];
}

/// What will be different, for `Named`.
List<String> backWords(Back back) {
  if (back.isEmpty) return ['The project is the same as in this run, so there is nothing to bring back.'];
  List<String> one(List<String> names, String single, String many) => [if (names.isNotEmpty) '${listed(names)} ${names.length == 1 ? single : many}'];
  return [
    [
      ...one(back.changed, 'gets its old text.', 'get their old texts.'),
      ...one(back.added, 'is not there now and comes back.', 'are not there now and come back.'),
      if (back.cards > 0) 'The cards go back to where they were.',
      if (back.wires > 0) 'Wires that had a colour then get it back.',
      if (back.fits?.isNotEmpty ?? false) '${back.fits}.',
    ].join(' '),
    ...one(back.stays, 'is newer than this run and stays.', 'are newer than this run and stay.'),
    ...one(back.missing, 'is not in the history, so it stays as it is.', 'are not in the history, so they stay as they are.'),
  ];
}

extension type Compared(Json json) {
  List<ChangedFile> get files => listOf(json['files'], ChangedFile.new);
  List<TwoValues> get values => listOf(json['values'], TwoValues.new);
  List<Difference> get results => listOf(json['results'], Difference.new);
  bool get hasMistakes => json['has_mistakes'];
  bool get isAllSame => files.isEmpty && results.isEmpty && values.every((value) => value.isSame);
}

/// Which two are compared. Without `other`, it is the project now.
typedef Pair = ({int one, int? other});

/// All that can be compared. The one that the board shows can be older than all in the list.
List<Past> comparable(PastList list, Then? then) {
  final runs = list.runs, past = then?.past;
  return [...runs, if (past != null && !runs.any((run) => run.id == past.id)) past];
}

/// What one of the two is called above its values.
String nameOfRun(int? id, List<Past> all) {
  final run = all.where((run) => run.id == id).firstOrNull;
  return run != null ? whenOf(run.at).short : id == null ? 'Now' : 'Run $id';
}
