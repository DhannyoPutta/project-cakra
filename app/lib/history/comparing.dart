// Two runs next to each other, or one and the project now: what was changed, and what that did to
// the results.

import 'package:flutter/widgets.dart';

import '../compare/different.dart';
import '../compare/two_versions.dart';
import '../core/door.dart';
import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/fit_grid.dart';
import '../parts/list.dart';
import '../parts/message.dart';
import '../parts/section.dart';
import '../pieces.dart';
import '../state.dart';
import 'history.dart';
import 'looking.dart';

/// Draws a picture that is a result, gotten from `Here.of(context)`, which is the right run already.
/// `what` is another one when the picture can be another one.
typedef PictureOf = Widget Function(BuildContext context, ({String step, String? result, String what, String about}) picture);

class Compare extends StatelessWidget {
  const Compare({super.key, required this.pair, required this.list, required this.history, required this.version, required this.pictureOf});
  final Pair pair;
  final PastList list;
  final History history;

  /// Changes whenever the project can have changed.
  final String version;
  final PictureOf pictureOf;

  @override
  Widget build(BuildContext context) {
    final (:one, :other) = pair;
    final look = Look.of(context), all = comparable(list, history.then);
    Widget pick(String words, int? chosen, {required bool hasNow, required ValueChanged<int?> onPick}) => PickList(
      words: words, value: '$chosen', onPick: (value) => onPick(int.tryParse(value)),
      all: [if (hasNow) const Choice('null', words: 'now'), for (final run in all) Choice('${run.id}', words: whenOf(run.at).whole)],
    );
    return DefaultTextStyle(style: look.words(size: Fonts.calm), child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m,
      children: [
        Wrap(spacing: Gaps.m, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
          pick('The first run', one, hasNow: false, onPick: (id) => history.compare((one: id!, other: other))),
          const Text('and'),
          pick('The second run', other, hasNow: true, onPick: (id) => history.compare((one: one, other: id))),
          Button('All runs', kind: 'text', onPress: () => history.compare(null)),
        ]),
        Load<Compared>(
          what: (pair, version),
          load: (server, signal) async => Compared(await server.get('/history/compare', about: {'one': one, 'other': other}, signal: signal) as Json),
          builder: (context, compared, problem) => switch ((compared, problem)) {
            (_, final problem?) => Text(sentence(problem), style: TextStyle(color: look.colours.soft)),
            (final compared?, _) => _Both(compared, version: version, pair: pair,
                names: (before: nameOfRun(one, all), now: nameOfRun(other, all)), pictureOf: pictureOf),
            _ => const SizedBox(),
          },
        ),
      ],
    ));
  }
}

class _Both extends StatelessWidget {
  const _Both(this.compared, {required this.version, required this.pair, required this.names, required this.pictureOf});
  final Compared compared;
  final String version;
  final Pair pair;
  final BothNames names;
  final PictureOf pictureOf;

  /// With less room, what it did stands below what was changed.
  static const _narrow = 620.0;

  @override
  Widget build(BuildContext context) {
    final files = compared.files, values = compared.values, results = compared.results, hasMistakes = compared.hasMistakes, look = Look.of(context);
    if (compared.isAllSame && !hasMistakes) return const Text('Nothing is different, and the results are the same.');
    final code = look.words(size: Fonts.point, line: Fonts.line, weight: Fonts.strong, isCode: true);
    Widget soft(String text) => Text(text, style: TextStyle(color: look.colours.soft));
    Widget name(String name) => Text.rich(apartSpan(name), style: code);
    final did = Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      if (files.isEmpty) Box(title: 'Files', children: [soft('No file is different.')]),
      for (final file in files) Box(titled: name(file.file), children: [if (file.lines case final lines?) FileLines(lines) else soft(file.why)]),
    ]);
    final came = hasMistakes ? null : FitGrid(least: 230, gap: Gaps.m, isEven: false, children: [
      for (final other in results) Box(titled: name(other.name),
        children: differentOf(context, other, names, pictures: other.arePictures ? _pictures(look, other) : null)),
      if (values.isNotEmpty) Box(title: 'Values', children: [ValuesTable(values, names)]),
      if (results.isEmpty && values.isEmpty) Box(title: 'Results', children: [soft('No result is different.')]),
    ]);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      if (hasMistakes) const Message(kind: 'note', child: Text('The project has mistakes now, so only its files are compared.')),
      LayoutBuilder(builder: (context, room) => room.maxWidth < _narrow
          ? Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [did, ?came])
          : Row(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.m, children: [
              Expanded(flex: 10, child: did), Expanded(flex: 17, child: came ?? const SizedBox()),
            ])),
    ]);
  }

  /// What a chart was and what it is.
  Widget _pictures(Look look, Difference other) {
    Widget one(int? run, String name) => Builder(builder: (context) {
      final server = Here.of(context);
      return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
        Text(name, style: TextStyle(color: look.colours.soft)),
        Here(server: run == null ? server : server.asOf(run), child: ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 260),
          child: Builder(builder: (context) => pictureOf(context,
            (step: other.step, result: other.result, what: '$run $version', about: '${other.step}, $name'))),
        )),
      ]);
    });
    return FitGrid(least: 200, gap: Gaps.m, children: [one(pair.one, names.before), one(pair.other, names.now)]);
  }
}
