// What agents propose, as the core says it (`crates/cli/src/board/proposals.rs`), and what stands
// about it in the app. Knows nothing of widgets.

import '../compare/different.dart';
import '../core/door.dart';
import '../history/history.dart' show whenOf;
import '../names.dart';
import '../state.dart';
import '../views/views.dart' show Pair, View, differing, stepIn, usedBy;

/// One that waits for an answer.
extension type Waiting(Json json) {
  String get name => json['name'];

  /// Another one as soon as the agent proposes something else under this name.
  String get id => json['id'];
  int? get at => json['at'];

  /// The steps that would change, and then the views and stories, by their files.
  List<String> get steps => _names(json, 'steps');
  bool get isDamaged => json['is_damaged'];
}

/// Files that were written only in part, because the computer went off.
extension type Half(Json json) {
  String get name => json['name'];

  /// The number of an earlier run, if that was to come back.
  String? get run => json['run'];
  List<String> get changed => _names(json, 'changed');
  List<String> get same => _names(json, 'same');
  List<String> get added => _names(json, 'new');
  String get before => json['before'];
}

extension type Proposals(Json json) {
  List<Waiting> get all => listOf(json['all'], Waiting.new);
  List<Half> get halves => listOf(json['halves'], Half.new);
  String? get trouble => json['trouble'];
}

extension type ProposedWeight(Json json) {
  /// As in the weight of a step, or nothing if nobody knows.
  String? get grade => json['grade'];

  /// How the work grows with the data, such as O(n).
  String? get growth => json['growth'];
  bool get isAtLeast => json['at_least'];
  String? get work => json['work'];
  String? get mostly => json['mostly'];
}

/// A step, or a view or a story, which has its file as the name.
extension type ProposedStep(Json json) {
  String get name => json['name'];

  /// `changed`, `new` or `gone`.
  String get is_ => json['is'];
  bool get isPicked => json['is_picked'];
  bool get isFree => json['is_free'];

  /// The other steps that it has to come along with.
  List<String> get neededBy => _names(json, 'needed_by');
  List<String> get usedBy => _names(json, 'used_by');
  List<String> get files => _names(json, 'files');
  ({String? before, String? now}) get work => (before: json['work'][0] as String?, now: json['work'][1] as String?);
  List<String> get columnsGone => _names(json, 'columns_gone');
  List<String> get columnsNew => _names(json, 'columns_new');

  /// Only of a view. It can be a new one.
  TwoViews? get view => maybe(json['view'], (view) => (before: maybe(view['before'], View.new), now: View(view['now'])));

  /// Whether its tick can be changed.
  bool get canTurn => isFree && !(isPicked && neededBy.isNotEmpty);
}

typedef TwoViews = ({View? before, View now});

extension type ProposedFile(Json json) {
  String get file => json['file'];

  /// The file that says which steps there are.
  bool get isProject => json['is_project'];
  bool get isNew => json['is_new'];
  List<FileLine>? get lines => json['lines'] == null ? null : listOf(json['lines'], FileLine.new);
  List<String> get notes => _names(json, 'notes');
}

extension type ProposedResult(Json json) implements Difference {
  /// `same`, `soft` or `note`.
  String get tone => json['tone'];
}

/// What taking some steps of a proposal would do. Without trouble, it is an `About`.
extension type Proposed(Json json) {
  String get name => json['name'];
  String get proposal => json['proposal'];
  int get at => json['at'];

  /// The only words here that are from the agent.
  String get why => json['why'];

  /// What exactly is shown. Without it, nothing can be taken.
  String? get id => json['id'];
  String? get trouble => json['trouble'];

  About? get whole => json.containsKey('steps') ? About(json) : null;
}

/// All that there is to say about a proposal.
extension type About(Json json) implements Proposed {
  List<({String step, String why})> get mistakes =>
      [for (final one in listOf(json['mistakes'], (one) => one)) (step: one['step'] as String, why: one['why'] as String)];
  bool get isAll => json['is_all'];
  ProposedWeight get before => ProposedWeight(json['before']);
  ProposedWeight get now => ProposedWeight(json['now']);
  List<ProposedStep> get steps => listOf(json['steps'], ProposedStep.new);
  List<String> get reasons => _names(json, 'reasons');
  List<({String text, bool isNotice})> get since =>
      [for (final one in listOf(json['since'], (one) => one)) (text: one['text'] as String, isNotice: one['is_notice'] as bool)];
  List<ProposedResult> get results => listOf(json['results'], ProposedResult.new);

