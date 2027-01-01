// What the core says about a project (`crates/cli/src/board/state.rs`), and how it becomes cards
// and wires. Knows nothing of widgets.
//
// The types only give names to the fields of the JSON. They cost nothing, and a changed copy is
// a map with other fields: `Project({...project.json, 'run': run})`.

import 'canvas/cards.dart';
import 'core/door.dart';
import 'names.dart';
import 'panel/kinds.dart';

/// The list in this field, with each of its maps as a type.
List<T> listOf<T>(Object? field, T Function(Json) of) => [for (final one in (field as List?) ?? const []) of(one as Json)];
T? maybe<T>(Object? field, T Function(Json) of) => field == null ? null : of(field as Json);

extension type Progress(Json json) {
  double get part => (json['part'] as num).toDouble();
  String get done => json['done'];
  String get more => json['more'];
}

extension type Standing(Json json) {
  /// `data`, `asks_first`, `unknown`, `inside`, `up_to_date`, `would_run`, `may_run`, `waiting`, `running`,
  /// `elsewhere`, `failed`, `stopped`, `skipped`, `not_run` or `cannot_run`.
  String get is_ => json['is'];
  String get word => json['word'];
  String get more => json['more'];

  /// The same in about three words, if it is long.
  String? get brief => json['brief'];
  String? get message => json['message'];
  num? get ranAt => json['ran_at'];
  double? get seconds => (json['seconds'] as num?)?.toDouble();

  /// How far it is, from 0 to 1. Only while it runs, and only if that can be known.
  Progress? get progress => maybe(json['progress'], Progress.new);
}

extension type Result(Json json) {
  String get name => json['name'];
  String get type => json['type'];

  /// `rows`, `text`, `picture`, `page`, `file` or `nothing`.
  String get shows => json['shows'];
  bool get isThere => json['is_there'];

  /// Whether there is only one from an earlier run.
  bool get isOld => json['is_old'];
}

extension type Place(Json json) {
  String get at => json['at'];
  String get code => json['code'];
}

/// What a step can be given besides its data (`crates/engine/src/knobs.rs`).
extension type Knob(Json json) {
  /// As the code or the command line calls it.
  String get name => json['name'];

  /// `whole`, `number`, `switch`, `text` or `one_of`.
  String get takes => json['takes'];
  List<String>? get options => (json['options'] as List?)?.cast();

  /// What the step gets now. Nothing if only the code knows it.
  String? get value => json['value'];

  /// The same if the project file says nothing about it.
  String? get usual => json['usual'];
  bool get isSet => json['is_set'];
  bool get canGoBack => json['can_go_back'];

  /// Whether only the project file names it, and not the code.
  bool get isExtra => json['is_extra'];
}

extension type Setting(Json json) {
  String get name => json['name'];

  /// As somebody would type it.
  String get value => json['value'];
}

extension type May(Json json) {
  bool get network => json['network'];
  bool get gpu => json['gpu'];

  /// These two can only be changed in the project file.
  bool get everything => json['everything'];
  List<String> get paths => (json['paths'] as List).cast();
}

/// What can be changed about a step. Nothing for what this kind of step does not have.
extension type Setup(Json json) {
  List<Setting>? get settings => json['settings'] == null ? null : listOf(json['settings'], Setting.new);
  May? get may => maybe(json['may'], May.new);

  /// What its code or its command line says that it takes.
  List<Knob> get knobs => listOf(json['knobs'], Knob.new);
}

extension type Input(Json json) {
  String get name => json['name'];
  String get from => json['from'];
  String get result => json['result'];
  String get type => json['type'];
}

/// What a card shows of a result. `type` is that of the column, if the value is from a table.
extension type Glance(Json json) {
  String get result => json['result'];
  bool get hasValue => json.containsKey('value');
  String? get value => json['value'];
  String? get type => json['type'];
  String? get picture => json['picture'];
}

extension type Weight(Json json) {
  String get words => json['words'];

  /// `light`, `medium`, `heavy` or `extreme`.
  String get grade => json['grade'];
  num get bytes => json['bytes'];
  String get work => json['work'];
  String? get mostly => json['mostly'];

  /// `plan`, `guess` or `learned`.
  String get by => json['by'];
}

