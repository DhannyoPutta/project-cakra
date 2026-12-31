// The frame that each window has: the look, the letters, and what lies above the rest.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'system/outside.dart';
import 'system/own_frame.dart';

class App extends StatelessWidget {
  const App({super.key, this.looks, this.child});
  final Looks? looks;
  final Widget? child;

  @override
  Widget build(BuildContext context) {
    final look = Look(looks ?? readLooks(const {}), isDarkOutside: MediaQuery.platformBrightnessOf(context) == Brightness.dark), colours = look.colours;
    return Wear(look: look, child: Outside(isDark: look.side == 'dark', page: colours.page, child: WidgetsApp(
      title: 'Cakrawala', color: colours.page, debugShowCheckedModeBanner: false, textStyle: look.words(),
      pageRouteBuilder: <T>(settings, builder) => PageRouteBuilder<T>(settings: settings, pageBuilder: (context, _, _) => builder(context)),
      home: OwnFrame(child: ColoredBox(color: colours.page, child: Padding(padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.s, Gaps.l, Gaps.l), child: child ?? const SizedBox()))),
    )));
  }
}
