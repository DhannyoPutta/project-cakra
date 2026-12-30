// What somebody can do with the views of a project, and the card that they are working on. It
// is here and not in the tab, so that nothing is lost when another tab is opened.

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import 'views.dart';

/// A card that is not in the file yet, or that will be another one.
typedef Draft = ({String view, int? at, Shows before, Shows shows});

class Viewing extends Teller {
  Viewing(this._server, this._views, {required this.say}) : _picked = _views.firstOrNull?.name;

  final Server _server;
  final Say say;
  List<View> _views;
  String? _picked;
  Draft? _draft;

  List<View> get views => _views;

  /// What the core says now.
  set views(List<View> next) {
    _views = next;
    // Another file that comes before it later does not take its place.
    _picked ??= next.firstOrNull?.name;
    tell();
  }

  /// The one that is open.
  View? get shown => _views.where((view) => view.name == _picked).firstOrNull ?? _views.firstOrNull;

  /// Of the view that is open.
  Draft? get draft => _draft?.view == shown?.name ? _draft : null;

  void pick(String view) {
    _picked = view;
    tell();
  }

  /// Gives why nothing is different, or nothing if it is done.
  Future<String?> _send(Json change) async {
    if (isSending) return 'Something else is still on its way.';
    String? why;
    await act(() async => _picked = (await _server.post('/views', change) as Json)['view'], (said) => why = said);
    return why;
  }

  Future<void> _tell(Json change) async {
    final why = await _send(change);
    if (why != null && !isGone) say(why);
  }

  Future<String?> addView(String title) => _send({'do': 'add_view', 'title': title});
  Future<void> deleteView(View view) => _tell({'do': 'delete_view', 'view': view.name, 'version': view.version});
  Future<void> deleteCard(View view, int at) => _tell({'do': 'delete_card', 'view': view.name, 'version': view.version, 'at': at});

  /// Begins to work on the card at this place, or on a new one.
  void begin(View view, int? at) {
    final before = at == null ? nothingShown : showsOf(view.cards[at]);
    _picked = view.name;
    _draft = (view: view.name, at: at, before: before, shows: before);
    tell();
  }

  /// `how` gets what is there then, because the columns of a table can come later.
  void write(Shows Function(Shows shows) how) {
    final draft = _draft;
    if (draft == null) return;
    _draft = (view: draft.view, at: draft.at, before: draft.before, shows: how(draft.shows));
    tell();
  }

  void drop() {
    _draft = null;
    tell();
  }

  /// Gives why it is not saved, or nothing.
  Future<String?> save(View view) async {
    final draft = _draft;
    if (draft == null) return null;
    final shows = finished(draft.shows), at = draft.at == null ? null : placeOfCard(view.cards, draft.at!, draft.before);
    if (draft.at != null && at == null) return 'This card changed in the file in the meantime. Press Cancel to see what it is now.';
    final why = await _send(at == null
        ? {'do': 'add_card', 'view': view.name, 'shows': shows}
        : {'do': 'set_card', 'view': view.name, 'version': view.version, 'at': at, 'shows': shows});
    if (why == null) drop();
    return why;
  }
}