extension type Unknown(Json json) {
  String get why => json['why'];
  Place? get place => maybe(json['place'], Place.new);

  /// What has to run before it is known, if that is all: `run` for the step itself, or `inputs`.
  String? get until => json['until'];
}

/// What is wrong with the SQL of a step.
extension type Wrong(Json json) {
  String get short => json['short'];
  String get message => json['message'];
}

extension type Slow(Json json) {
  String get why => json['why'];
  List<Place> get places => listOf(json['places'], Place.new);
}

extension type Step(Json json) {
  String get name => json['name'];

  /// `data`, or what it runs in.
  String get kind => json['kind'];
  String? get file => json['file'];
  List<Input> get inputs => listOf(json['inputs'], Input.new);
  List<Result> get results => listOf(json['results'], Result.new);
  Setup get setup => Setup(json['setup']);

  /// Why the results are not what it would give now, if they are from an earlier run: `changed`, `earlier` or `maybe`.
  String? get old => json['old'];
  int? get rows => json['rows'];
  List<Glance> get looks => listOf(json['looks'], Glance.new);
  Weight? get weight => maybe(json['weight'], Weight.new);
  String? get growth => json['growth'];
  Unknown? get unknown => maybe(json['unknown'], Unknown.new);
  Wrong? get mistake => maybe(json['mistake'], Wrong.new);
  Slow? get slow => maybe(json['slow'], Slow.new);
  String? get trouble => json['trouble'];
  Standing get standing => Standing(json['standing']);
}

/// How a story begins. `trouble` is why nothing of it can be shown.
extension type Beginning(Json json) {
  String get text => json['text'];
  String get version => json['version'];
  String? get trouble => json['trouble'];
}

extension type Mistake(Json json) {
  String get file => json['file'];
  int? get line => json['line'];
  String get message => json['message'];
}

extension type Heaviest(Json json) {
  String get step => json['step'];
  String get work => json['work'];
  String? get mostly => json['mostly'];
}

extension type Fastest(Json json) {
  String get step => json['step'];
  String? get growth => json['growth'];
  String? get more => json['more'];
}

extension type Overall(Json json) {
  String get words => json['words'];
  String? get grade => json['grade'];
  String? get growth => json['growth'];
  Heaviest? get heaviest => maybe(json['heaviest'], Heaviest.new);
  Fastest? get fastest => maybe(json['fastest'], Fastest.new);
  List<String> get unknown => (json['unknown'] as List).cast();

  /// How many steps run when everything runs.
  int get wouldRun => json['would_run'];
}

extension type Run(Json json) {
  String? get step => json['step'];

  /// It is light SQL that nobody clicked for. It is soon over, and a click does not wait for it.
  bool get isLight => json['is_light'];
  double get seconds => (json['seconds'] as num).toDouble();
  bool get isStopping => json['is_stopping'];

  /// Before that, it looks at the data and weighs.
  bool get hasStarted => json['has_started'];
}

/// A part of the first question. `is` says which colour it has: `plain`, `command`, `option`, `notice`, `soft` or `name`.
extension type Piece(Json json) {
  String get text => json['text'];
  String get is_ => json['is'];
}

List<List<Piece>> _lines(Object? field) => [for (final line in field as List) listOf(line, Piece.new)];

extension type QuestionRow(Json json) {
  String get step => json['step'];

  /// Whether the words are those of a command, and not ours.
  bool get isCommand => json['is_command'];
  List<Piece> get words => listOf(json['words'], Piece.new);
  List<String> get below => (json['below'] as List).cast();
  List<List<Piece>> get notes => _lines(json['notes']);
}

/// What the project asks before its first run (`crates/cli/src/board/question.rs`).
extension type FirstQuestion(Json json) {
  String get id => json['id'];
  String get name => json['name'];
  String get folder => json['folder'];
  List<QuestionRow> get rows => listOf(json['rows'], QuestionRow.new);
  List<List<Piece>> get rest => _lines(json['rest']);
}

/// The question about heavy steps.
extension type Asks(Json json) {
  String get id => json['id'];
  String? get step => json['step'];
  List<String> get steps => (json['steps'] as List).cast();
  String get text => json['text'];

  /// Whether something is left to run without them.
  bool get hasRest => json['has_rest'];
}

