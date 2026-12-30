// What the panel says about a step: which of its tabs there are, what stands in the place of a
// result, and how heavy it is. Knows nothing of widgets.

import 'dart:convert';

import '../core/door.dart';
import '../history/history.dart';
import '../state.dart';
import 'areas.dart';

/// A step, and when it was like this. While the project has mistakes, the step is the last good
/// one, and only its code is newer.
extension type Seen(Json json) implements Step {
  /// `times` is how often the project was looked at, or which earlier run it is from.
  Seen.of(Step step, {required String times, required int timesOfCode}) : this({...step.json, 'times': times, 'times_of_code': timesOfCode});

  int get timesOfCode => json['times_of_code'];

  /// Changes whenever something about the step did, and then its parts are read again. Not with
  /// its progress, or a step that runs would be read all the time.
  String get version {
    final Standing(:is_, :more, :message, :ranAt) = standing;
    return jsonEncode([name, json['times'], is_, is_ == 'running' ? '' : more, message, ranAt, json['results']]);
  }

  /// The same for its story. Also another one after a look at the project, because a mistake there
  /// can be over then.
  String versionOfStory(Beginning? story) => '$timesOfCode ${story?.version ?? ''} ${story?.trouble ?? ''}';
}

/// What a file with data has nothing for, and why.
const notOfData = {
  'Code': 'a file with data, so it has no code',
  'Output': 'a file with data. It does not run, so it prints nothing',
  'Why': 'a file with data, so it never has to run',
};

/// What there is for a step in an area with these tabs, and what shows. Without any tab in `there`,
/// `notOfData` says why.
({List<String> there, List<String> tabs, String tab}) shownIn(Step? step, List<String> area, List<String> order) {
  final there = step?.kind == 'data' ? [for (final tab in area) if (!notOfData.containsKey(tab)) tab] : area;
  final tabs = there.isEmpty ? area : there;
  return (there: there, tabs: tabs, tab: openIn(tabs, order)!);
}

/// How heavy a step is, at the right of its tabs. Nothing for data, and no `work` if nobody knows.
({String? work, String? by, bool isGuess})? weightWords(Step step) {
  final weight = step.weight;
  if (step.kind == 'data') return null;
  if (weight == null) return (work: null, by: null, isGuess: false);
  final by = switch (weight.by) { 'guess' => 'guess from its code', 'learned' => 'learned from its last run', _ => null };
  return (work: '${weight.work} of work', by: by, isGuess: weight.by == 'guess');
}

/// What the tab with the results shows: some of them, which can be from before, and why there is
/// nothing newer. `age` is what to say about old ones.
typedef ResultsNow = ({List<Result> shown, bool areOld, String? why, ({String word, String why})? age});

ResultsNow resultsNow(Project state, Step step) {
  final results = step.results, there = [for (final one in results) if (one.isThere) one];
  // Only one of several ways can be wrong.
  if (there.isNotEmpty) return (shown: there, areOld: false, why: null, age: null);
  final old = [for (final one in results) if (one.isOld) one];
  // An earlier run is over, so nothing comes any more.
  if (thenOf(state) != null) return (shown: old, areOld: true, why: whyNothingThen(step), age: null);
  final waits = waitsForRun(state, step), isWrong = step.mistake != null;
  // What goes on now matters more than how old the result is.
  final isQuiet = !isWrong && const {'would_run', 'may_run'}.contains(step.standing.is_) && waits == null;
  final why = isWrong || (isQuiet && step.old != null) ? null : waits ?? _whyNothing(step, hasOld: old.isNotEmpty);
  return (shown: old, areOld: true, why: why, age: ageOf(step));
}

String _whyNothing(Step step, {required bool hasOld}) {
  final Standing(:is_, :word, :more, :progress) = step.standing;
  switch (is_) {
    case 'failed':
      return hasOld ? 'It failed. Output says why. This is the result from before.' : 'It failed, so there is no result. Output says why.';
    case 'running':
      // Without a count, `more` can be the last line that it printed.
      final far = progress == null ? more.trim() : [progress.done, progress.more.trim()].where((one) => one.isNotEmpty).join(', ');
      return '${large(word)}.${far.isEmpty ? '' : ' ${sentence(large(far))}'} The result appears here.';
    case 'elsewhere':
      return 'It may be running in a terminal. The result appears here.';
    case 'waiting':
      return soon;
    case 'up_to_date':
      return 'It is done. The result appears here.';
    case 'stopped':
      return 'Stopped before it finished, so there is no result.';
    case 'cannot_run':
      return 'It cannot run: ${sentence(more)}';
    case 'not_run':
      return 'It did not run: ${sentence(more)}';
    case 'skipped':
      return 'It was skipped, so there is no result: ${sentence(more)}';
    case 'inside':
      return 'No result of its own: it ${sentence(more)}';
    default:
      return noResultYet(step.kind);
  }
}

String _plain(String text) => text.replaceAll(RegExp(r'\s+'), ' ').trim().replaceFirst(RegExp(r'\.$'), '');

/// Whether a message above it has all of what a step printed already.
bool isSaid(String text, String? message) => _plain(text).isNotEmpty && _plain(message ?? '').contains(_plain(text));