  /// Results that nobody compared, because other steps go on from them.
  List<String> get between => _names(json, 'between');

  /// Whether somebody knows the rights. If no step is picked, that and all below is not there.
  bool get knowsRights => json.containsKey('rights');

  /// What the project would do newly.
  Rights? get rights => maybe(json['rights'], Rights.new);
  List<ProposedFile> get files => listOf(json['files'], ProposedFile.new);

  /// Steps of the user with a file that would change.
  List<({String step, String file})> get others =>
      [for (final one in listOf(json['others'], (one) => one)) (step: one['step'] as String, file: one['file'] as String)];
  List<String> get stay => _names(json, 'stay');

  /// Programs that the user knows, and that would run other code than now. `notice` says what they
  /// can do if nothing holds them back.
  ({List<String> steps, String? notice})? get code => maybe(json['code'], (code) => (steps: _names(code, 'steps'), notice: code['notice'] as String?));

  List<String> get picked => [for (final step in steps) if (step.isPicked) step.name];
}

/// As in `FirstQuestion`.
extension type Rights(Json json) {
  List<QuestionRow> get rows => FirstQuestion(json).rows;
  List<List<Piece>> get rest => FirstQuestion(json).rest;
}

/// What was changed already when taking a proposal did not get to its end.
extension type Earlier(Json json) {
  List<String> get files => _names(json, 'files');

  /// Those of them that were not there before.
  List<String> get added => _names(json, 'new');
  String? get place => json['place'];

  /// Nothing if a shell could take it for something else.
  String? get command => json['command'];
}

extension type Taken(Json json) {
  List<String> get files => _names(json, 'files');
  List<String> get added => _names(json, 'new');
  ({String place, String? command, int files})? get before =>
      maybe(json['before'], (one) => (place: one['place'] as String, command: one['command'] as String?, files: one['files'] as int));
  List<Earlier> get earlier => listOf(json['earlier'], Earlier.new);

  /// The agent proposed something else in the meantime.
  bool get isOther => json['is_other'];
}

List<String> _names(Json json, String field) => (json[field] as List? ?? const []).cast();

/// Such as `a, b and c`. The names are marked already if they have to be.
String _and(List<String> all) => all.length < 2 ? all.join() : '${all.take(all.length - 1).join(', ')} and ${all.last}';

/// The line at the top. Nothing if no proposal waits.
({String words, String button})? topWords(List<Waiting> all) {
  final names = [for (final one in all) if (!one.isDamaged) one.name], isOne = names.length == 1;
  if (names.isEmpty) return null;
  return (words: 'Your agent proposes ${isOne ? 'a change' : '${names.length} changes'}: ${_and(names)}.', button: 'Look at ${isOne ? 'it' : 'them'}');
}

/// What stands above the cards that a proposal would change, by their steps.
Map<String, String> marksOf(List<Waiting> all) {
  final by = <String, List<String>>{};
  for (final one in all) {
    for (final step in one.steps) {
      (by[step] ??= []).add(one.name);
    }
  }
  return {for (final MapEntry(key: step, value: names) in by.entries) step: 'changed by ${names.length == 1 ? names.single : count(names.length, 'proposal')}'};
}

String halfWords(Half half) {
  final run = half.run, added = half.added;
  final (what, again) = run == null ? ('Taking ${coded(half.name)}', 'Take it') : ('Bringing back run $run', 'Bring it back');
  final but = half.same.isEmpty ? '' : ', but not ${listed(half.same)}', gone = added.isEmpty ? '' : ' Delete ${listed(added)} then.';
  return '$what did not get to its end: ${listed(half.changed)} changed$but. $again again, or copy your versions from before back.$gone They are here:';
}

/// Such as `5 minutes ago`.
String agoOf(num at, [DateTime? now]) {
  final time = now ?? DateTime.now(), minutes = ((time.millisecondsSinceEpoch / 1000 - at) / 60).floor();
  if (minutes < 1) return 'just now';
  if (minutes < 60) return '${count(minutes, 'minute')} ago';
  final when = whenOf(at, time);
  return when.day == 'today' ? '${count(minutes ~/ 60, 'hour')} ago' : 'at ${when.whole}';
}

