// The projects that are open, as the core says it (`crates/cli/src/board/tabs.rs`). Knows nothing
// of widgets.

import 'dart:async';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../look/wear.dart';
import '../panel/areas.dart' show Arrangement;
import '../state.dart';

extension type ProjectTab(Json json) {
  int get at => json['at'];

  /// Nothing until it could be read.
  String? get name => json['name'];
  String get folder => json['folder'];

  /// What goes on in it, if somebody should know: `running`, `asks`, `failed` or `mistakes`.
  String? get is_ => json['is'];

  /// How many the project has.
  int get mistakes => json['mistakes'];

  /// One that cannot be read is called by its folder.
  String get title => titleOf(Project(json));
}

/// `at` is the project that somebody opened last, here or in a terminal, and `times` how often that
/// happened.
typedef Wanted = ({int at, int times});

/// Nothing runs any more, because the core has ended.
TabsRow withoutRuns(TabsRow row) => TabsRow({
  ...row.json, 'tabs': [for (final tab in row.tabs) tab.is_ == 'running' ? {...tab.json, 'is': null} : tab.json], 'running': const <Json>[],
});

extension type TabsRow(Json json) {
  List<ProjectTab> get tabs => listOf(json['tabs'], ProjectTab.new);
  /// The projects in which something runs that stops with the core, also if their tab is closed.
  List<String> get running => [for (final one in json['running'] as List? ?? const []) titleOf(Project(one))];
  Wanted get wanted => (at: json['wanted']['at'] as int, times: json['wanted']['times'] as int);

  /// How the user left the areas.
  Arrangement get arrangement => Arrangement(json['arrangement']);

  /// Whether the board was started with terminals.
  bool get hasTerminal => json['has_terminal'];
}

/// What goes on in a project. The tone is a meaning that has a colour.
({String word, String tone})? markOf(ProjectTab tab) => switch (tab.is_) {
  'running' => (word: 'running', tone: 'medium'),
  'asks' => (word: 'asks you', tone: 'note'),
  'failed' => (word: 'failed', tone: 'extreme'),
  'mistakes' => (word: count(tab.mistakes, 'mistake'), tone: 'extreme'),
  _ => null,
};

/// What tells the tabs with the same title apart, by their number: the end of the folder, as short
/// as it can be. The others need nothing.
Map<int, String> endsOf(List<ProjectTab> tabs) {
  final ends = <int, String>{};
  // Titles that only have other spaces look the same.
  String seen(ProjectTab tab) => tab.title.trim().replaceAll(RegExp(r'\s+'), ' ');
  for (final tab in tabs) {
    final others = [for (final other in tabs) if (other.at != tab.at && seen(other) == seen(tab)) other];
    if (others.isEmpty) continue;
    final parts = tab.folder.split(RegExp(r'[/\\]')).length;
    var many = 1;
    while (many < parts && others.any((other) => _lastOf(other.folder, many) == _lastOf(tab.folder, many))) {
      many++;
    }
    ends[tab.at] = _lastOf(tab.folder, many);
  }
  return ends;
}

/// The last parts of a path, as they are written there.
String _lastOf(String folder, int many) {
  final cuts = [for (final found in RegExp(r'[/\\]').allMatches(folder)) found.start];
  return many > cuts.length ? folder : folder.substring(cuts[cuts.length - many] + 1);
}

/// What the × of a tab does, for somebody who cannot see which tab it is on.
String closeWords(ProjectTab tab, Map<int, String> ends) => ['Close', tab.title, ?ends[tab.at]].join(' ');

/// How the app looks, for all projects. Each choice shows at once, and the core keeps it.
class Wearing extends Teller {
  Wearing(this._door, Looks first, {required this.say}) : _now = first, _kept = first;

  final Door _door;
  final Say say;
  Looks _now, _kept;
  Timer? _timer;

  /// A picker gives many colours on the way to the one that somebody wants.
  static const _pause = Duration(milliseconds: 300);

  Looks get looks => _now;
  set looks(Looks next) {
    _now = next;
    _timer?.cancel();
    _timer = Timer(_pause, _keep);
    tell();
  }

  /// Behind the cards in the theme that shows.
  void canvas(String side, String canvas) => looks = _now.copy(canvas: {side: canvas});

  /// Does not wait for the pause, because the app closes.
  void keepNow() {
    _timer?.cancel();
    _keep();
  }

  void _keep() {
    final changed = _now.since(_kept);
    _kept = _now;
    if (changed.isEmpty) return;
    unawaited(keepLooks(_door, changed).then<void>((_) {}, onError: (Object error) => isGone ? null : say(wordsOf(error))));
  }

  @override
  void dispose() {
    keepNow();
    super.dispose();
  }
}