extension type RunNow(Json json) {
  Run get run => Run(json['run']);
  Json get steps => json['steps'];
}

/// Whether light SQL runs by itself, and what is in its way. `next` are the steps that start
/// without a click as soon as nothing else runs.
extension type Light(Json json) {
  bool get isOn => json['is_on'];
  String? get trouble => json['trouble'];
  String? get hint => json['hint'];
  List<String> get next => (json['next'] as List).cast();
}

extension type LastRun(Json json) {
  String get words => json['words'];
  bool get isGood => json['is_good'];
  bool get wasStopped => json['was_stopped'];
  String? get notice => json['notice'];
}

extension type Link(Json json) {
  String get from => json['from'];
  String? get result => json['result'];
  String get to => json['to'];
  String? get input => json['input'];
  String? get answer => json['answer'];
}

extension type Project(Json json) {
  String? get name => json['name'];
  String get folder => json['folder'];

  /// With these, there are no steps.
  List<Mistake>? get mistakes => json['mistakes'] == null ? null : listOf(json['mistakes'], Mistake.new);
  List<Mistake> get warnings => listOf(json['warnings'], Mistake.new);

  /// Why nothing of it can be shown.
  String? get trouble => json['trouble'];
  Overall? get overall => maybe(json['overall'], Overall.new);

  /// What the project asks before its first run.
  FirstQuestion? get question => maybe(json['question'], FirstQuestion.new);
  Light get light => Light(json['light']);
  Asks? get asks => maybe(json['asks'], Asks.new);
  Run? get run => maybe(json['run'], Run.new);

  /// Whether another program runs steps of the project, such as one in a terminal.
  bool get isRunningElsewhere => json['is_running_elsewhere'];
  LastRun? get lastRun => maybe(json['last_run'], LastRun.new);
  List<Step>? get steps => json['steps'] == null ? null : listOf(json['steps'], Step.new);

  /// What somebody tries in the scratchpad (`scratch/tries.dart`).
  List<Json> get tries => (json['tries'] as List? ?? const []).cast();

  /// The pages of cards that explain the results (`views/views.dart`).
  List<Json> get views => (json['views'] as List? ?? const []).cast();

  /// The charts that stand on the canvas. Each has one card.
  List<Json> get charts => (json['charts'] as List? ?? const []).cast();

  /// How the story of each step begins, by its name.
  Map<String, Beginning> get stories => {for (final MapEntry(:key, :value) in (json['stories'] as Json? ?? const {}).entries) key: Beginning(value)};

  /// What agents want to change (`proposals/proposals.dart`).
  Json get proposals => json['proposals'];

  /// The cards that were moved by hand (`canvas/layout.dart`).
  Json get places => json['places'] ?? const {};

  /// The wires that somebody gave a colour (`colouring.dart`).
  List<Json> get wireColours => (json['wire_colours'] as List? ?? const []).cast();

  /// How often a launcher moved cards or coloured wires.
  int get placed => json['placed'];

  /// The steps whose cards show their settings.
  List<String> get openCards => (json['open_cards'] as List? ?? const []).cast();

  /// How often the project was looked at. What is shown of a step can be different then.
  int get looks => json['looks'];
  List<Link>? get wires => json['wires'] == null ? null : listOf(json['wires'], Link.new);

  /// A step and all that it needs. A wire from it to one of these would lead in a circle.
  Set<String> needsOf(String step) => _needsOf(this, step);
}

String noResultYet(String kind) => kind == 'python' ? 'No result yet. Python steps start only when you click Run.' : 'No result yet.';

/// What to say about a result that is not from the step as it is now. Nothing after a failure,
/// because the words about that say it already. They are not there if a mistake is shown.
({String word, String why})? ageOf(Step step) {
  final old = step.old;
  if (old == null || (step.standing.is_ == 'failed' && step.mistake == null)) return null;
  return (
    word: old == 'maybe' ? 'May be out of date.' : 'Out of date.',
    why: old == 'changed' ? 'This result is from before your last change.' : 'This result is from an earlier run.',
  );
}

const soon = 'It runs in a moment. The result appears here.';