/// How heavy the project is with the proposal or without it. The tone is a meaning that has a colour.
({String words, String tone}) gradeWords(ProposedWeight weight) {
  final grade = weight.grade;
  return (words: grade == null ? 'not known yet' : weight.isAtLeast ? 'at least $grade' : grade, tone: grade ?? 'note');
}

/// How the work grows, before and after. Nothing if that stays, as with most changes.
({String before, String now})? growthWords(ProposedWeight before, ProposedWeight now) =>
    before.growth == now.growth ? null : (before: before.growth ?? 'growth unknown', now: now.growth ?? 'growth unknown');

/// How much there is to go through, before and after.
String? workWords(ProposedWeight before, ProposedWeight now) {
  String least(ProposedWeight weight) => weight.isAtLeast ? 'at least ${weight.work}' : weight.work!;
  if (before.work == null && now.work == null) return null;
  if (before.work == now.work && before.isAtLeast == now.isAtLeast) return large('${least(now)} of work in both');
  if (before.work == null) return large('${least(now)} of work after');
  if (now.work == null) return large('${least(before)} of work before');
  return large('${least(before)} of work before, ${least(now)} after');
}

/// What it is (`step`, `view`, `chart` or `story`), and its name for people. No step has a slash in
/// its name.
({String kind, String title}) pieceOf(String name) {
  final [folder, ...rest] = name.split('/');
  if (rest.isEmpty) return (kind: 'step', title: name);
  final file = rest.first;
  if (folder == 'views' || folder == 'charts') return (kind: folder == 'views' ? 'view' : 'chart', title: file.replaceFirst(RegExp(r'\.toml$'), ''));
  // The dash is there where Windows does not take the name of the step alone.
  return (kind: 'story', title: file.replaceFirst(RegExp(r'-?\.md$'), ''));
}

/// What views, stories and charts do, or nothing if there are only steps.
String? quietWords(List<String> names) {
  final kinds = {for (final name in names) pieceOf(name).kind};
  final said = [
    if (kinds.contains('view') || kinds.contains('story')) 'A view and a story run nothing, so they add no weight and no rights.',
    // Without it, the step could run inside another one, or in the database.
    if (kinds.contains('chart'))
      'A chart runs nothing by itself, but its step then keeps its result on this computer, also if it comes from a database. The weight above counts that.',
  ];
  return said.isEmpty ? null : [...said, 'Without the tick, they stay as they are.'].join(' ');
}

/// Such as `2 steps and 1 view`.
String counted(List<String> names) {
  int many(String kind) => names.where((name) => pieceOf(name).kind == kind).length;
  final stories = many('story');
  return _and([
    for (final kind in const ['step', 'view', 'chart']) if (many(kind) case final number when number > 0) count(number, kind),
    if (stories > 0) stories == 1 ? '1 story' : '${inGroups(stories)} stories',
  ]);
}

/// What the button says that takes what is ticked.
String takeWords(About about) => about.picked.isEmpty ? 'Take it' : 'Take ${counted(about.picked)}';

/// How one names it in a sentence.
String _calledOf(String name) {
  final (:kind, :title) = pieceOf(name);
  return switch (kind) { 'step' => coded(name), 'view' || 'chart' => 'the $kind ${coded(title)}', _ => 'the story of ${coded(title)}' };
}

String _viewWords(TwoViews view) {
  final (:before, :now) = view;
  if (before == null) return 'a new view with ${count(now.cards.length, 'card')}';
  final pairs = differing(before.cards, now.cards);
  int many(bool Function(Pair pair) what) => pairs.where(what).length;
  final added = many((pair) => pair.before == null), changed = many((pair) => pair.before != null && pair.now != null), gone = many((pair) => pair.now == null);
  final parts = [
    if (added > 0) '$added new ${added == 1 ? 'card' : 'cards'}',
    if (changed > 0) '${count(changed, 'card')} changed',
    if (gone > 0) '${count(gone, 'card')} gone',
  ];
  return parts.isEmpty ? 'view changed' : 'view, ${parts.join(', ')}';
}

