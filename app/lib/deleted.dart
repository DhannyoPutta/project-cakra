// What the message at the bottom says after a delete, and after it was taken back. For `Named`.

import 'change.dart';
import 'names.dart';

String _wireOf(Change change) => '${coded(change.from!.step)} to ${coded(change.step)}';

/// Nothing for a change that takes nothing away.
String? goneOf(Change change, {required bool isData}) => switch (change.does) {
  'delete' => 'Deleted the ${isData ? 'data' : 'step'} ${coded(change.step)}.',
  'disconnect' => 'Removed the wire from ${_wireOf(change)}.',
  _ => null,
};

String backOf(Change change) => change.does == 'disconnect' ? 'The wire from ${_wireOf(change)} is back.' : '${coded(change.step)} is back.';