/// What to say about a step without a result while something else runs. Nothing if nothing else does.
String? waitsForRun(Project state, Step step) {
  final run = state.run, is_ = step.standing.is_;
  if (is_ != 'would_run' && is_ != 'may_run') return null;
  if (!state.isRunningElsewhere && (run == null || run.isLight)) return null;
  // It looks at the data first, and only then says which steps are in it.
  if (run != null && !run.hasStarted && (run.step == null || _needsOf(state, run.step!).contains(step.name))) return soon;
  return 'Another run is still going. ${state.light.next.contains(step.name) ? 'This step starts after it.' : 'You can run this step after it.'}';
}

/// A step and all that it needs.
Set<String> _needsOf(Project state, String step) => _reached([step], state.wires ?? const [], (_) => true);

/// These steps, and what leads into them. It goes on behind a step only if `goesOn` says so.
Set<String> _reached(Iterable<String> steps, List<Link> wires, bool Function(String step) goesOn) {
  final reached = {...steps}, open = [...steps];
  while (open.isNotEmpty) {
    final step = open.removeLast();
    for (final wire in wires) {
      if (wire.to == step && goesOn(wire.from) && reached.add(wire.from)) open.add(wire.from);
    }
  }
  return reached;
}

/// Where to look for what a warning is about. Not for a wire that nothing reads, because both of
/// its ends are named and it can be changed right on the board.
String? placeOf(Mistake about) {
  if (RegExp(r'^warning: `[^`]+` gets `').hasMatch(about.message)) return null;
  return about.line == null ? about.file : '${about.file}:${about.line}';
}

/// `isRead` is whether it reads a result, and does not only wait.
typedef Reader = ({String name, bool isRead});

/// The steps that need this one.
List<Reader> readersOf(List<Link>? wires, String step) {
  final readers = <String, bool>{};
  for (final wire in wires ?? const <Link>[]) {
    if (wire.from == step) readers[wire.to] = (readers[wire.to] ?? false) || wire.input != null;
  }
  return [for (final MapEntry(:key, :value) in readers.entries) (name: key, isRead: value)];
}

/// What has to happen before a step can be deleted that others need.
String beforeDeleting(String step, List<Reader> readers) {
  final isMany = readers.length > 1;
  // Something that only waits has nothing in its code.
  final inCode = [for (final reader in readers) if (reader.isRead) reader.name];
  final wires = isMany ? 'the wires' : 'the wire';
  return [
    '${listed(readers.map((reader) => reader.name))} still ${isMany ? 'need' : 'needs'} ${coded(step)}.',
    inCode.isNotEmpty ? 'Take it out of the code of ${listed(inCode)}, and remove $wires.' : 'Remove $wires.',
    'Then you can delete it.',
  ].join(' ');
}

/// What still has the old name of a step after it got a new one, or nothing.
String? leftOf(List<Link>? wires, List<Step>? steps, String old) {
  final readers = {for (final wire in wires ?? const <Link>[]) if (wire.from == old && wire.input == old) coded(wire.to)};
  final file = steps?.where((step) => step.name == old && step.kind != 'data').firstOrNull?.file;
  final parts = [
    if (readers.isNotEmpty) '${readers.join(' and ')} still ${readers.length == 1 ? 'calls' : 'call'} it ${coded(old)}',
    if (file != null && file.split('/').last.split('.').first == old) 'its code is still in `$file`',
  ];
  return parts.isEmpty ? null : 'Renamed. ${large(parts.join(', and '))}.';
}

/// The first step that can be heavier than what is known of it, and why.
({String name, String why})? openOf(List<Step> steps) {
  final open = steps.where((step) => step.weight != null && step.unknown != null).firstOrNull;
  return open == null ? null : (name: open.name, why: open.unknown!.why);
}

/// What the line at the top says after the grade, for `Named`: `wrong`, `unknown`, `open`, `aged` or
/// `later`. With `open`, a step can be heavier than what is known of it.
typedef Said = ({String kind, String text});

