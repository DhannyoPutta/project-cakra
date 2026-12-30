// What somebody does with the proposals of agents: which one shows, which of its steps are ticked,
// and the answer. It is here and not in the tab, so that nothing is lost when another tab is
// opened.

import 'dart:convert';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../names.dart';
import '../state.dart' show listOf;
import 'proposals.dart';

/// The longest reason, as in `crates/engine/src/proposal/refusal.rs`.
const longestReason = 500;

/// What was answered last, and what there is to say about it.
sealed class Done {
  const Done(this.name, this.earlier);
  final String name;
  final List<Earlier> earlier;
}

class TakenDone extends Done {
  TakenDone(String name, this.taken) : super(name, taken.earlier);
  final Taken taken;
}

class RefusedDone extends Done {
  const RefusedDone(super.name, super.earlier);
}

String _pathOf(String name) => '/proposals/${Uri.encodeComponent(name)}';

class Proposing extends Teller {
  Proposing(this._server, this._proposals, {required this.say, required this.save});

  final Server _server;
  final Say say;

  /// Saves what was typed, and gives why that is not possible.
  final Future<String?> Function() save;
  Proposals _proposals;

  // The one that somebody reads. A newer one never takes its place, and if the agent changes it,
  // it is read once more before anybody answers it.
  ({String name, String id})? _read;
  // Those that were left out stay out, also if the agent changes the rest.
  ({String of, List<String> steps}) _out = (of: '', steps: const []);
  ({String of, String why})? _refusal;
  Done? _done;

  /// All of them as they are now.
  Proposals get proposals => _proposals;
  set proposals(Proposals next) {
    _proposals = next;
    tell();
  }

  List<Waiting> get all => _proposals.all;
  Waiting? get shown => all.where((one) => one.name == _read?.name).firstOrNull ?? all.firstOrNull;

  void pick(String name) {
    final one = all.where((other) => other.name == name).firstOrNull;
    if (one != null) look(one);
  }

  /// From now on, this is the one that somebody reads. To be said when it is there to read.
  void look(Waiting one) {
    if (_read == (name: one.name, id: one.id)) return;
    _read = (name: one.name, id: one.id);
    tell();
  }

  /// Whether the agent changed it since somebody began to read it.
  bool get isOther {
    final shown = this.shown;
    return shown != null && _read?.name == shown.name && _read!.id != shown.id;
  }

  List<String> get _off => _out.of == shown?.name ? _out.steps : const [];

  /// The steps to look at. Nothing if it is all of them.
  List<String>? get wanted {
    final shown = this.shown, off = _off;
    return shown == null || off.isEmpty ? null : [for (final name in shown.steps) if (!off.contains(name)) name];
  }

  /// Says what `fetch` asks for. What was read for something else must not be answered.
  String get what => jsonEncode([shown?.id, wanted]);

  /// What taking the wanted steps would do.
  Future<Proposed> fetch(Signal signal) async {
    final wanted = this.wanted;
    return Proposed(await _server.get(_pathOf(shown!.name), about: {'take': ?wanted?.join(',')}, signal: signal) as Json);
  }

  void tick(String of, String step) {
    _out = (of: of, steps: ticked(_off, step));
    tell();
  }

  /// The reason that somebody types. Nothing if nobody is about to refuse it.
  String? get why => _refusal != null && _refusal!.of == shown?.name ? _refusal!.why : null;
  void setWhy(String of, String? why) {
    _refusal = why == null ? null : (of: of, why: why);
    tell();
  }

  void _forgetChoice() {
    _out = (of: '', steps: const []);
    _refusal = null;
  }

  /// `what` is what was asked for when it was read. If the agent changed it or somebody ticked
  /// something else since, this does nothing.
  Future<void> take(About about, String what) => act(() async {
    if (isOther || what != this.what) return;
    // What somebody just typed can be in the way of it, and has to be in the version from before.
    final why = await save();
    if (why != null) return say(why);
    final taken = Taken(await _server.post('${_pathOf(about.name)}/take', {'steps': about.picked, 'id': about.id}) as Json);
    _done = TakenDone(about.name, taken);
    // What is left is another choice.
    _forgetChoice();
  }, say);

  /// The same for this.
  Future<void> refuse(Proposed one, String what, String why) => act(() async {
    if (isOther || what != this.what) return;
    final said = await _server.post('${_pathOf(one.name)}/refuse', {'id': one.proposal, 'why': why}) as Json;
    final earlier = listOf(said['earlier'], Earlier.new);
    _forgetChoice();
    _done = earlier.isEmpty ? null : RefusedDone(one.name, earlier);
    final reads = why.trim().isEmpty ? 'hears that' : 'reads your reason';
    if (!isGone) say('${coded(one.name)} is refused. Your agent $reads when it looks again.');
  }, say);

  /// The last answer, until somebody closes it.
  Done? get done => _done;
  void forget() {
    _done = null;
    tell();
  }
}
