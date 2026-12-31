// Which version this is, where the settings are, and the licences of everything that comes with the app.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/message.dart';
import '../parts/scrolled.dart';
import '../system/licences.dart';
import 'settings.dart';
import 'settings_window.dart' show SettingRow, showFolderOf;

class About extends StatefulWidget {
  const About({super.key, required this.settings});

  /// Nothing if the core could not say it.
  final Settings? settings;

  @override
  State<About> createState() => _AboutState();
}

class _AboutState extends State<About> {
  Future<List<Licence>>? _licences;
  String? _problem;

  Future<void> _showFolder(String file) async {
    final problem = await showFolderOf(file);
    if (mounted) setState(() => _problem = problem);
  }

  static const _edge = EdgeInsets.symmetric(horizontal: Gaps.xl, vertical: Gaps.m);

  @override
  Widget build(BuildContext context) {
    final all = _licences, settings = widget.settings, problem = _problem, look = Look.of(context);
    if (all == null) {
      return Scrolled.one(about: 'About', padding: _edge, Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        SettingRow(
          'Cakrawala', about: settings == null ? 'Know before you run' : 'Version ${settings.version}',
          child: Button('Licences', onPress: () => setState(() => _licences = licences())),
        ),
        if (settings != null)
          SettingRow(
            'Your settings', about: settings.file, isCode: true, isLast: true,
            child: Button('Show in its folder', onPress: () => unawaited(_showFolder(settings.file))),
          ),
        if (problem != null) Message(kind: 'wrong', isSaid: true, child: Text(problem)),
      ]));
    }
    final soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft);
    return FutureBuilder(future: all, builder: (context, all) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(padding: const EdgeInsets.fromLTRB(Gaps.xl, Gaps.m, Gaps.xl, 0), child: Row(spacing: Gaps.m, children: [
        Button('Back', isFirst: true, onPress: () => setState(() => _licences = null)),
        Expanded(child: Text(all.hasData ? 'Cakrawala is made with these. Thank you.' : all.hasError ? 'The licences could not be read.' : 'Reading…', style: soft)),
      ])),
      if (all.data case final all?)
        // They are long, so only those that show are built.
        Expanded(child: Scrolled(about: 'Licences', isText: true, padding: _edge, slivers: [
          SliverList.builder(itemCount: all.length, itemBuilder: (context, i) => Padding(
            padding: const EdgeInsets.only(bottom: Gaps.xl),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.xs, children: [
              Semantics(header: true, child: Text(all[i].of.join(', '), style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong))),
              Text(all[i].text, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft)),
            ]),
          )),
        ])),
    ]));
  }
}