/// Mistakes are red and what nobody can know is yellow. That steps have to run again is
/// neither: whoever changes a setting did nothing wrong.
List<Said> notesOnTop(Project state) {
  final steps = state.steps ?? const <Step>[], unknowns = state.overall?.unknown ?? const <String>[];
  final wrong = [for (final step in steps) if (step.mistake != null) step];
  final unknown = [for (final step in steps) if (step.mistake == null && unknowns.contains(step.name)) step];
  final later = [for (final step in unknown) if (step.unknown?.until != null) step];
  final never = [for (final step in unknown) if (step.unknown?.until == null) step];
  final open = never.isEmpty ? openOf(steps) : null;
  final aged = [for (final step in steps) if (step.old != null && const {'would_run', 'may_run'}.contains(step.standing.is_)) step];
  String names(List<Step> some) => listed(some.map((step) => step.name));
  final areOld = !aged.any((step) => step.old != 'maybe') ? 'may be' : aged.length == 1 ? 'is' : 'are';
  return [
    if (wrong.length == 1) (kind: 'wrong', text: 'Mistake in ${names(wrong)}: ${wrong.single.mistake!.short}.'),
    if (wrong.length > 1) (kind: 'wrong', text: 'Mistakes in ${names(wrong)}.'),
    if (never.isNotEmpty) (kind: 'unknown', text: '${names(never)}.${never.length == 1 ? ' ${never.single.unknown?.why ?? ''}' : ''}'.trimRight()),
    if (open != null) (kind: 'open', text: '${coded(open.name)}: ${open.why}'),
    if (aged.isNotEmpty) (kind: 'aged', text: '${count(aged.length, 'step')} $areOld out of date.'),
    if (later.length == 1) (kind: 'later', text: 'The weight of ${names(later)} is known once ${_whatFirst(steps, state.wires ?? const [], later.single)} has run.'),
    if (later.length > 1) (kind: 'later', text: 'The weights of ${names(later)} are known after the next run.'),
  ];
}

/// What has to run before the weight of a step is known.
String _whatFirst(List<Step> steps, List<Link> wires, Step step) {
  if (step.unknown!.until == 'run') return 'it';
  final byName = {for (final step in steps) step.name: step};
  // One that is inside another never has a result, so what it needs counts.
  bool isInside(String name) => byName[name]!.standing.is_ == 'inside';
  final ways = _reached([step.name], wires, isInside);
  final missing = {
    for (final wire in wires)
      if (ways.contains(wire.to) && !isInside(wire.from) && byName[wire.from]!.kind != 'data' && byName[wire.from]!.results.any((result) => !result.isThere)) wire.from,
  };
  return missing.length == 1 ? coded(missing.single) : 'what it needs';
}

const _done = {'data', 'inside', 'up_to_date'};

/// Another program does not tell what it runs. It can be only what is out of date and has all
/// that it needs.
Project withElsewhere(Project state) {
  final steps = state.steps, wires = state.wires ?? const <Link>[];
  if (!state.isRunningElsewhere || steps == null) return state;
  final stands = {for (final step in steps) step.name: step.standing.is_};
  bool isMissing(String name) =>
      // SQL that runs inside another step has no result of its own.
      (stands[name] == 'inside' && wires.any((wire) => wire.to == name && isMissing(wire.from))) || !_done.contains(stands[name]);
  // Of several that can give the same input, those that were left out give nothing.
  bool lacksOne(String name) {
    final into = [for (final wire in wires) if (wire.to == name) wire];
    bool isGiven(String input) {
      final left = [for (final wire in into) if (wire.input == input && stands[wire.from] != 'skipped') wire.from];
      return left.isNotEmpty && !left.any(isMissing);
    }

    return into.any((wire) => wire.input == null ? isMissing(wire.from) : !isGiven(wire.input!));
  }

  // What failed is tried again.
  bool canRun(Step step) => const {'would_run', 'failed'}.contains(step.standing.is_);
  return Project({
    ...state.json,
    'steps': [
      for (final step in steps)
        canRun(step) && !lacksOne(step.name) ? {...step.json, 'standing': {'is': 'elsewhere', 'word': 'may be running', 'more': ''}} : step.json,
    ],
  });
}

/// Whether light SQL waits for the yes of the user, which nobody would guess.
bool needsYes(Project state) => state.question != null && state.light.isOn && (state.steps ?? const []).any((step) => step.kind == 'sql');

/// What stands on top. A project with mistakes may have no name to read.
String titleOf(Project state) =>
    state.name ?? state.folder.split(RegExp(r'[/\\]')).where((part) => part.isNotEmpty).lastOrNull ?? state.folder;

