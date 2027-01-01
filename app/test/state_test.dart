import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/panel/kinds.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';

Card find(Project state, String name) => cafe(state).cards.firstWhere((card) => card.name == name);
Foot foot(String text, {String mark = '', String? tone, double? seconds}) => (mark: mark, tone: tone, text: text, seconds: seconds);

/// How a step stands, put into the state.
void stand(Project state, String name, String how, [String word = '', String more = '', Json rest = const {}]) =>
    stepOf(state, name).json['standing'] = {'is': how, 'word': word, 'more': more, ...rest};

Json run({String? step, bool isLight = false, bool hasStarted = true}) =>
    {'step': step, 'is_light': isLight, 'seconds': 1, 'is_stopping': false, 'has_started': hasStarted};

void main() {
  test('the title is the name of the project, or of its folder if that cannot be read', () {
    String title(String? name, String folder) => titleOf(cafeState({'name': name, 'folder': folder}));
    expect(title('cafe', '/home/me/Work'), 'cafe');
    expect(title(null, '/home/me/Work'), 'Work');
    expect(title(null, r'C:\Users\me\Work\'), 'Work');
    expect(title(null, '/'), '/');
  });

  test('the heaviest card has the sign that the terminal uses', () {
    expect(find(cafeState(), 'chart').grade, (word: '▲ Light', tone: 'light'));
    expect(find(cafeState(), 'forecast').grade, (word: 'Light', tone: 'light'));
    final nobody = cafeState();
    nobody.overall!.json['heaviest'] = null;
    expect(find(nobody, 'chart').grade!.word, 'Light');
  });

  test('the café as cards', () {
    final (:cards, :wires) = cafe();
    expect([for (final card in cards) card.name], ['sales', 'daily', 'forecast', 'chart', 'shopping']);
    expect(wires.length, 6);
    final [sales, daily, forecast, chart, shopping] = cards;
    expect(sales.kind, 'data/sales.csv');
    expect(sales.grade, null);
    expect(sales.foot.text, '126 rows');
    expect(daily.grade, (word: 'Light', tone: 'light'));
    expect(daily.foot, foot('42 rows', mark: '✓', tone: 'light'));
    expect(forecast.results, [(name: 'busiest', shape: 'value'), (name: 'cups', shape: 'table')]);
    // Several results: only the number of rows shows.
    expect(forecast.look, null);
    expect([for (final port in chart.inputs) port.shape], ['table', 'table', 'value']);
    expect(chart.foot.text, 'picture');
    expect(shopping.look, const CardLook.value('15.0', isOld: false));
  });

  test('each card says how heavy its step is, how it grows and how much work it is', () {
    final state = cafeState();
    List<Object?> labels(String name) {
      final card = find(state, name);
      return [card.grade?.word, card.growth, card.work?.text, card.work?.isGuess];
    }

    expect(labels('daily'), ['Light', 'O(n log n)', '58 MB', false]);
    expect(labels('sales'), [null, null, null, null]);
    stepOf(state, 'chart').weight!.json.addAll({'by': 'guess', 'work': '~228 MB'});
    expect(labels('chart'), ['▲ Light', 'O(n)', '~228 MB', true]);
  });

  test('a card with a picture is as large before the first run', () {
    final state = cafeState(), after = find(state, 'chart').size;
    stepOf(state, 'chart').json['looks'] = <Object>[];
    expect(find(state, 'chart').size, after);
  });

  test('each way that a step can stand has words and never only a colour', () {
    for (final (how, word, more) in const [
      ('asks_first', '', ''), ('would_run', 'would run', 'has not run yet'), ('may_run', 'may run', 'if a says yes'),
      ('failed', 'failed', 'after 2 s'), ('failed', 'would run', 'failed last time'), ('cannot_run', 'cannot run', 'no such file'),
      ('skipped', 'skipped', 'a said no'), ('stopped', 'stopped', ''), ('not_run', 'not run', 'it would go over'),
      ('inside', '', 'runs inside b'), ('waiting', 'waiting', 'a'), ('running', 'running', ''),
    ]) {
      final state = cafeState();
      stand(state, 'daily', how, word, more);
      expect(find(state, 'daily').foot.text.length > 3, isTrue, reason: how);
    }
  });

  test('what is not known says so, and an input with two sources is one point', () {
    final state = cafeState(), chart = stepOf(state, 'chart');
    chart.json['weight'] = null;
    (chart.json['inputs'] as List).add({...chart.inputs.first.json, 'from': 'sales'});
    final card = find(state, 'chart');
    expect(card.grade, (word: 'Unknown', tone: 'note'));
    expect(card.inputs.length, 3);
  });

  test('a skipped step says so in one word, and the panel says why', () {
    final state = cafeState();
    stand(state, 'daily', 'skipped', 'skipped', 'low_stock said yes');
    expect(find(state, 'daily').foot.text, 'skipped');
  });

  test('a step that failed earlier does not only say that it would run', () {
    final state = cafeState();
    stand(state, 'daily', 'failed', 'would run', 'failed last time');
    expect(find(state, 'daily').foot.text, 'failed last time');
  });

  test('a new step has the same words before and after the first yes', () {
    final state = cafeState();
    stand(state, 'daily', 'asks_first');
    final before = find(state, 'daily').foot;
    stand(state, 'daily', 'would_run', 'would run', 'has not run yet');
    expect(find(state, 'daily').foot, before);
    // So short that the amount of work has room next to it.
    expect(hasRoom(find(state, 'daily')), isTrue);
  });

  test('the board opens with what failed, or else with the heaviest', () {
    final state = cafeState();
    expect(firstOf(state), 'chart');
    stepOf(state, 'forecast').standing.json['is'] = 'failed';
    expect(firstOf(state), 'forecast');
    expect(firstOf(Project({...state.json, 'steps': <Object>[], 'overall': null})), null);
  });

  test('the button of a step says what it runs', () {
    final state = cafeState();
    expect(runWords(state, 'chart'), null);
    expect(runWords(state, 'sales'), null);
    stand(state, 'chart', 'would_run');
    expect(runWords(state, 'chart'), 'Run chart');
    // `daily` comes before `forecast`, which is fine itself.
    stand(state, 'daily', 'failed');
    expect(runWords(state, 'chart'), 'Run chart and what it needs');
    expect(runWords(state, 'daily'), 'Run daily');
  });

  test('the button at the top never says that all is well when it is not', () {
    final state = cafeState(), overall = state.overall!.json;
    expect(runAllWords(state), (words: 'Up to date', isOff: true));
    overall['would_run'] = 1;
    expect(runAllWords(state), (words: 'Run 1 step', isOff: false));
    overall['would_run'] = 0;
    // Such as without the login of a database.
    stand(state, 'daily', 'cannot_run', 'cannot run', 'no login');
    expect(runAllWords(state), (words: 'Cannot run', isOff: true));
    state.json['run'] = run();
    expect(runAllWords(state), (words: 'Running', isOff: true));
    // Nobody has to wait for what runs by itself.
    state.json['run'] = run(isLight: true);
    overall['would_run'] = 2;
    expect(runAllWords(state), (words: 'Run 2 steps', isOff: false));
    // Without `uv` a Python step cannot run, and the run that found out says "failed" and "skipped".
    for (final is_ in ['failed', 'skipped', 'stopped']) {
      final state = cafeState()..overall!.json['would_run'] = 0;
      stand(state, 'forecast', is_);
      expect(runAllWords(state), (words: is_ == 'skipped' ? 'Up to date' : 'Cannot run', isOff: true), reason: is_);
    }
  });

  test('a result that is out of date is something to notice, and a step that never ran is not', () {
    final state = cafeState();
    stand(state, 'daily', 'would_run', 'would run', 'setting `days` was 7, is now 9', {'brief': 'days changed'});
    stepOf(state, 'daily').json['old'] = 'changed';
    expect(find(state, 'daily').foot, foot('days changed', tone: 'note'));
    stepOf(state, 'daily').json['old'] = null;
    expect(find(state, 'daily').foot, foot('days changed'));
  });

  test('a card has few words for why its step would run', () {
    final state = cafeState();
    stand(state, 'daily', 'may_run', 'may run', 'if the result of a changes', {'brief': 'waits for a'});
    expect(find(state, 'daily').foot, foot('waits for a'));
  });

  test('a step says that it waits for another run, and whether it starts then', () {
    final state = cafeState();
    stand(state, 'daily', 'would_run', 'would run');
    String? waits() => waitsForRun(state, stepOf(state, 'daily'));
    state.light.json['next'] = ['daily'];
    expect(waits(), null);
    state.json['run'] = run();
    expect(waits(), 'Another run is still going. This step starts after it.');
    // Only the core knows what starts, such as not if something it needs is not there.
    state.light.json['next'] = <String>[];
    expect(waits(), 'Another run is still going. You can run this step after it.');
    // Before it starts, a run does not say what is in it. It can be the one for this step.
    for (final step in [null, 'daily', 'chart']) {
      state.json['run'] = run(step: step, hasStarted: false);
      expect(waits(), soon, reason: '$step');
    }
    state.json['run'] = run(step: 'sales', hasStarted: false);
    expect(waits(), 'Another run is still going. You can run this step after it.');
    stand(state, 'daily', 'running');
    expect(waits(), null);
  });

  test('an old result says so, also when its new code has a mistake', () {
    final state = cafeState(), step = stepOf(state, 'daily');
    expect(ageOf(step), null);
    expect(ageOf(Step({...step.json, 'old': 'maybe'}))!.word, 'May be out of date.');
    stand(state, 'daily', 'failed', 'failed');
    step.json['old'] = 'changed';
    // It says "This is the result from before".
    expect(ageOf(step), null);
    step.json['mistake'] = {'short': 'no column called n', 'message': 'all of it'};
    expect(ageOf(step), (word: 'Out of date.', why: 'This result is from before your last change.'));
  });

  test('a warning says where, unless it is about a wire', () {
    String? warning(String message, [int? line = 4]) => placeOf(Mistake({'file': 'cakrawala.toml', 'line': line, 'message': message}));
    expect(warning('warning: no step uses the connection `shop`'), 'cakrawala.toml:4');
    expect(warning('could not be read', null), 'cakrawala.toml');
    expect(warning('warning: `clean` gets `trips`, but clean.sql does not use it yet'), null);
  });

  test('who needs a step, and what keeps its old name', () {
    Link wire(String from, String to, String? input) => Link({'from': from, 'result': 'output', 'to': to, 'input': input, 'answer': null});
    final wires = [wire('a', 'b', 'a'), wire('a', 'b', null), wire('a', 'c', null), wire('a', 'd', 'rows'), wire('b', 'a', 'b')];
    expect(readersOf(wires, 'a'), [(name: 'b', isRead: true), (name: 'c', isRead: false), (name: 'd', isRead: true)]);
    // Only what reads it has it in its code.
    expect(
      beforeDeleting('a', readersOf(wires, 'a')),
      '`b`, `c` and `d` still need `a`. Take it out of the code of `b` and `d`, and remove the wires. Then you can delete it.',
    );
    expect(beforeDeleting('a', [(name: 'c', isRead: false)]), '`c` still needs `a`. Remove the wire. Then you can delete it.');
    final step = {...cafeState().steps!.first.json, 'name': 'a', 'kind': 'sql', 'file': 'nodes/a.sql'};
    expect(leftOf(wires, [Step(step)], 'a'), 'Renamed. `b` still calls it `a`, and its code is still in `nodes/a.sql`.');
    expect(leftOf([], [Step({...step, 'file': 'other.sql'})], 'a'), null);
  });

  test('progress changes only the steps that run', () {
    final state = cafeState();
    final standing = <String, dynamic>{
      'is': 'running', 'word': 'running', 'more': '', 'seconds': 1.5, 'progress': {'part': 0.459, 'done': '1 GB', 'more': 'of 2.2 GB'},
    };
    final next = withRun(state, RunNow({'run': run(), 'steps': {'daily': standing}}));
    expect(next.run!.hasStarted, isTrue);
    expect(identical(next.steps![3].json, state.steps![3].json), isTrue);
    expect(find(next, 'daily').foot, foot('45%', tone: 'medium', seconds: 1.5));
    standing
      ..remove('progress')
      ..['word'] = 'getting Python packages';
    expect(find(next, 'daily').foot.text, 'packages');
    standing['word'] = 'running';
    expect(find(next, 'daily').foot.text, 'running');
  });

  test('kinds of columns in plain words', () {
    expect(
      [for (final type in ['HUGEINT', 'INTEGER', 'DOUBLE', 'DECIMAL(18,3)', 'VARCHAR', 'TIMESTAMP WITH TIME ZONE', 'INTEGER[]', 'GEOMETRY']) kindOf(type).word],
      ['whole number', 'whole number', 'number', 'number', 'text', 'date and time', 'list', 'geometry'],
    );
  });

  test('an empty panel says that Python waits for a click', () {
    expect(noResultYet('python'), 'No result yet. Python steps start only when you click Run.');
    expect(noResultYet('sql'), 'No result yet.');
  });

  test('a step that can be heavier than what is known of it is named', () {
    final state = cafeState(), step = stepOf(state, 'forecast');
    expect(openOf(state.steps!), null);
    const why = 'Most of the time in its last run it did nothing, and its work does not show that.';
    step.json['unknown'] = {'why': why, 'place': null};
    expect(openOf(state.steps!), (name: 'forecast', why: why));
    // Nothing at all is known of this one, and that is said elsewhere.
    step.json['weight'] = null;
    expect(openOf(state.steps!), null);
  });

  test('the line at the top stays calm about what a run answers', () {
    final state = cafeState();
    List<String> said() => [for (final (:kind, :text) in notesOnTop(state)) '$kind: $text'];
    expect(said(), isEmpty);
    // One setting of the forecast changed.
    for (final (name, old) in const [('forecast', 'changed'), ('chart', 'maybe'), ('shopping', 'maybe')]) {
      stepOf(state, name).json['old'] = old;
      stand(state, name, old == 'maybe' ? 'may_run' : 'would_run');
      for (final result in stepOf(state, name).results) {
        result.json.addAll({'is_there': false, 'is_old': true});
      }
    }
    expect(said(), ['aged: 3 steps are out of date.']);
    void unknown(String name, String? until, [String why = '']) {
      stepOf(state, name).json.addAll({'unknown': {'why': why, 'place': null, 'until': until}, 'weight': null});
      (state.overall!.json['unknown'] as List).add(name);
    }

    unknown('shopping', 'inputs');
    expect(said(), ['aged: 3 steps are out of date.', 'later: The weight of `shopping` is known once `forecast` has run.']);
    unknown('chart', 'run');
    expect(said()[1], 'later: The weights of `chart` and `shopping` are known after the next run.');
    // What no run tells is still said first, and why.
    unknown('daily', null, 'Its database does not say how much there is to read.');
    expect(said()[0], 'unknown: `daily`. Its database does not say how much there is to read.');
    stepOf(state, 'daily').json['mistake'] = {'short': 'no column called cup', 'message': 'all of it'};
    expect(said()[0], 'wrong: Mistake in `daily`: no column called cup.');
    stepOf(state, 'forecast').json['mistake'] = {'short': 'a', 'message': 'b'};
    expect(said()[0], 'wrong: Mistakes in `daily` and `forecast`.');
  });

  test('a step alone waits only for its own run, and one that may be old is not called old', () {
    final state = cafeState();
    stepOf(state, 'chart').json.addAll({'old': 'maybe', 'weight': null, 'unknown': {'why': '', 'place': null, 'until': 'run'}});
    stand(state, 'chart', 'may_run');
    state.overall!.json['unknown'] = ['chart'];
    expect([for (final said in notesOnTop(state)) said.text], ['1 step may be out of date.', 'The weight of `chart` is known once it has run.']);
  });

  test('while another program runs, only what can run now may be running', () {
    final state = cafeState({'is_running_elsewhere': true});
    void all(String how, List<String> names) {
      for (final name in names) {
        stand(state, name, how, 'would run', 'has not run yet');
      }
    }

    List<String> running() => [for (final step in withElsewhere(state).steps!) if (step.standing.is_ == 'elsewhere') step.name];
    expect(running(), isEmpty, reason: 'everything is up to date');
    all('would_run', ['daily', 'forecast', 'chart', 'shopping']);
    expect(running(), ['daily']);
    all('up_to_date', ['daily']);
    expect(running(), ['forecast']);
    // SQL inside another step never has a result that one could wait for.
    all('inside', ['daily']);
    expect(running(), ['forecast']);
    // It tries again what failed before.
    all('failed', ['forecast']);
    expect(running(), ['forecast']);
    // Of two that can give an input, one is enough if the other was left out.
    all('up_to_date', ['forecast', 'chart']);
    (state.json['wires'] as List).add({'from': 'chart', 'to': 'shopping', 'input': 'forecast', 'result': 'output', 'answer': null});
    expect(running(), ['shopping']);
    all('skipped', ['chart']);
    expect(running(), ['shopping']);
    all('would_run', ['chart']);
    expect(running(), ['chart']);
    expect(runAllWords(state), (words: 'Running', isOff: true));
    final here = Project({...state.json, 'is_running_elsewhere': false});
    expect(identical(withElsewhere(here).json, here.json), isTrue);
  });

  test('light SQL that waits for a yes says so, if there is any', () {
    final state = cafeState();
    expect(needsYes(state), isFalse);
    state.json['question'] = {'id': '1', 'name': 'cafe', 'folder': '/cafe', 'rows': <Object>[], 'rest': <Object>[]};
    expect(needsYes(state), isTrue);
    expect(needsYes(Project({...state.json, 'light': {...state.light.json, 'is_on': false}})), isFalse);
    expect(needsYes(Project({...state.json, 'steps': [for (final step in state.steps!) if (step.kind != 'sql') step.json]})), isFalse);
  });

  test('a mistake in SQL is what one sees first', () {
    final state = cafeState();
    stepOf(state, 'shopping').json['mistake'] = {'short': 'no column called pric', 'message': 'all of it'};
    final card = find(state, 'shopping');
    expect(card.grade, (word: 'Mistake', tone: 'extreme'));
    expect(card.foot, foot('no column called pric', tone: 'extreme'));
    expect(firstOf(state), 'shopping');
  });

  test('large numbers have separators, and what only looks like one stays', () {
    for (final MapEntry(:key, :value) in const {
      '1284003': '1,284,003', '-59050923111.25': '-59,050,923,111.25', '10000': '10,000', '2026': '2026', '15.0': '15.0',
      '0.123456': '0.123456', '00123': '00123', '2026-12-28': '2026-12-28', '1e+20': '1e+20',
    }.entries) {
      expect(separated(key), value);
    }
    String? value(String? type) => valueWords(Glance({'result': 'output', 'value': '10115', 'type': ?type}));
    expect([value('VARCHAR'), value('BIGINT'), value('DECIMAL(18,3)'), value(null)], ['10115', '10,115', '10,115', '10115']);
    expect(valueWords(Glance({'result': 'output', 'value': null, 'type': 'BIGINT'})), null);
  });

  test('a card is wide enough for a large number, and not for any text', () {
    final state = cafeState();
    (double, bool) width(String value, String type) {
      stepOf(state, 'shopping').json['looks'] = [{'result': 'output', 'value': value, 'type': type}];
      final card = find(state, 'shopping'), wide = card.size.width;
      return (wide, isLongValue(card.look!.value!, wide));
    }

    final (usual, _) = width('15.0', 'DOUBLE');
    expect(width('59050923111', 'HUGEINT'), (220.0, false));
    expect(width('a text that goes on for a while', 'VARCHAR'), (usual, true));
  });
}
