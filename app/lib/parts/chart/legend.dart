// Which series of a chart somebody left out with its legend. They are known by their names, because
// after a run there can be others.

import 'figure.dart';

/// Whether a legend stands above it. One series needs none, and small charts and rings have the
/// names beside them.
bool hasLegend(Chart chart) =>
    chart.finish.legend != 'none' && chart.series.length > 1 && !chart.isSplit && !chart.isBelow && !chart.marks.any((mark) => mark.is_ == 'slices' || mark.is_ == 'fit');

/// Two can have the same name.
List<String> _keysOf(Chart chart) {
  final names = [for (final one in chart.series) one.name];
  return [for (final (i, name) in names.indexed) '${names.take(i).where((other) => other == name).length} $name'];
}

/// The places of those that are left out. Never all, because an empty chart says nothing.
Set<int> hiddenIn(Chart chart, Set<String> left) {
  if (!hasLegend(chart)) return const {};
  final hidden = {for (final (i, key) in _keysOf(chart).indexed) if (left.contains(key)) i};
  return _isAll(chart, hidden) ? const {} : hidden;
}

bool _isAll(Chart chart, Set<int> hidden) => chart.marks.every((mark) => !mark.hasSeries || hidden.contains(mark.series));

/// What is left out after a press on one of them.
Set<String> turned(Chart chart, Set<String> left, int index) {
  final keys = _keysOf(chart), hidden = {...hiddenIn(chart, left)};
  if (!hidden.remove(index)) hidden.add(index);
  if (_isAll(chart, hidden)) return left;
  // Those of another run can come back.
  return {...left.where((key) => !keys.contains(key)), for (final i in hidden) keys[i]};
}