/// The state with what is new about its run.
Project withRun(Project state, RunNow now) => Project({
  ...state.json,
  'run': now.run.json,
  'steps': state.steps == null
      ? null
      : [for (final step in state.steps!) now.steps[step.name] == null ? step.json : {...step.json, 'standing': now.steps[step.name]}],
});

/// The same when the core has ended, and with it all that ran.
Project withoutRun(Project state) => Project({
  ...state.json,
  'run': null,
  'steps': state.steps == null ? null : [
    for (final step in state.steps!)
      const {'running', 'waiting'}.contains(step.standing.is_) ? {...step.json, 'standing': {'is': 'stopped', 'word': 'stopped', 'more': ''}} : step.json,
  ],
});

const _open = {'asks_first', 'would_run', 'may_run', 'failed', 'stopped', 'skipped', 'not_run', 'unknown', 'waiting'};

/// What the button at the top says, and whether it can be used.
({String words, bool isOff}) runAllWords(Project state) {
  final run = state.run, many = state.overall?.wouldRun ?? 0;
  if (state.isRunningElsewhere || (run != null && !run.isLight)) return (words: 'Running', isOff: true);
  if (many > 0) return (words: 'Run ${count(many, 'step')}', isOff: false);
  // What failed counts as a step that would run, unless it cannot run at all.
  final cannot = state.steps?.any((step) => const {'cannot_run', 'failed', 'stopped'}.contains(step.standing.is_)) ?? false;
  return (words: cannot ? 'Cannot run' : 'Up to date', isOff: true);
}

/// What the button of a step says. Nothing if there is nothing to run.
String? runWords(Project state, String name) {
  final open = {for (final step in state.steps ?? const <Step>[]) if (_open.contains(step.standing.is_)) step.name};
  if (!open.contains(name)) return null;
  final needs = _needsOf(state, name)..remove(name);
  return 'Run $name${needs.any(open.contains) ? ' and what it needs' : ''}';
}

/// Such as 1,284,003. Shorter ones stay as they are, because they can be a year.
String separated(String number) => RegExp(r'^-?[1-9]\d{4,}(\.\d+)?$').hasMatch(number)
    ? number.replaceFirstMapped(RegExp(r'^-?\d+'), (whole) => _grouped(whole[0]!))
    : number;
String _grouped(String whole) => whole.replaceAll(RegExp(r'\B(?=(\d{3})+$)'), ',');

/// A single value as somebody reads it. A text can look like a number, such as a postcode, and
/// what a program gives is always one. So only a value from a table has separators.
String? valueWords(Glance look) {
  final value = look.value, type = look.type;
  return value != null && type != null && kindOf(type).isNumber ? separated(value) : value;
}

String count(int many, String what) => '${_grouped('$many')} $what${many == 1 ? '' : 's'}';

/// Such as 1,284.
String inGroups(int many) => _grouped('$many');

/// The words of the core, as a sentence.
String sentence(String text) {
  final whole = text.trim();
  return whole.isEmpty || RegExp(r'[.!?:…]$').hasMatch(whole) ? whole : '$whole.';
}

String large(String text) => text.isEmpty ? text : text[0].toUpperCase() + text.substring(1);

/// Where a picture is that is a result, once it is there.
typedef Pictures = String? Function(String step, String result);

String _shapeOf(Map<String, Step> steps, String from, String result) {
  final found = steps[from]?.results.where((one) => one.name == result).firstOrNull;
  if (found?.shows == 'rows') return 'table';
  return found?.type == 'value' || found?.type == 'choice' ? 'value' : 'file';
}

/// Stands before the heaviest step, as in the terminal.
const heaviestSign = '▲';

Grade? gradeOf(Step step, [String? heaviest]) {
  if (step.kind == 'data') return null;
  if (step.mistake != null) return (word: 'Mistake', tone: 'extreme');
  final weight = step.weight;
  if (weight == null) return (word: 'Unknown', tone: 'note');
  final word = large(weight.words);
  return (word: step.name == heaviest ? '$heaviestSign $word' : word, tone: weight.grade);
}

