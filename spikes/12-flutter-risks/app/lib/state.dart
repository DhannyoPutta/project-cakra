// What the server says about the project, and how it becomes cards and wires: a smaller copy of
// `crates/cli/page/src/state.ts`.

import 'dart:ui';

import 'cards.dart';

String count(num many, String what) => '${separated('$many')} $what${many == 1 ? '' : 's'}';
String separated(String number) => number.replaceFirstMapped(RegExp(r'^-?\d{5,}'), (whole) => whole[0]!.replaceAll(RegExp(r'\B(?=(\d{3})+$)'), ','));

String _shapeOf(Map<String, Map> steps, String from, String? result) {
  final found = (steps[from]?['results'] as List?)?.cast<Map>().where((one) => one['name'] == result).firstOrNull;
  if (found?['shows'] == 'rows') return 'table';
  return found?['type'] == 'value' || found?['type'] == 'choice' ? 'value' : 'file';
}

List<Card> cardsOf(Map state, Map<String, Image> pictures) {
  final steps = {for (final Map step in state['steps'] ?? []) step['name'] as String: step};
  final heaviest = state['overall']?['heaviest']?['step'];
  return [for (final step in steps.values) _cardOf(step, steps, heaviest, pictures)];
}

Card _cardOf(Map step, Map<String, Map> steps, String? heaviest, Map<String, Image> pictures) {
  final results = (step['results'] as List).cast<Map>();
  final knobs = (step['setup']['knobs'] as List).cast<Map>();
  final weight = step['weight'] as Map?;
  final isData = step['kind'] == 'data';
  final word = weight == null ? 'Unknown' : '${weight['words'][0].toUpperCase()}${weight['words'].substring(1)}';
  final hasPicture = results.any((result) => result['shows'] == 'picture');
  final looks = (step['looks'] as List).cast<Map>();
  final value = results.length != 1 || hasPicture ? null : looks.firstOrNull?['value'] ?? (results[0]['type'] == 'value' ? '' : null);
  final (mark, tone, text) = _footOf(step, results);
  return Card(
    name: step['name'], kind: isData ? step['file'] ?? 'data' : step['kind'],
    grade: isData ? null : step['mistake'] != null ? 'Mistake' : step['name'] == heaviest ? '▲ $word' : word,
    tone: step['mistake'] != null ? 'extreme' : weight?['grade'] ?? 'note',
    growth: step['growth'], work: weight?['work'], isGuess: weight?['by'] == 'guess',
    inputs: [for (final Map input in {for (final Map one in step['inputs']) one['name']: one}.values) Port(input['name'], _shapeOf(steps, input['from'], input['result']))],
    results: [for (final result in results) Port(result['name'], _shapeOf(steps, step['name'], result['name']))],
    settings: knobs.length, changed: knobs.where((knob) => knob['is_set'] == true).length,
    value: value, hasPicture: hasPicture, picture: pictures[step['name']], isOld: step['old'] != null,
    mark: mark, footTone: tone, foot: text, seconds: step['standing']['is'] == 'running' ? (step['standing']['seconds'] as num? ?? 0).toDouble() : null,
  );
}

(String, String?, String) _footOf(Map step, List<Map> results) {
  final standing = step['standing'] as Map;
  final String word = standing['word'], more = standing['more'];
  if (step['mistake'] != null) return ('', 'extreme', step['mistake']['short']);
  if (standing['brief'] != null) return ('', null, standing['brief']);
  return switch (standing['is']) {
    'data' => ('', null, step['rows'] == null ? 'data' : count(step['rows'], 'row')),
    'asks_first' => ('', null, 'not run yet'),
    'would_run' => ('', null, more == 'has not run yet' ? 'not run yet' : more == '' ? word : more),
    'waiting' => ('', null, more == '' ? 'next' : 'needs $more'),
    'up_to_date' => ('✓', 'light', step['rows'] != null ? count(step['rows'], 'row') : results.any((one) => one['shows'] == 'picture') ? 'picture' : results.length == 1 ? results[0]['type'] : word),
    'running' => ('', 'medium', word == 'getting Python packages' ? 'packages' : word),
    'failed' || 'cannot_run' => ('✗', 'extreme', word == 'would run' ? more : word),
    'skipped' || 'stopped' || 'not_run' => ('', 'note', word),
    _ => ('', null, more == '' ? word : more),
  };
}

List<Wire> wiresOf(Map state) => [for (final Map<String, dynamic> wire in state['wires'] ?? []) Wire.of(wire)];
