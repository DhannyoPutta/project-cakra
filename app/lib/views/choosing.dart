// Choosing a ready-made part by its small picture, and then its settings.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/field.dart';
import '../parts/flow.dart';
import '../parts/list.dart';
import '../parts/picture.dart';
import '../parts/press.dart';
import '../state.dart';
import 'fields.dart';
import 'making.dart';
import 'views.dart';

/// A part to press, with its small picture.
class Tile extends StatelessWidget {
  const Tile(this.part, {super.key, required this.onPress, this.isOn, this.below, this.isOff = false});
  final PartKind part;
  final VoidCallback onPress;
  final bool? isOn;

  /// In small words, what it asks for or lacks.
  final String? below;

  /// It cannot be drawn now.
  final bool isOff;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Press(
      about: [part.title, ?below].join('. '), hint: part.about, onPress: onPress, isOn: isOn, isOff: isOff, round: Shapes.round,
      builder: (context, now) {
        final face = widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
          Picture(of: part.name), Text(part.title, style: look.words(size: Fonts.calm, line: Fonts.line)),
        ]);
        return Container(
          padding: const EdgeInsets.all(Gaps.s),
          decoration: BoxDecoration(
            border: Border.all(color: isOn ?? false ? colours.main : now.isOver ? colours.tagEdge : colours.edge, width: Shapes.line),
            borderRadius: BorderRadius.circular(Shapes.round),
          ),
          child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, mainAxisSize: MainAxisSize.min, children: [
            isOff ? Opacity(opacity: 0.5, child: face) : face,
            if (below case final below?) Text(below, style: look.words(size: Fonts.small, line: Fonts.line, colour: colours.soft)),
          ]),
        );
      },
    );
  }
}

class PickPart extends StatefulWidget {
  const PickPart({super.key, required this.parts, required this.chosen, required this.onPick, required this.onBack});
  final List<PartKind> parts;
  final String? chosen;
  final ValueChanged<PartKind> onPick;
  final VoidCallback onBack;

  @override
  State<PickPart> createState() => _PickPartState();
}

class _PickPartState extends State<PickPart> {
  String _words = '';

  @override
  Widget build(BuildContext context) {
    final PickPart(:parts, :chosen, :onPick, :onBack) = widget;
    final look = Look.of(context), soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft), groups = search(parts, _words);
    return Semantics(
      container: true, explicitChildNodes: true, label: 'What should it show?',
      child: Focus(
        canRequestFocus: false, skipTraversal: true,
        onKeyEvent: (_, event) {
          if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
          onBack();
          return KeyEventResult.handled;
        },
        child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
          widgets.Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
            Semantics(header: true, child: Text('First: what should it show?', style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong))),
            Text('Search, or look through the groups. A press on one takes it.', style: soft),
          ]),
          TextField(
            words: 'Search all parts', isSearch: true, isFirst: true, width: double.infinity, value: _words, onType: (words) => setState(() => _words = words),
            onEnter: () {
              final first = groups.values.firstOrNull?.first;
              if (_words.trim().isNotEmpty && first != null) onPick(first);
            },
          ),
          for (final MapEntry(key: group, value: parts) in groups.entries)
            Semantics(
              key: ValueKey(group), container: true, explicitChildNodes: true, label: group,
              child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
                ExcludeSemantics(child: Text(group, style: soft)),
                InColumns(least: 150, keepsEmpty: true, children: [
                  for (final part in parts) Tile(part, key: ValueKey(part.name), isOn: part.name == chosen, onPress: () => onPick(part)),
                ]),
              ]),
            ),
          if (groups.isEmpty) Text('No part has these words.', style: soft),
          Align(alignment: Alignment.centerLeft, child: Button('Back', onPress: onBack)),
        ]),
      ),
    );
  }
}

const _byItself = 'by itself';

/// The list of parts has them without a capital letter and a dot.
String _whole(String text) => '${large(text)}.';

class PartSettings extends StatelessWidget {
  const PartSettings({
    super.key, required this.show, required this.part, required this.tables, required this.images, required this.state, required this.write, required this.onAnother,
    required this.onDelete,
  });
  final Show show;
  final PartKind part;
  final List<String> tables, images;
  final Project state;

  /// `how` gets what is there then, because the columns of a table can come later.
  final void Function(Show Function(Show show) how) write;
  final VoidCallback onAnother, onDelete;

  @override
  Widget build(BuildContext context) {
    final settings = part.settings, table = settings.where((setting) => setting.takes.is_ == 'table').firstOrNull;
    final from = '${show.settings[table?.name] ?? ''}', look = Look.of(context);
    return FillsColumns(
      from, state: state, what: part.name,
      fill: (columns, {required isOther}) => write((show) => show.part == part.name ? fillSettings(show, part, columns, isOther: isOther) : show),
      builder: (context, known, isOtherNow) => widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
        FormRow(part.title, children: [Button('Another part', kind: 'text', onPress: onAnother), Button('Without it', kind: 'text', onPress: onDelete)]),
        for (final setting in settings)
          FormRow(wordsFor(setting), key: ValueKey(setting.name), children: [
            _fieldOf(setting, setting.takes.is_ == 'images' ? images : tables, known, (value) {
              if (setting.name == table?.name) isOtherNow();
              write((show) => withSetting(show, setting, value));
            }),
            if (!setting.isNeeded && setting.takes.is_ != 'yes')
              Whole(child: Named(_whole(setting.about), style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft))),
          ]),
      ]),
    );
  }

  Widget _fieldOf(PartSetting setting, List<String> results, List<Column>? known, ValueChanged<Object?> onPick) {
    final value = show.settings[setting.name], takes = setting.takes, is_ = takes.is_, words = wordsFor(setting), said = value == null ? '' : '$value';
    final isChosen = const {'table', 'images', 'numbers', 'column'}.contains(is_);
    final none = !setting.isNeeded ? (isChosen ? 'none' : _byItself) : said.isEmpty ? 'choose one' : null;
    switch (is_) {
      case 'table' || 'images':
        return Select(words: words, value: said, all: results, none: none, onPick: onPick);
      case 'numbers' || 'column':
        return ColumnOf(words: words, value: said, known: known, none: none, isOfNumbers: is_ == 'numbers', onPick: onPick);
      case 'one_of':
        return PickList(
          words: words, value: said, onPick: onPick,
          all: [if (none != null) Choice('', words: none), for (final word in takes.words) Choice(word, words: word.replaceAll('_', ' '))],
        );
      case 'yes':
        final about = _whole(setting.about);
        return Tick(about.replaceAll('`', ''), isOn: value == true, onTurn: (isOn) => onPick(isOn ? true : null), child: Named(about));
      case 'whole':
        return NumberField(
          width: 150, words: words, hint: none, value: value is num ? value : null, from: takes.from, to: takes.to, onType: (value) => onPick((value + 0.5).floor()),
          onEmpty: () => onPick(null),
        );
      case 'number':
        return NumberField(width: 150, words: words, hint: none, value: value is num ? value : null, onType: onPick, onEmpty: () => onPick(null));
      default:
        return Grows(most: 320, child: TextField(width: double.infinity, words: words, hint: none, value: said, onType: onPick));
    }
  }
}
