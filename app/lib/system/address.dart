// What may go to the browser. The system starts a program with it, and it can come from the project
// of a stranger. So everything that is not clearly one of these two is refused.

import 'dart:io';

import '../core/door.dart';

/// Windows takes no longer ones.
const _longest = 2000;

/// Spaces, quotation marks and backslashes are not among the letters that an address can have.
final _web = RegExp(r"^https://(\[[0-9a-f:.]+\]|[a-z0-9._~%-]+)(:\d+)?([/?#][A-Za-z0-9._~:/?#\[\]@!$&'()*+,;=%-]*)?$");

/// How the browser gets this address: only `https`, and without a name and password in it, because
/// `https://bank.com@other.com` goes to the other. Null if it is something else.
String? webAddress(String address) {
  if (address.length > _longest || address.contains(RegExp(r'[\s\x00-\x1f\x7f\\]'))) return null;
  final read = Uri.tryParse(address);
  if (read == null || !read.isScheme('https') || read.userInfo.isNotEmpty) return null;
  final clean = '$read';
  return clean.length <= _longest && _web.hasMatch(clean) ? clean : null;
}

/// How the browser gets a page that is a file on this computer. Throws a `Refusal` for anything else.
Future<String> pageAddress(String path) async {
  const no = Refusal('no_page', 'This is no page that a browser can show');
  // On Windows, two backslashes begin the name of another computer, which would get to know the user.
  if (Platform.isWindows ? !RegExp(r'^[A-Za-z]:[\\/][^:]*$').hasMatch(path) : !path.startsWith('/')) throw no;
  final String real;
  try {
    real = await File(path).resolveSymbolicLinks();
  } on FileSystemException {
    throw no;
  }
  if (Platform.isWindows && !RegExp(r'^[A-Za-z]:\\').hasMatch(real)) throw no;
  if (!RegExp(r'\.html?$', caseSensitive: false).hasMatch(real) || await FileSystemEntity.type(real) != FileSystemEntityType.file) throw no;
  return '${Uri.file(real)}';
}
