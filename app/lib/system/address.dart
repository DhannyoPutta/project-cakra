// What may go to the browser. The system starts a program with it, and it can come from the project
// of a stranger. So everything that is not clearly one of these is refused.

/// Windows takes no longer ones.
const _longest = 2000;

/// Spaces, quotation marks and backslashes are not among the letters that an address can have.
final _web = RegExp(r"^https?://(\[[0-9a-f:.]+\]|[a-z0-9._~%-]+)(:\d+)?([/?#][A-Za-z0-9._~:/?#\[\]@!$&'()*+,;=%-]*)?$");

/// How the browser gets this address: only `https` and `http`, and without a name and password in it, because
/// `https://bank.com@other.com` goes to the other. Null if it is something else.
String? webAddress(String address) {
  if (address.length > _longest || address.contains(RegExp(r'[\s\x00-\x1f\x7f\\]'))) return null;
  final read = Uri.tryParse(address);
  if (read == null || !read.isScheme('https') && !read.isScheme('http') || read.userInfo.isNotEmpty) return null;
  final clean = '$read';
  return clean.length <= _longest && _web.hasMatch(clean) ? clean : null;
}

final _ours = RegExp(r'^http://127\.0\.0\.1:\d{1,5}/[A-Za-z0-9_/-]+$');

/// A place of our own core. It gives a page there once, and the page itself was cleaned.
String? ourAddress(String address) => _ours.hasMatch(address) ? address : null;
