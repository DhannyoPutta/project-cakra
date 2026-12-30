// Names in the sentences of the app. What a sentence has in `these` is a name, and `Named`
// shows it as one.

/// Stands for a backtick in a name, which would end the name too early. The core uses the
/// same one (`crates/cli/src/board/compared.rs`).
const _tick = '\u{E000}';

String coded(String name) => '`${name.replaceAll('`', _tick)}`';
String uncoded(String part) => part.replaceAll(_tick, '`');

/// What `cakrawala check` says about the project file, in the words of the board. That one
/// calls a step a node, because the file does.
String onBoard(String message) {
  final parts = message.split('`');
  final said = [
    for (final (i, part) in parts.indexed) i.isOdd ? part : part.replaceAllMapped(RegExp(r'\bnode(s?)\b'), (found) => 'step${found[1]}'),
  ].join('`');
  return said.replaceFirstMapped(RegExp('^[a-z]'), (letter) => letter[0]!.toUpperCase());
}

/// Such as `a`, `b` and `c`.
String listed(Iterable<String> names) {
  final all = [for (final name in names) coded(name)];
  return all.length < 2 ? all.join() : '${all.take(all.length - 1).join(', ')} and ${all.last}';
}
