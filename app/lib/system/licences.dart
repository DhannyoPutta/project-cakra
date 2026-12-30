// The licences of everything that comes with the app. Flutter knows those of its packages. Those of
// the letters and of code that we copied are files next to them, listed under `assets`.

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

typedef Licence = ({List<String> of, String text});

/// `fonts/Selawik-OFL.txt`, `fonts/KaTeX-LICENSE.txt` or `lib/xterm/LICENSE`.
final _file = RegExp(r'(?:^|/)([^/]+)(?:-(?:OFL|LICENSE)\.txt|/LICENSE)$');

/// Once, at the start.
void addLicences({AssetBundle? assets}) => LicenseRegistry.addLicense(() async* {
  final from = assets ?? rootBundle;
  for (final path in (await AssetManifest.loadFromAssetBundle(from)).listAssets()) {
    final name = path.startsWith('packages/') ? null : _file.firstMatch(path)?[1];
    if (name != null) yield LicenseEntryWithLineBreaks([name], await from.loadString(path, cache: false));
  }
});

/// All of them, by name.
Future<List<Licence>> licences() async {
  final all = <Licence>[
    await for (final entry in LicenseRegistry.licenses)
      (of: entry.packages.toList()..sort(), text: entry.paragraphs.map((one) => one.text).join('\n\n')),
  ];
  return all..sort((one, other) => one.of.join(' ').toLowerCase().compareTo(other.of.join(' ').toLowerCase()));
}
