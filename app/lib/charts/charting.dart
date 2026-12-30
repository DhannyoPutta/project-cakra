// What somebody can do with the charts of the canvas, and the one that they are working on. None
// of it runs a step.

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../views/making.dart';
import '../views/views.dart';
import 'charts.dart';

/// A chart that will be another one, or one that is not in a file yet and asks for something.
/// `place` is where it will stand (`canvas/layout.dart`).
typedef ChartDraft = ({String? chart, Shows before, Shows shows, Json? place});

/// The name of the card, or why nothing is different.
typedef Sent = ({String? id, String? why});

class Charting extends Teller {
  Charting(this._server, this._charts, {required this.say, required this.onGone}) {
    // The app says by itself that the core does not answer.
    fetchParts(_server.door).then((parts) {
      _parts = [for (final part in parts) PartKind(part)];
      tell();
    }, onError: (_) {});
  }

  final Server _server;
  final Say say;

  /// Hears of a chart that was deleted, with the number that takes it back.
  final void Function(View chart, int id) onGone;
  List<View> _charts;
  List<PartKind> _parts = const [];
  ChartDraft? _draft;

  /// What there is to choose from. Nothing until the core said it.
  List<PartKind> get parts => _parts;
  ChartDraft? get draft => _draft;
  List<View> get charts => _charts;

  /// What the core says now.
  set charts(List<View> next) {
    _charts = next;
    tell();
  }

  /// `version` of a chart is the one that somebody saw.
  Future<({Sent sent, int? undo})> _send(Json change, [Json? place]) async {
    if (isSending) return (sent: (id: null, why: 'Something else is still on its way.'), undo: null);
    String? id, why;
    int? undo;
    await act(() async {
      final done = await _server.post('/charts', {'change': change, 'place': place}) as Json;
      id = idOf(done['chart']);
      undo = done['undo'];
    }, (said) => why = said);
    return (sent: (id: id, why: why), undo: undo);
  }

  Future<Sent> add(Shows shows, Json? place) async => (await _send({'do': 'add', 'shows': shows}, place)).sent;

  Future<void> delete(View chart) async {
    final (:sent, :undo) = await _send({'do': 'delete', 'chart': chart.name, 'version': chart.version});
    if (isGone) return;
    if (sent.why != null) say(sent.why!);
    if (undo != null) onGone(chart, undo);
  }

  void change(View chart) {
    final card = cardIn(chart).card;
    if (card == null) return;
    final before = showsOf(card);
    _keep((chart: chart.name, before: before, shows: before, place: null));
  }

  /// One that needs something before it can be drawn. `fields` is what is known of it.
  void begin(Json fields, Json? place) => _keep((chart: null, before: nothingShown, shows: nothingShown.changed(fields), place: place));

  /// `how` gets what is there then, because the columns of a table can come later.
  void write(Shows Function(Shows shows) how) {
    final draft = _draft;
    if (draft != null) _keep((chart: draft.chart, before: draft.before, shows: how(draft.shows), place: draft.place));
  }

  void drop() => _keep(null);

  void _keep(ChartDraft? draft) {
    _draft = draft;
    tell();
  }

  Future<Sent> save() async {
    final (:chart, :before, :shows, :place) = _draft!;
    final now = _charts.where((view) => view.name == chart).firstOrNull, card = now == null ? null : cardIn(now).card;
    if (chart != null && (card == null || !isSameCard(card, before))) {
      return (id: null, why: 'This chart changed in the file in the meantime. Press Cancel to see what it is now.');
    }
    final (:sent, undo: _) = await _send(
      now == null ? {'do': 'add', 'shows': finished(shows)} : {'do': 'set', 'chart': now.name, 'version': now.version, 'shows': finished(shows)},
      place,
    );
    if (sent.why == null) drop();
    return sent;
  }
}
