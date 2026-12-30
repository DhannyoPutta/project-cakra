/// A circular buffer in which elements know their index in the buffer.
class IndexAwareCircularBuffer<T extends IndexedItem> {
  IndexAwareCircularBuffer(int most, this._limit) : _array = List<T?>.filled(most, null);

  final List<T?> _array;

  /// How many it keeps now. Never more than it has room for.
  int _limit;
  int get limit => _limit;
  set limit(int value) {
    _limit = value;
    if (_length > value) trimStart(_length - value);
  }

  int _length = 0;

  /// Where the first element is in [_array].
  int _startIndex = 0;

  /// How many were dropped at the start since the beginning, so that a drop does not touch the others.
  int _absoluteStartIndex = 0;

  int get length => _length;

  int get dropped => _absoluteStartIndex;

  int _slotOf(int index) => (_startIndex + index) % _array.length;

  void _put(int index, T? child) {
    final slot = _slotOf(index), old = _array[slot];
    // It can have moved on already, to another place in here.
    if (old != null && old != child && old._owner == this && old.index == index) old._owner = null;
    _array[slot] = child;
    if (child == null) return;
    child._owner = this;
    child._absoluteIndex = _absoluteStartIndex + index;
  }

  T operator [](int index) {
    RangeError.checkValueInInterval(index, 0, _length - 1, 'index');
    return _array[_slotOf(index)]!;
  }

  void operator []=(int index, T value) {
    RangeError.checkValueInInterval(index, 0, _length - 1, 'index');
    _put(index, value);
  }

  void forEach(void Function(T item) callback) {
    for (int i = 0; i < _length; i++) {
      callback(this[i]);
    }
  }

  void clear() => trimStart(_length);

  /// Adds one at the end. The first one goes when the list is full.
  void push(T value) {
    if (_length >= _limit) trimStart(1);
    _length++;
    _put(_length - 1, value);
  }

  T pop() {
    final last = this[_length - 1];
    _put(_length - 1, null);
    _length--;
    return last;
  }

  /// Puts one in before [index]. The first one goes when the list is full.
  void insert(int index, T item) {
    RangeError.checkValueInInterval(index, 0, _length, 'index');
    if (_length >= _limit) {
      if (index == 0) return;
      trimStart(1);
      index--;
    }
    _length++;
    for (int i = _length - 1; i > index; i--) {
      _put(i, _array[_slotOf(i - 1)]);
    }
    _put(index, item);
  }

  /// Drops the first [count].
  void trimStart(int count) {
    for (int i = 0; i < count; i++) {
      _put(0, null);
      _startIndex = (_startIndex + 1) % _array.length;
      _absoluteStartIndex++;
      _length--;
    }
  }

  void replaceWith(List<T> all) {
    clear();
    all.forEach(push);
  }
}

mixin IndexedItem {
  IndexAwareCircularBuffer? _owner;
  int _absoluteIndex = 0;

  /// Its place in the buffer, while it is [attached].
  int get index => _absoluteIndex - _owner!._absoluteStartIndex;

  bool get attached => _owner != null;
}
