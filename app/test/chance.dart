/// Random numbers that are the same each time, so a failure can be repeated.
int Function(int below) chance(int seed) {
  var state = seed;
  return (below) {
    state = (state * 1103515245 + 12345) & 0x7fffffff;
    return (state / 0x80000000 * below).floor();
  };
}
