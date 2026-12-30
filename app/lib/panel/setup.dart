// What the Setup tab offers: which results can feed a step, and what a step can give. Knows
// nothing of widgets.

import '../names.dart';
import '../state.dart';

/// A result that can feed a step. Of a choice, the step only runs after this answer.
typedef Source = ({String step, String result, String words, bool isAnswer});

bool isChoice(Step step) => step.results.length == 1 && step.results.single.type == 'choice';

/// Everything that can feed this step without leading in a circle.
List<Source> sourcesOf(Project state, String name) => [
  for (final step in state.steps ?? const <Step>[])
    if (!state.needsOf(step.name).contains(name))
      if (isChoice(step))
        for (final answer in const ['yes', 'no']) (step: step.name, result: answer, words: '${step.name}: $answer', isAnswer: true)
      else if (step.results case final results)
        for (final result in results)
          (step: step.name, result: result.name, words: results.length == 1 ? step.name : '${step.name}.${result.name}', isAnswer: false),
];

/// The steps that this one only waits for, some of them for an answer.
List<({String from, String? answer})> waitsOf(Project state, String step) => [
  for (final wire in state.wires ?? const <Link>[]) if (wire.to == step && wire.input == null) (from: wire.from, answer: wire.answer),
];

/// What can still lead into a step: the sources without those that it waits for already.
List<Source> freeFor(Project state, String step) {
  final waits = waitsOf(state, step);
  return [for (final source in sourcesOf(state, step)) if (!waits.contains((from: source.step, answer: source.result))) source];
}

/// What the result of a program can be, in the words of the project file and in those of the app.
const _ofPrograms = [
  ('parquet', 'table'), ('csv', 'table (csv)'), ('value', 'value'), ('choice', 'yes or no'), ('png', 'picture (png)'),
  ('svg', 'picture (svg)'), ('html', 'page (html)'), ('txt', 'text (txt)'), ('json', 'json'), ('folder', 'folder'),
];
const _ofSql = [('table', 'table'), ('choice', 'yes or no')];

/// The types to choose from. Any other file ending that is there now stays.
List<(String type, String words)> typesFor({required bool isSql, String? now}) {
  final types = isSql ? _ofSql : _ofPrograms;
  return now == null || types.any((one) => one.$1 == now) ? types : [...types, (now, now)];
}

/// A name for data, from the name of its file.
String nameFor(String file) => file
    .split(RegExp(r'[/\\]')).last
    .replaceFirst(RegExp(r'\.[^.]*$'), '').toLowerCase()
    .replaceAll(RegExp('[^a-z0-9]+'), '_').replaceAll(RegExp(r'^[_0-9]+|_+$'), '');

/// Where the code of a new step goes. `kind` is `sql`, `python` or `program`. The core is on this
/// computer, so its folder says which system that is.
String codeFor(String name, String kind, String folder) {
  final isWindows = RegExp(r'^([a-z]:|\\\\)', caseSensitive: false).hasMatch(folder);
  final ending = switch (kind) { 'sql' => 'sql', 'python' => 'py', _ => isWindows ? 'ps1' : 'sh' };
  return 'nodes/${name.isEmpty ? 'NAME' : name}.$ending';
}

/// A new setting that somebody types, such as `days = 7`.
({String name, String value}) settingIn(String text) {
  final at = text.indexOf('=');
  return at < 0 ? (name: text.trim(), value: '') : (name: text.substring(0, at).trim(), value: text.substring(at + 1).trim());
}

/// What a step could use in an earlier run, for `Named`. Nothing if that was nothing.
String? mayWords(May may) {
  final all = [
    if (may.everything) 'everything on this computer',
    if (may.network) 'the internet',
    if (may.gpu) 'the graphics card',
    ...may.paths.map(coded),
  ];
  return all.isEmpty ? null : all.join(', ');
}

/// The first step that reads this one and has code, where one can take it out before it is deleted.
String? toOpen(Project state, List<Reader> readers) =>
    readers.where((reader) => reader.isRead && state.steps!.any((step) => step.name == reader.name && step.file != null)).firstOrNull?.name;

/// Something that somebody picks. It shows at once, and stays until the project says something else.
class Draft<T extends Object> {
  Draft(this._value);

  T _value;
  T? _picked;

  T get shown => _picked ?? _value;

  /// What the project says. If it is another one now, what was picked goes for good.
  set value(T next) {
    if (next == _value) return;
    _value = next;
    _picked = null;
  }

  void drop() => _picked = null;

  /// `send` gives whether it was done. If not, it is as before.
  Future<void> pick(T next, Future<bool> Function(T next) send) async {
    _picked = next;
    if (!await send(next) && _picked == next) _picked = null;
  }
}

/// The same for a text, which is sent when somebody is done with it.
class TextDraft extends Draft<String> {
  TextDraft(super.value, {this.canBeEmpty = false});

  final bool canBeEmpty;

  /// Whether the project did not take it.
  bool isWrong = false;

  /// The app hears of a change a moment after it was made. Until then, it is not sent again.
  ({String of, String text})? _sent;

  void type(String text) {
    _sent = null;
    _picked = text;
  }

  /// As the project says it.
  @override
  void drop() {
    super.drop();
    _sent = null;
    isWrong = false;
  }

  /// With Enter, or when one goes somewhere else.
  Future<void> commit(Future<bool> Function(String text) send) async {
    final wanted = shown.trim(), now = (of: _value, text: wanted);
    if (_sent == now) return;
    if (wanted == _value || (wanted.isEmpty && !canBeEmpty)) {
      _picked = null;
      isWrong = false;
      return;
    }
    _sent = now;
    isWrong = !await send(wanted);
  }
}
