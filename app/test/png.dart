// A PNG that is made up. `sizeSaid` can be another one than what is in it.

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

int _sumOf(List<int> bytes) {
  var sum = 0xffffffff;
  for (final byte in bytes) {
    sum ^= byte;
    for (var i = 0; i < 8; i++) {
      sum = sum & 1 == 1 ? (sum >> 1) ^ 0xedb88320 : sum >> 1;
    }
  }
  return sum ^ 0xffffffff;
}

List<int> _four(int number) => (ByteData(4)..setUint32(0, number)).buffer.asUint8List();

List<int> _piece(String name, List<int> inside) {
  final named = [...ascii.encode(name), ...inside];
  return [..._four(inside.length), ...named, ..._four(_sumOf(named))];
}

/// White, in black and white. With `isEmpty` it only says that it is that large.
Uint8List png(int width, int height, {bool isEmpty = false}) => Uint8List.fromList([
  0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10, ..._piece('IHDR', [..._four(width), ..._four(height), 1, 0, 0, 0, 0]),
  ..._piece('IDAT', zlib.encode([if (!isEmpty) for (var y = 0; y < height; y++) ...[0, ...List.filled((width + 7) ~/ 8, 255)]])), ..._piece('IEND', const []),
]);
