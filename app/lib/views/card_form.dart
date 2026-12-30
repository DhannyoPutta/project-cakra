// A new card, or one that will be another one. What it will look like stands next to it and
// changes at once. Every field can stay empty.

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../core/here.dart';
import '../core/server.dart' show fetchParts;
import '../look/colours.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/field.dart';
import '../parts/flow.dart';
import '../parts/list.dart';
import '../parts/sends.dart';
import '../state.dart';
import 'card_parts.dart';
import 'choosing.dart';
import 'fields.dart';
import 'making.dart';
import 'view_card.dart';
import 'views.dart';

const _words = {'line': 'Line', 'bars': 'Bars', 'points': 'Points', 'band': 'Band'};

/// One of `layerColours` in this theme.
Color seriesColour(Colours colours, String name) => switch (name) {
  'orange' => colours.seriesOrange,
  'teal' => colours.seriesTeal,
  'purple' => colours.seriesPurple,
  'grey' => colours.seriesGrey,
  _ => colours.seriesBlue,
};

/// The card that somebody works on, and what to do with it. `write` gets a function of what is there
/// then, because the columns of a table can come later. `save` gives why it is not saved, or nothing.
typedef CardDraft = ({
  Shows shows, bool isNew, bool isSending, void Function(Shows Function(Shows shows) how) write, Future<String?> Function() save, VoidCallback drop,
});

class CardForm extends StatefulWidget {
  const CardForm({super.key, required this.form, required this.state, required this.chosen, required this.parts});
  final CardDraft form;
  final Project state;

  /// A step. A new chart begins with it.
  final String? chosen;
  final CardParts parts;

  @override
  State<CardForm> createState() => _CardFormState();
}

class _CardFormState extends State<CardForm> {
  String? _why;
  bool _isPicking = false, _hasAsked = false;
  List<PartKind>? _kinds;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_hasAsked) return;
    _hasAsked = true;
    // The app says by itself that the core does not answer.
    fetchParts(Here.of(context).door).then((all) {
      if (mounted) setState(() => _kinds = [for (final one in all) PartKind(one)]);
    }, onError: (_) {});
  }

  void _set(Map<String, dynamic> some) => widget.form.write((shows) => shows.changed(some));

  void _setLayer(int at, Layer Function(Layer layer) how) =>
      widget.form.write((shows) => shows.changed({'draw': [for (final (i, layer) in shows.draw.indexed) i == at ? how(layer).json : layer.json]}));

  /// What a new chart begins with.
  String _firstTable(List<String> tables, List<Step> steps) {
    final chosen = widget.chosen;
    // A single number makes no line.
    bool isSingle(String table) => valueOf(sourceOf(table, steps)!).is_ == 'value';
    final own = tables.where((table) => (table == chosen || table.startsWith('$chosen.')) && !isSingle(table)).firstOrNull;
    // What a step made says more than the data that came in.
    final made = tables.where((table) => sourceOf(table, steps)?.step.kind != 'data').firstOrNull;
    return own ?? made ?? tables.firstOrNull ?? '';
  }

  Future<void> _save(bool canSave) async {
    if (!canSave || widget.form.isSending) return;
    final why = await widget.form.save();
    if (mounted) setState(() => _why = why);
  }

  @override
  Widget build(BuildContext context) {
    final CardForm(:form, :state, :parts) = widget;
    final shows = form.shows, steps = state.steps ?? const <Step>[], show = shows.show, layers = shows.draw, look = Look.of(context);
    final tables = sourcesFor('table', steps), pictures = sourcesFor('picture', steps), images = sourcesFor('images', steps);
    final kind = _kinds?.where((one) => one.name == show?.part).firstOrNull, isHalf = show != null && !isWholeShow(show);
    final whole = finished(shows), seen = isHalf ? whole.changed({'show': null}) : whole, isNothing = saysNothing(seen), canSave = !isNothing && !isHalf;
    final soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft);
    Widget text(String words, String name, {String? hint, bool isFirst = false}) => Grows(most: 320, child: TextField(
      width: double.infinity, words: words, hint: hint, value: shows.json[name] as String? ?? '', isFirst: isFirst, onType: (text) => _set({name: text.isEmpty ? null : text}),
    ));
    Widget choose(String words, String name, String fits) =>
        Select(words: words, value: shows.json[name], all: sourcesFor(fits, steps), none: 'none', onPick: (one) => _set({name: one}));
    void addLayer() {
      final last = layers.lastOrNull;
      _set({'draw': [
        for (final layer in layers) layer.json,
        {'way': last?.way ?? 'line', 'columns': <String>[], 'from': last?.from ?? _firstTable(tables, steps), 'name': null, 'colour': null},
      ]});
    }

    final fields = Sends(
      label: form.isNew ? 'New card' : 'Change the card', onSend: () => _save(canSave),
      child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
        FormRow('Title', children: [text('Title', 'title', isFirst: true)]),
        FormRow('Large value', children: [choose('Large value', 'value', 'value'), text('What it says', 'note', hint: 'what it says')]),
        // A card has either layers or a ready-made part.
        if (show != null && kind == null) FormRow('Chart', children: [Text(show.part, style: look.words(size: Fonts.calm, line: Fonts.line, isCode: true))]),
        if (show != null && kind != null) PartSettings(
          show: show, part: kind, tables: tables, images: images, state: state, onAnother: () => setState(() => _isPicking = true), onDelete: () => _set({'show': null}),
          write: (how) => form.write((shows) => shows.show == null ? shows : shows.changed({'show': how(shows.show!).json})),
        ),
        if (show == null) FormRow('Chart', children: [
          for (final (at, layer) in layers.indexed)
            Whole(child: Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: _OneLayer(
              key: ValueKey(at), layer: layer, at: at, tables: tables, state: state, onChange: (how) => _setLayer(at, how),
              onColumns: (columns, {required isOther}) => form.write((shows) => shows.changed({
                'across': shows.across ?? firstColumns(columns).across,
                'draw': [for (final (i, layer) in shows.draw.indexed) i == at ? fillColumns(layer, columns, isOther: isOther).json : layer.json],
              })),
              onDelete: () => _set({'draw': [for (final (i, layer) in layers.indexed) if (i != at) layer.json]}),
            ))),
          Button(
            layers.isEmpty ? '+ Line, bars, points or band' : '+ Another line, bars, points or band', kind: 'text', isOff: tables.isEmpty, onPress: addLayer,
          ),
          if (layers.isEmpty)
            Button('+ Ready-made chart or table', kind: 'text', isOff: tables.isEmpty || _kinds == null, onPress: () => setState(() => _isPicking = true)),
        ]),
        if (layers.isNotEmpty) FormRow('Across', children: [
          ColumnsIn(layers.first.from, state: state, builder: (context, known) =>
              ColumnOf(words: 'Column from left to right', value: shows.across ?? '', known: known, onPick: (across) => _set({'across': across}))),
        ]),
        if (pictures.isNotEmpty || shows.picture != null) FormRow('Picture', children: [choose('Picture', 'picture', 'picture')]),
        FormRow('Table', children: [
          choose('Table', 'table', 'table'),
          if (shows.table != null) NumberField(
            words: 'Rows', unit: 'rows', from: 1, to: 100, value: shows.rows ?? rowsOfCard, onType: (rows) => _set({'rows': (rows + 0.5).floor()}),
          ),
        ]),
        FormRow('Text', children: [Whole(child: KeepsEnter(child: LongField(
          width: double.infinity, words: 'Text', value: shows.text ?? '', onType: (text) => _set({'text': text.isEmpty ? null : text}),
        )))]),
        FormRow('', children: [
          Button(form.isNew ? 'Add card' : 'Save card', kind: 'main', isOff: !canSave || form.isSending, onPress: () => _save(canSave)),
          Button('Cancel', onPress: form.drop),
          if (_why case final why?) Semantics(liveRegion: true, child: Named(sentence(why), style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.note))),
        ]),
      ]),
    );
    final pick = _isPicking && _kinds != null ? PickPart(
      parts: _kinds!, chosen: show?.part, onBack: () => setState(() => _isPicking = false),
      onPick: (picked) {
        _set({'show': begin(picked, (table: _firstTable(tables, steps), images: images.firstOrNull ?? ''), show, kind).json});
        setState(() => _isPicking = false);
      },
    ) : null;
    return InColumns(least: 320, gap: Gaps.l, children: [
      Align(alignment: Alignment.topLeft, heightFactor: 1, child: pick ?? fields),
      Align(alignment: Alignment.topLeft, heightFactor: 1, child: CardGround(
        label: 'What it looks like',
        child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
          ViewCard(shows: seen.changed({'title': shows.title}), state: state, parts: parts),
          if (isNothing) Text(isHalf ? 'It shows here when it has all that it needs.' : 'What you choose shows here.', style: soft),
        ]),
      )),
    ]);
  }
}

