class TabStops {
  static const _interval = 8;
  final _set = <int>{};
  final _cleared = <int>{};
  bool _isEmpty = false;

  bool _isSetAt(int column) => _set.contains(column) || !_isEmpty && column % _interval == 0 && !_cleared.contains(column);

  /// The next stop after [column], or null when there is none before [end].
  int? after(int column, int end) {
    for (int i = column + 1; i < end; i++) {
      if (_isSetAt(i)) return i;
    }
    return null;
  }

  int before(int column) {
    for (int i = column - 1; i > 0; i--) {
      if (_isSetAt(i)) return i;
    }
    return 0;
  }

  void setAt(int column) {
    _set.add(column);
    _cleared.remove(column);
  }

  void clearAt(int column) {
    _set.remove(column);
    _cleared.add(column);
  }

  void clearAll() {
    _set.clear();
    _cleared.clear();
    _isEmpty = true;
  }

  void reset() {
    clearAll();
    _isEmpty = false;
  }
}
