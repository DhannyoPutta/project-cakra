// The files that a result is made of, and what the core knows about each of them.

import 'dart:async';

import '../state.dart' show listOf;
import 'door.dart';
import 'server.dart';

/// All files of a result, in the order of their names.
class Things {
  Things(Json said)
    : names = (said['names'] as List).cast(), bytes = (said['bytes'] as List).cast(), leftOut = said['left_out'], isAlone = said['is_alone'];

  /// With their folders, written with `/`.
  final List<String> names;
  final List<int> bytes;

  /// How many are hidden or links.
  final int leftOut;

  /// The result is one file and no folder. Nobody asks for it with a name.
  final bool isAlone;
}

/// What a file is.
extension type About(Json json) {
  String get kind => json['kind'];

  /// As in "it is …".
  String get words => json['words'];

  /// How one moves through it: `picture`, `strip`, `letters`, `lines`, `tree`, `plane`, `space` or `bytes`.
  String get shape => json['shape'];
  String get why => json['why'];
  int get bytes => json['bytes'];

  /// As what else it can be read.
  List<({String kind, String words})> get can => [for (final one in listOf(json['can'], (Json one) => one)) (kind: one['kind'], words: one['words'])];

  /// What its format says first.
  Json get more => json['about'];
}

/// A table with a row for each file, such as the labels of pictures.
extension type Telling(Json json) {
  String get step => json['step'];
  String? get result => json['result'];

  /// The column with the names of the files.
  String get file => json['file'];
  List<({String name, bool isNumber})> get columns => [for (final one in listOf(json['columns'], (Json one) => one)) (name: one['name'], isNumber: one['is_number'])];
}

/// A folder with the files that a table names.
extension type Named(Json json) {
  String get step => json['step'];
  String? get result => json['result'];
}

/// A file of another step that can belong to this one, such as the genes for a genome.
extension type Beside(Json json) {
  ThingOf get thing => (step: json['step'], result: json['result'], name: json['name'], readAs: null);
  int get bytes => json['bytes'];
}

/// One file of a result.
typedef ThingOf = ({String step, String? result, String? name, String? readAs});

extension Looking on Server {
  String _of(String step, String part) => '/steps/${Uri.encodeComponent(step)}/$part';

  Future<Things> things(String step, String? result, {Signal? signal}) async =>
      Things(await get(_of(step, 'things'), about: {'result': result, 'past': past}, signal: signal));

  Future<About> aboutThing(ThingOf thing, {Signal? signal}) async =>
      About(await get(_of(thing.step, 'thing'), about: {'result': thing.result, 'name': thing.name, 'read_as': thing.readAs, 'past': past}, signal: signal));

  /// A part of it. Gives `{asks}` if that means to read a lot and nobody said `knows` yet.
  Future<Json> partOf(ThingOf thing, Json ask, {bool knows = false, Signal? signal}) async => await post(
    _of(thing.step, 'thing'),
    {'result': ?thing.result, 'name': ?thing.name, 'read_as': ?thing.readAs, 'past': ?past, 'knows': knows, 'ask': ask}, signal: signal,
  );

  /// Which tables say something about the files.
  Future<List<Telling>> tellersOf(String step, String? result, {Signal? signal}) async =>
      [for (final one in await get(_of(step, 'told'), about: {'result': result, 'past': past}, signal: signal) as List) Telling(one)];

  /// Which folders have the files that a column of this table names.
  Future<List<Named>> namedBy(String step, String? result, {Signal? signal}) async =>
      [for (final one in await get(_of(step, 'named'), about: {'result': result, 'past': past}, signal: signal) as List) Named(one)];

  /// The files of other steps that one moves through like this one, the nearest steps first.
  Future<List<Beside>> besideOf(ThingOf thing, {Signal? signal}) async => [
    for (final one in await get(_of(thing.step, 'beside'), about: {'result': thing.result, 'name': thing.name, 'past': past}, signal: signal) as List) Beside(one),
  ];

  /// What one of them says, or `{asks}`.
  Future<Json> told(String step, String? result, Telling from, List<String> columns, {bool knows = false, Signal? signal}) async => await post(
    _of(step, 'told'),
    {'result': ?result, 'past': ?past, 'from': {'step': from.step, 'result': ?from.result}, 'file': from.file, 'columns': columns, 'knows': knows}, signal: signal,
  );

  /// What all columns of a table are like, or `{asks}`.
  Future<Json> spreadOf(String step, String result, {bool knows = false, Signal? signal}) async =>
      await post(_of(step, 'spread'), {'result': result, 'past': ?past, 'knows': knows}, signal: signal);
}
