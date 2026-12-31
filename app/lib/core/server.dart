// What can be asked about the project of one tab. Whoever asks wraps the answer in its own types.

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import '../state.dart';
import 'door.dart';

String _name(String name) => Uri.encodeComponent(name);

class Server {
  Server(this.door, this.at, {this.past, this.ears});

  final Door door;

  /// The number of the tab.
  final int at;

  /// The number of an earlier run. Only the results and the code of its steps can be asked for there.
  final int? past;

  /// Hears the shells of the projects that show (`terminal/ears.dart`).
  final Stream<Json> Function(int at, Json? spot, Signal signal)? ears;

  String get _start => '/api/at/$at';
  String _of(String step, String part, [Json about = const {}]) => '$_start/steps/${_name(step)}/$part${queryOf({...about, 'past': past})}';

  /// Asks for something to be done.
  Future<dynamic> post(String path, Object body, {Signal? signal}) => door.post(_start + path, body, signal: signal);

  /// Asks for something about the project.
  Future<dynamic> get(String path, {Json about = const {}, Signal? signal}) => door.get('$_start$path${queryOf(about)}', signal: signal);

  /// The same for the project as it was in an earlier run.
  Server asOf(int run) => Server(door, at, past: run, ears: ears);

  /// One part of a step: `rows`, `drawn`, `text`, `style`, `code`, `story`, `section`, `log` or `why`.
  Future<Json> read(String step, String part, {Json about = const {}, Signal? signal}) async => await door.get(_of(step, part, about), signal: signal);

  /// The rows of a table in another order, or only some of them: `result`, `knows`, `from`, `most` and `sift`.
  Future<Json> sifted(String step, Json about, {Signal? signal}) async => await door.post('$_start/steps/${_name(step)}/rows', {...about, 'past': ?past}, signal: signal);

  /// The start of a table as text, to paste it elsewhere: `result`, `knows` and `sift`. Gives `{text, rows, has_more}` or `{asks}`.
  Future<Json> copyTable(String step, Json about, {Signal? signal}) async => await door.post('$_start/steps/${_name(step)}/copy', {...about, 'past': ?past}, signal: signal);

  /// All rows of it as CSV, or what it asks before.
  Future<({Json? asks, Stream<List<int>>? file})> saveTable(String step, Json about, {Signal? signal}) async {
    final coming = await door.fetch('$_start/steps/${_name(step)}/csv', body: {...about, 'past': ?past}, signal: signal);
    if (!coming.isJson) return (asks: null, file: coming.bytes);
    return (asks: (jsonDecode(await utf8.decodeStream(coming.bytes)) as Json)['asks'] as Json, file: null);
  }

  /// A result as a file, piece by piece.
  Future<Stream<List<int>>> openFile(String step, String? result, {Signal? signal}) async =>
      (await door.fetch(_of(step, 'file', {'result': result}), signal: signal)).bytes;

  /// Which values a column has.
  Future<Json> values(String step, Json about, {Signal? signal}) async => await door.post('$_start/steps/${_name(step)}/values', {...about, 'past': ?past}, signal: signal);

  /// What a ready-made part of a card shows.
  Future<Json> figure(Object show, {Signal? signal}) async => await door.post('$_start/figure', {'show': show, 'past': ?past}, signal: signal);

  /// What else the row of one of its points has.
  Future<List<Json>> rowOf(Object show, Object at, {Signal? signal}) async =>
      (await door.post('$_start/figure/row', {'show': show, 'at': at, 'past': ?past}, signal: signal) as List).cast();

  /// Gives `{version, now}`. Nothing was written if there is something else in the file `now`.
  Future<Json> saveCode(String step, {required String text, required String before, String? other}) async =>
      await post('/steps/${_name(step)}/code', {'text': text, 'before': before, 'other': other});

  Future<Json> saveStory(String step, {required String text, required String before, String? other}) async =>
      await post('/steps/${_name(step)}/story', {'text': text, 'before': before, 'other': other});

  /// What is on the cards with these texts.
  Future<List<Json>> readCards(List<String> texts, {Signal? signal}) async =>
      ((await door.post('$_start/stories/cards', {'texts': texts, 'past': past}, signal: signal) as Json)['cards'] as List).cast();

  /// The text of a card that shows something else then.
  Future<String> writeCard(String text, Json shows) async => (await post('/stories/card', {'text': text, 'shows': shows}) as Json)['text'];

  /// Saves a picture for the story of a step, and gives where it is.
  Future<String> savePicture(String step, Uint8List picture) async =>
      (await door.post('$_start/steps/${_name(step)}/story/pictures', picture, type: 'application/octet-stream') as Json)['path'];