/// What happens to a step, behind its name.
String stepWords(ProposedStep step) {
  final is_ = step.is_, kind = pieceOf(step.name).kind, by = step.usedBy;
  if (kind == 'chart') return switch (is_) { 'new' => 'a new chart on the canvas', 'gone' => 'goes away', _ => 'chart changed' };
  if (step.view case final view?) return _viewWords(view);
  if (kind == 'story') return is_ == 'new' ? 'a new story' : 'story changed';
  final what = switch (is_) { 'new' => 'a new step', 'gone' => 'goes away', _ => step.files.isEmpty ? 'setup changed' : 'code changed' };
  return by.isEmpty ? what : '$what. ${listed(by)} ${by.length == 1 ? 'uses' : 'use'} it';
}

/// What is different in the columns and the work of a step.
List<String> changesOf(ProposedStep step) {
  final (:before, :now) = step.work;
  final gone = step.columnsGone, added = step.columnsNew;
  String columns(List<String> names) => '${names.length == 1 ? 'column' : 'columns'} ${listed(names)}';
  return [
    if (before != null && now != null && before != now) '${large(before)} of work before, $now after.',
    if (gone.isNotEmpty) 'Without the ${columns(gone)}.',
    if (added.isNotEmpty) 'With the new ${columns(added)}.',
  ];
}

/// Why a step cannot be left out. Nothing if somebody picked it.
String? alongWords(ProposedStep step) {
  final by = step.neededBy;
  if (!step.isPicked || by.isEmpty) return null;
  return 'It comes along, because ${_and([for (final name in by) _calledOf(name)])} ${by.length == 1 ? 'needs' : 'need'} it.';
}

/// The steps whose results would be other ones.
Set<String> comingOf(List<ProposedStep> steps) => {for (final step in steps) if (step.isPicked && step.is_ != 'gone') step.name};

/// The cards of a view that differ, and what to say about the rest of it. `showsOld` says that
/// cards have a result that is another one after the next run.
({List<Pair> pairs, String? words, bool showsOld}) cardsOf(TwoViews view, Set<String> coming) {
  final (:before, :now) = view;
  final pairs = differing(before?.cards ?? const [], now.cards);
  String called(View view) => view.title ?? view.name;
  final String? words;
  if (before != null && called(before) != called(now)) {
    words = 'The title was “${called(before)}” and is now “${called(now)}”.';
  } else if (before != null && before.mistake == null && pairs.isEmpty) {
    words = 'It has the same cards. Only their order or something else in the file is different.';
  } else {
    words = null;
  }
  final showsOld = pairs.any((pair) => pair.now != null && usedBy(pair.now!).any((name) => coming.contains(stepIn(name))));
  return (pairs: pairs, words: words, showsOld: showsOld);
}

/// The two values, if the result is a single one. A table without a key has the row of then and
/// the row of now below each other.
(String, String)? _valuesOf(ProposedResult result) {
  if (result.is_ == 'values') return (result.before!, result.now!);
  if (result.is_ != 'table' || result.columns.length != 1 || result.rows.length != 2 || result.all.any((many) => many != 1)) return null;
  final rows = result.rows;
  if (rows.any((row) => (row.key?.length ?? 0) > 0)) return null;
  final then = rows.where((row) => row.now == null).firstOrNull?.before?[0], now = rows.where((row) => row.before == null).firstOrNull?.now?[0];
  return then == null || now == null ? null : (then, now);
}

/// What to say about a result behind its name, in one line. With a colon, there is no room before it.
String resultWords(ProposedResult result) {
  final words = result.words, small = words.isEmpty ? '' : '${words[0].toLowerCase()}${words.substring(1)}';
  if (_valuesOf(result) case (final then, final now)) return '$then → $now';
  return switch (result.is_) {
    'same' => 'is the same',
    'other' => 'is $small',
    // These go on with the name in front of them.
    'not_compared' => RegExp(r'^(new|gone)\b').hasMatch(words) ? 'is $words' : words,
    _ => ': $small',
  };
}

/// Whether there is more to see of a result than its line.
bool hasMore(ProposedResult result) =>
    result.notes.isNotEmpty || (_valuesOf(result) == null && (result.is_ == 'table' || result.is_ == 'lines'));

/// About results that nobody compared.
String? betweenWords(List<String> between) => between.isEmpty
    ? null
    : 'Not compared, because other steps go on from ${between.length == 1 ? 'it' : 'them'}: ${between.map(coded).join(', ')}';

