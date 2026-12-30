part of re_editor;

typedef IsolateRunnable<Req, Res> = Res Function(Req req);
typedef IsolateCallback<Res> = void Function(Res res);

/// Counts beside the window, one after the other. Of those that wait, only the newest counts.
class _IsolateTasker<Req, Res> {
  _IsolateTasker(this.name, this._runnable);

  final String name;
  final IsolateRunnable<Req, Res> _runnable;
  bool _isClosed = false, _isBusy = false;
  (Req, IsolateCallback<Res>)? _next;

  Future<void> run(Req req, IsolateCallback<Res> callback) async {
    _next = (req, callback);
    if (_isBusy) return;
    _isBusy = true;
    while (_next != null && !_isClosed) {
      final (Req wanted, IsolateCallback<Res> tell) = _next!;
      _next = null;
      final Res found = await compute(_runnable, wanted, debugLabel: name);
      if (!_isClosed) tell(found);
    }
    _isBusy = false;
  }

  void close() => _isClosed = true;
}
