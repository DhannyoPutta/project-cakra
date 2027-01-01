// Anything that nothing here can read: its bytes, as numbers and as letters.

import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/scrolled.dart';
import '../state.dart' show inGroups, large, sentence;
import 'around.dart';
import 'lens.dart';
import 'span.dart';

class BytesLens extends Lens {
  BytesLens(this.thing) : span = Span(max(1, thing.about.bytes).toDouble(), to: _page.toDouble(), least: _page.toDouble()) {
    span.addListener(_load);
    _load();
  }

  final OneThing thing;
  final Span span;
  final _newest = Newest();

  static const perRow = 16, _rows = 64, _page = perRow * _rows;

  Uint8List bytes = Uint8List(0);
  int from = 0;
  String? trouble;

  void _load() => unawaited(_newest.ask((signal) async {
    try {
      final start = span.from ~/ perRow * perRow, said = await thing.ask({'from': start, 'most': _page}, signal: signal);
      bytes = base64Decode(said['base64']);
      from = said['from'];
      trouble = null;
    } on Object catch (error) {
      if (signal.isOver) return;
      trouble = wordsOf(error);
    }
    tell();
  }));

  @override
  String get words => sizeWords(thing.about.bytes);

  /// What kind of file it is, if that is known, and what to do about it.
  String get _says {
    final named = thing.about.more['named'] as Json?;
    return named == null ? 'Nothing here knows this kind of file. These are its bytes, and the letters that they could be.'
        : 'This file is ${named['is']}, which does not open here yet. ${named['then']}. These are its bytes.';
  }

  @override
  Widget stage(BuildContext context) => Scrolled(isText: true, about: 'The bytes of ${thing.called}', slivers: [
    SliverToBoxAdapter(child: trouble != null ? Note(sentence(large(trouble!))) : bytes.isEmpty ? const Note('There is nothing in this file.') : Note(_says)),
    SliverList.builder(itemCount: (bytes.length / perRow).ceil(), itemBuilder: (context, row) => _Row(from + row * perRow, bytes.sublist(row * perRow, min(bytes.length, (row + 1) * perRow)))),
  ]);

  @override
  Widget groups(BuildContext context) => sideOf([const SideTitle('Go to'), for (final (name, part) in const [('The start', 0.0), ('The middle', 0.5), ('The end', 1.0)])
    SideRow(name, many: '', onPress: () => span.show(part * span.all, part * span.all + span.long))]);

  @override
  Widget overview(BuildContext context) => Padding(padding: const EdgeInsets.all(Gaps.m), child: Ribbon(
    span: span, about: 'All of the file', said: (span) => 'from byte ${inGroups(span.from.round())}', paint: (canvas, size, look) => canvas.drawRect(Offset.zero & size, Paint()..color = look.colours.seriesCalm),
  ));

  @override
  Widget picked(BuildContext context) => sideOf([Facts([Facts.one('name', thing.called), Facts.one('size', '${inGroups(thing.about.bytes)} bytes')])]);

  @override
  void dispose() {
    _newest.dispose();
    span.dispose();
    super.dispose();
  }
}

class _Row extends StatelessWidget {
  const _Row(this.at, this.bytes);
  final int at;
  final Uint8List bytes;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), style = look.words(size: Fonts.small, line: Fonts.lineSmall, isCode: true), soft = style.copyWith(color: look.colours.soft);
    final numbers = [for (final byte in bytes) byte.toRadixString(16).padLeft(2, '0')].join(' ').padRight(BytesLens.perRow * 3 - 1);
    final letters = [for (final byte in bytes) byte >= 32 && byte < 127 ? String.fromCharCode(byte) : '·'].join();
    return Text.rich(TextSpan(style: style, children: [TextSpan(text: '${inGroups(at).padLeft(13)}  ', style: soft), TextSpan(text: numbers), TextSpan(text: '  $letters', style: soft)]), maxLines: 1, softWrap: false);
  }
}