/// The files that stand below their step, and those that stand alone. A file that two steps bring
/// is below the first one.
({Map<String, List<ProposedFile>> of, List<ProposedFile> rest}) filesOf(List<ProposedStep> steps, List<ProposedFile> files) {
  final left = [...files], of = <String, List<ProposedFile>>{};
  for (final step in steps) {
    if (!step.isPicked) continue;
    final its = step.files, mine = [for (final file in left) if (!file.isProject && its.contains(file.file)) file];
    left.removeWhere(mine.contains);
    of[step.name] = mine;
  }
  return (of: of, rest: left);
}

/// The steps that somebody left out, after a click on one of them.
List<String> ticked(List<String> off, String name) => off.contains(name) ? [for (final one in off) if (one != name) one] : [...off, name];

/// What there is to say about new rights if nobody knows them.
String noRightsWords(List<ProposedStep> steps) {
  if (steps.any((step) => step.isPicked)) return 'Nobody knows, because these steps do not fit together.';
  return steps.any((step) => step.isFree) ? 'Tick a step to see them.' : 'No step can be taken now.';
}

/// All about the new rights, each line with `soft`, `note` or no tone. The last ones can be a
/// notice of the core, which is no text for `Named`.
List<({String text, String? tone, bool isNamed})> rightsWords(About about) {
  ({String text, String? tone, bool isNamed}) line(String text, [String? tone, bool isNamed = false]) => (text: text, tone: tone, isNamed: isNamed);
  if (!about.knowsRights) return [line(noRightsWords(about.steps), 'soft')];
  final rights = about.rights, code = about.code, notice = code?.notice;
  return [
    if (rights != null) ...[
      line('${count(rights.rows.length, 'new thing')} that it would do on your computer', 'note'),
      line('Cakrawala asks you before it does that.', 'soft'),
      // Without anything that holds a program back, its code can do more than what stands here.
    ] else if (notice != null)
      line('No new program')
    else ...[line('None'), line('It starts no new program and reads no new file.', 'soft')],
    if (code != null) line(codeWords(code.steps), notice == null ? 'soft' : 'note', true),
    if (notice != null) line(notice, 'note'),
  ];
}

/// Programs with other code, which nobody is asked about again.
String codeWords(List<String> steps) =>
    'The code of ${listed(steps)} is different. ${steps.length == 1 ? 'It runs' : 'They run'} without another question.';

/// A step of the user that has a file of the proposal too.
String otherWords(({String step, String file}) other) => 'Your step ${coded(other.step)} uses ${coded(other.file)} too, so this changes it.';

/// What there is to say after some were taken.
List<String> takenWords(Taken taken) {
  final before = taken.before, many = before?.files ?? 0;
  return [
    '${listed(taken.files)} changed.',
    if (before != null) 'Your ${many == 1 ? 'version' : 'versions'} from before ${many == 1 ? 'is' : 'are'} in ${coded(before.place)}.',
    ..._undoWords('To undo this', taken.added, before?.command, many),
  ];
}

/// Ends with a colon if there is a command to show.
List<String> _undoWords(String start, List<String> added, String? command, int files) {
  final end = command == null ? '.' : ':';
  if (added.isNotEmpty) return ['$start, delete ${listed(added)}${files > 0 ? ', and copy the rest back$end' : '.'}'];
  if (files == 0) return const [];
  return ['$start, copy ${files == 1 ? 'it' : 'them'} back${command == null ? '.' : ' in a terminal:'}'];
}

List<String> earlierWords(Earlier earlier, {required bool isRefused}) {
  final files = earlier.files, place = earlier.place, left = files.length - earlier.added.length;
  return [
    isRefused
        ? '${listed(files)} ${files.length == 1 ? 'is still the one' : 'are still those'} of your agent, because taking it did not get to its end.'
        : '${listed(files)} changed already when taking it did not get to its end.',
    if (place != null) 'Your ${left == 1 ? 'version' : 'versions'} from before that ${left == 1 ? 'is' : 'are'} in ${coded(place)}.',
    ..._undoWords('To undo that${isRefused ? '' : ' too'}', earlier.added, earlier.command, left),
  ];
}

String? stayWords(List<String> stay) {
  const most = 5;
  if (stay.isEmpty) return null;
  final names = stay.length > most ? '${stay.take(most).map(coded).join(', ')} and ${stay.length - most} more' : listed(stay);
  final (are, stays) = stay.length == 1 ? ('is', 'stays') : ('are', 'stay');
  return '$names $are not in the proposal, but $stays in your project, so results can be different.';
}