class _OneLayer extends StatelessWidget {
  const _OneLayer({
    super.key, required this.layer, required this.at, required this.tables, required this.state, required this.onChange, required this.onColumns, required this.onDelete,
  });
  final Layer layer;
  final int at;
  final List<String> tables;
  final Project state;
  final void Function(Layer Function(Layer layer) how) onChange;

  /// It is known what there is to choose from, and whether somebody chose another table.
  final void Function(List<Column> columns, {required bool isOther}) onColumns;
  final VoidCallback onDelete;

  void _set(String name, Object? value) => onChange((layer) => Layer({...layer.json, name: value}));

  @override
  Widget build(BuildContext context) {
    final Layer(:way, :columns, :from, :name) = layer;
    final look = Look.of(context), soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft);
    return FillsColumns(from, state: state, what: way, fill: onColumns, builder: (context, known, isOtherNow) {
      Widget column(int i, String words) => ColumnOf(
        words: words, value: columns.elementAtOrNull(i) ?? '', known: known,
        onPick: (name) => onChange((layer) {
          final all = [...layer.columns];
          while (all.length <= i) {
            all.add('');
          }
          all[i] = name ?? '';
          return Layer({...layer.json, 'columns': all});
        }),
      );
      return Semantics(
        container: true, explicitChildNodes: true, label: '${_words[way]} ${at + 1}',
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s, children: [
          Expanded(child: InLines(children: [
            PickList(words: 'How it is drawn', value: way, all: [for (final way in ways) Choice(way, words: _words[way])], onPick: (way) => _set('way', way)),
            if (way == 'band') ...[Text('from', style: soft), column(0, 'Lower column'), Text('to', style: soft), column(1, 'Upper column'), Text('in', style: soft)]
            else ...[Text('of', style: soft), column(0, 'Column'), Text('from', style: soft)],
            Select(words: 'Table', value: from, all: tables, onPick: (from) {
              isOtherNow();
              _set('from', from ?? '');
            }),
            PickList(
              words: 'Colour', value: colourOf(layer, at), all: [for (final one in layerColours) Choice(one, colour: seriesColour(look.colours, one))],
              onPick: (colour) => _set('colour', colour),
            ),
            Grows(most: 320, child: TextField(
              width: double.infinity, words: 'Name in the chart', hint: 'name', value: name ?? '', onType: (name) => _set('name', name.isEmpty ? null : name),
            )),
          ])),
          SignButton(words: 'Remove ${_words[way]!.toLowerCase()} ${at + 1}', sign: Signs.close, onPress: onDelete),
        ]),
      );
    });
  }
}
