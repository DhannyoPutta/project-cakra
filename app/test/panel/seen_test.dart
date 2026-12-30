// What the panel says about a step and its results.

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/panel/areas.dart';
import 'package:cakrawala_app/panel/seen.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';

/// The café in which this step is something else.
(Project, Step) withStep(String name, Json changed, [Json state = const {}]) {
  final cafe = cafeState(state), step = stepOf(cafe, name);
  step.json.addAll(changed);
  return (cafe, step);
}

Json standing(String is_, {String word = '', String more = '', Json? progress}) => {
  'standing': {'is': is_, 'word': word, 'more': more, 'progress': progress},
};
Json result({bool isThere = false, bool isOld = false}) => {'name': 'output', 'type': 'table', 'shows': 'rows', 'is_there': isThere, 'is_old': isOld};

/// Why there is no result of the step `daily`, which has none.
String? whyOf(Json changed, {Json state = const {}, bool isOld = false}) {
  final (cafe, step) = withStep('daily', {'results': [result(isOld: isOld)], ...changed}, state);
  return resultsNow(cafe, step).why;
}

void main() {
  test('data has only the tabs that say something about it', () {
    final data = stepOf(cafeState(), 'sales'), daily = stepOf(cafeState(), 'daily');
    expect(shownIn(daily, tabs, const []).there, tabs);
    expect(shownIn(data, tabs, const []).there, [for (final tab in tabs) if (!const {'Code', 'Output', 'Why'}.contains(tab)) tab]);
    final only = shownIn(data, const ['Code'], const []);
    expect([only.there, only.tabs, only.tab], [<String>[], ['Code'], 'Code']);
    expect(shownIn(daily, tabs, const ['Code', 'Why']).tab, 'Code');
  });

  test('a step is read again when something about it changed, and not with its progress', () {
    String of(Json changed, {String times = '1'}) => Seen.of(withStep('daily', changed).$2, times: times, timesOfCode: 1).version;
    expect(of({}), of({}));
    expect(of({}), isNot(of({}, times: '2')));
    expect(of(standing('running', more: '3 s')), of(standing('running', more: '4 s')));
    expect(of(standing('up_to_date', more: '3 s')), isNot(of(standing('up_to_date', more: '4 s'))));
  });

  test('how heavy a step is stands next to its tabs', () {
    final cafe = cafeState();
    expect(weightWords(stepOf(cafe, 'sales')), null);
    expect(weightWords(stepOf(cafe, 'daily')), (work: '58 MB of work', by: null, isGuess: false));
    expect(weightWords(stepOf(cafe, 'chart')), (work: '192 MB of work', by: 'learned from its last run', isGuess: false));
    final weight = stepOf(cafe, 'chart').json['weight'] as Json;
    expect(weightWords(withStep('chart', {'weight': {...weight, 'by': 'guess'}}).$2), (work: '192 MB of work', by: 'guess from its code', isGuess: true));
    expect(weightWords(withStep('chart', {'weight': null}).$2)?.work, null);
  });

  test('a result that is there needs no words', () {
    final (cafe, step) = withStep('daily', {});
    final now = resultsNow(cafe, step);
    expect([now.shown.length, now.areOld, now.why, now.age], [1, false, null, null]);
  });

  test('without a result, it says what goes on', () {
    expect(whyOf(standing('failed')), 'It failed, so there is no result. Output says why.');
    expect(whyOf(standing('failed'), isOld: true), 'It failed. Output says why. This is the result from before.');
    expect(whyOf(standing('running', word: 'running')), 'Running. The result appears here.');
    expect(whyOf(standing('running', word: 'running', more: 'reading rows')), 'Running. Reading rows. The result appears here.');
    expect(whyOf(standing('waiting')), soon);
    expect(whyOf(standing('skipped', more: 'many said no')), 'It was skipped, so there is no result: many said no.');
    expect(whyOf(standing('inside', more: 'runs inside b')), 'No result of its own: it runs inside b.');
    expect(whyOf(standing('would_run')), 'No result yet.');
    expect(whyOf({...standing('would_run'), 'kind': 'python'}), noResultYet('python'));
    expect(whyOf(standing('would_run'), state: {'is_running_elsewhere': true, 'run': null}), startsWith('Another run is still going.'));
  });

  test('an old result says so, and what goes on now matters more', () {
    final (cafe, step) = withStep('daily', {'results': [result(isOld: true)], 'old': 'changed', ...standing('would_run')});
    final now = resultsNow(cafe, step);
    expect([now.shown.length, now.areOld, now.why, now.age?.word], [1, true, null, 'Out of date.']);
    // A mistake is said above it already.
    expect(whyOf({...standing('failed'), 'mistake': <String, Object?>{'text': 'wrong'}}), null);
  });

  test('nothing comes any more in an earlier run', () {
    expect(whyOf(standing('would_run'), state: {'past': <String, Object?>{}}), isNotNull);
    expect(whyOf(standing('waiting'), state: {'past': <String, Object?>{}}), isNot(soon));
  });

  test('what a message has already is not said twice', () {
    expect(isSaid('ValueError: no\n  rows.', 'It failed:  ValueError: no rows'), true);
    expect(isSaid('ValueError: other', 'ValueError: no rows'), false);
    expect([isSaid('', 'a'), isSaid('a', null)], [false, false]);
  });
}