  /// One that is in `stories/pictures/`.
  Future<Uint8List> fetchPicture(String name, {Signal? signal}) => door.bytes('$_start/stories/pictures/${_name(name)}', signal: signal);

  /// Gives the number with which it can be taken back, if it was a delete.
  Future<int?> change(Json change, Json? place) async => (await post('/change', {'change': change, 'place': place}) as Json)['undo'];

  /// Brings back what the last delete took away.
  Future<void> undo(int id) async => await post('/undo', {'id': id});

  /// The files of the project that can be data.
  Future<List<String>> dataFiles() async => (await get('/data') as List).cast();

  /// A result as a file. It needs no name if there is only one.
  Future<Uint8List> fetchFile(String step, String? result, {Signal? signal}) => door.bytes(_of(step, 'file', {'result': result}), signal: signal);

  /// An image of a folder, or a result that is one and needs no name.
  Future<Uint8List> fetchImage(String step, String? result, String? name, {Signal? signal}) =>
      door.bytes(_of(step, 'image', {'result': result, 'name': name}), signal: signal);

  /// Some rows of the table that a try gave last.
  Future<Json> readTried(int id, {required int from, required int most, Signal? signal}) async =>
      await get('/tries/$id/rows', about: {'from': from, 'most': most}, signal: signal);

  /// A picture of it, counted from 1.
  Future<Uint8List> fetchTried(int id, int number, {Signal? signal}) => door.bytes('$_start/tries/$id/picture?number=$number', signal: signal);

  /// Starts the shell of the project, or goes on with the one that is there.
  Future<int> openShell({required int columns, required int rows}) async => (await post('/terminal', {'columns': columns, 'rows': rows}) as Json)['shell'];
}

/// Remembers where the areas are, for all projects.
Future<void> keepArrangement(Door door, Json arrangement) => door.post('/api/areas', arrangement);

/// Remembers what changed of how the app looks, for all projects.
Future<void> keepLooks(Door door, Map<String, Object> changed) => door.post('/api/look', changed);

/// How the app looks. The core has the last word, because the web page can change it too.
Future<Json> fetchLooks(Door door) async => await door.get('/api/look');

/// The projects that were open before, each with `id`, `name` and `folder`. Only the core knows which folder `id` stands for.
Future<List<Json>> fetchKnown(Door door) async => (await door.get('/api/known') as List).cast();

/// Every part that can be on a card, the same for all projects.
Future<List<Json>> fetchParts(Door door) async => (await door.get('/api/parts') as List).cast();
Future<int> openKnown(Door door, String id) async => (await door.post('/api/open', {'id': id}) as Json)['at'];
Future<void> closeTab(Door door, int at) => door.post('/api/close', {'at': at});

/// What changed, and of which project. `RunNews` is only what changes while a run goes on.
sealed class News {}

class RowNews extends News {
  RowNews(this.row);
  final Json row;
}

class StateNews extends News {
  StateNews(this.at, this.state);
  final int at;
  final Project state;
}

class RunNews extends News {
  RunNews(this.at, this.run);
  final int at;
  final RunNow run;
}

class LostNews extends News {
  LostNews(this.why);
  final String why;
}

/// Tells about every change until the signal, and keeps trying if the core is gone. All about the
/// one or two projects that show, and of the others only what the row of tabs shows.
Stream<News> follow(Door door, List<int> shown, Signal signal, {Duration again = const Duration(seconds: 1)}) async* {
  final at = shown.firstOrNull, beside = shown.length > 1 ? shown[1] : null;
  while (!signal.isOver) {
    try {
      await for (final (:name, :data) in door.events('/api/changes${queryOf({'at': at, 'beside': beside})}', signal: signal)) {
        final said = jsonDecode(data);
        yield switch (name) {
          'state' => StateNews(at!, Project(said)),
          'run' => RunNews(at!, RunNow(said)),
          'state beside' => StateNews(beside!, Project(said)),
          'run beside' => RunNews(beside!, RunNow(said)),
          _ => RowNews(said),
        };
      }
      throw const Refusal('trouble', 'Cakrawala does not answer. It may have ended; then start it again');
    } on Object catch (error) {
      if (signal.isOver) return;
      final words = wordsOf(error);
      yield LostNews(words.endsWith('.') ? words : '$words.');
      // Another try gives the same answer.
      if (error case Refusal(error: 'no_key' || 'stranger')) return;
    }
    await Future.any([Future<void>.delayed(again), signal.over]);
  }
}