/// The step that is open at first: what failed, or else the heaviest, which the summary names.
String? firstOf(Project state) {
  final steps = state.steps ?? const <Step>[];
  final failed = steps.where((step) => step.mistake != null || const {'failed', 'cannot_run'}.contains(step.standing.is_)).firstOrNull;
  return failed?.name ?? state.overall?.heaviest?.step ?? steps.firstOrNull?.name;
}

const _new = 'not run yet';

/// The last line of a card: how it stands, in a few words.
Foot footOf(Step step) {
  final standing = step.standing, rows = step.rows, results = step.results, mistake = step.mistake;
  Foot foot(String text, {String mark = '', String? tone, double? seconds}) => (mark: mark, tone: tone, text: text, seconds: seconds);
  if (mistake != null) return foot(mistake.short, tone: 'extreme');
  final more = standing.more, word = standing.word, brief = standing.brief ?? '';
  // Its result is there, and is not what it would give now.
  if (brief.isNotEmpty) return foot(brief, tone: step.old == 'changed' && standing.is_ == 'would_run' ? 'note' : null);
  switch (standing.is_) {
    case 'data':
      return foot(rows == null ? 'data' : count(rows, 'row'));
    case 'asks_first':
      return foot(_new);
    case 'would_run':
      return foot(more == 'has not run yet' ? _new : more.isEmpty ? word : more);
    case 'waiting':
      return foot(more.isEmpty ? 'next' : 'needs $more');
    case 'up_to_date':
      final what = results.length == 1 ? results.single.type : '';
      final text = rows != null ? count(rows, 'row') : results.any((result) => result.shows == 'picture') ? 'picture' : what.isEmpty ? word : what;
      return foot(text, mark: '✓', tone: 'light');
    case 'running':
      final progress = standing.progress;
      // The panel has room for all of it.
      final short = word == 'getting Python packages' ? 'packages' : word;
      return foot(progress == null ? short : '${(100 * progress.part).floor()}%', tone: 'medium', seconds: standing.seconds ?? 0);
    case 'elsewhere':
      return foot(word, tone: 'medium');
    case 'failed' || 'cannot_run':
      // One that failed earlier "would run", and `more` says what happened.
      return foot(word == 'would run' ? more : word, mark: '✗', tone: 'extreme');
    case 'skipped' || 'stopped' || 'not_run':
      // Why is often too long for a card. The panel says it.
      return foot(word, tone: 'note');
    default:
      return foot(more.isEmpty ? word : more);
  }
}

CardLook? _lookOf(Step step, Pictures pictures) {
  final results = step.results, looks = step.looks, isOld = step.old != null;
  // The place for it is there before the first run, so that the card does not grow later.
  final picture = results.where((result) => result.shows == 'picture').firstOrNull;
  if (picture != null) return CardLook.picture(pictures(step.name, picture.name), isOld: isOld);
  // A step with a table and a value shows the rows of the table instead.
  if (results.length != 1) return null;
  final look = looks.firstOrNull;
  if (look != null && look.hasValue) return CardLook.value(valueWords(look) ?? 'empty', isOld: isOld);
  return results.single.type == 'value' ? CardLook.value('', isOld: isOld) : null;
}

Card cardOf(Step step, Map<String, Step> steps, String? heaviest, Pictures pictures) {
  final weight = step.weight;
  return Card(
    name: step.name,
    kind: step.kind == 'data' ? step.file ?? 'data' : step.kind,
    grade: gradeOf(step, heaviest),
    growth: step.growth,
    work: weight == null ? null : (text: weight.work, isGuess: weight.by == 'guess'),
    // An input can have several sources. It is still one connection point.
    inputs: [
      for (final MapEntry(:key, :value) in {for (final input in step.inputs) input.name: _shapeOf(steps, input.from, input.result)}.entries) (name: key, shape: value),
    ],
    results: [for (final result in step.results) (name: result.name, shape: _shapeOf(steps, step.name, result.name))],
    knobs: step.setup.knobs,
    look: _lookOf(step, pictures),
    foot: footOf(step),
    isData: step.kind == 'data',
    isWrong: step.mistake != null,
  );
}

List<Wire> wiresOf(Project state) => [
  for (final wire in state.wires ?? const <Link>[]) (from: wire.from, result: wire.result, to: wire.to, input: wire.input, label: wire.answer),
];
