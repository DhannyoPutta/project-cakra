// Whether two things that came as JSON say the same. The core says all of a project again after
// each change, and writing everything as text to compare it takes longer.

bool sayTheSame(Object? one, Object? other) {
  if (identical(one, other)) return true;
  if (one is Map && other is Map) {
    return one.length == other.length && one.entries.every((each) => sayTheSame(each.value, other[each.key]) && (each.value != null || other.containsKey(each.key)));
  }
  if (one is List && other is List) {
    if (one.length != other.length) return false;
    for (var i = 0; i < one.length; i++) {
      if (!sayTheSame(one[i], other[i])) return false;
    }
    return true;
  }
  return one == other;
}
