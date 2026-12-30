// Which project a part of the app belongs to. Several are open at the same time, so each part
// asks the core through this and never names one itself.

import 'package:flutter/widgets.dart';

import 'door.dart';
import 'server.dart';

class Here extends InheritedWidget {
  const Here({super.key, required this.server, required super.child});
  final Server server;

  static Server of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<Here>()!.server;

  @override
  bool updateShouldNotify(Here old) => old.server.at != server.at || old.server.past != server.past;
}

/// Gets something from the core for a part of the app, and drops it if the part goes away or needs
/// something newer in the meantime. `what` says what is loaded: if it changes, it is loaded again,
/// and the old stays until then.
class Load<T> extends StatefulWidget {
  const Load({super.key, required this.what, required this.load, required this.builder});

  final Object what;
  final Future<T> Function(Server server, Signal signal) load;
  final Widget Function(BuildContext context, T? value, String? problem) builder;

  @override
  State<Load<T>> createState() => _LoadState<T>();
}

class _LoadState<T> extends State<Load<T>> {
  Signal _signal = Signal();
  Server? _server;
  T? _value;
  String? _problem;

  void _keep(T? value, String? problem) => setState(() {
    _value = value;
    _problem = problem;
  });

  Future<void> _load() async {
    _signal.abort();
    final signal = _signal = Signal();
    try {
      final value = await widget.load(_server!, signal);
      if (!signal.isOver) _keep(value, null);
    } on Object catch (error) {
      if (!signal.isOver) _keep(null, wordsOf(error));
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final server = Here.of(context);
    if (server.at == _server?.at && server.past == _server?.past) return;
    _server = server;
    _load();
  }

  @override
  void didUpdateWidget(Load<T> old) {
    super.didUpdateWidget(old);
    if (old.what != widget.what) _load();
  }

  @override
  void dispose() {
    _signal.abort();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.builder(context, _value, _problem);
}
