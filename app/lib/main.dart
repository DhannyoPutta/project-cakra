import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'system/licences.dart';
import 'system/outside.dart';

void main() {
  addLicences();
  runApp(const App());
}

/// The frame that each window has: the look, the letters, and what lies above the rest.
class App extends StatelessWidget {
  const App({super.key, this.looks, this.child});
  final Looks? looks;
  final Widget? child;

  @override
  Widget build(BuildContext context) {
    final look = Look(looks ?? readLooks(const {}), isDarkOutside: MediaQuery.platformBrightnessOf(context) == Brightness.dark);
    return Outside(isDark: look.side == 'dark', page: look.colours.page, child: Wear(look: look, child: WidgetsApp(
      title: 'Cakrawala', color: look.colours.page, debugShowCheckedModeBanner: false, textStyle: look.words(),
      pageRouteBuilder: <T>(settings, builder) => PageRouteBuilder<T>(settings: settings, pageBuilder: (context, _, _) => builder(context)),
      home: ColoredBox(color: look.colours.page, child: Padding(padding: const EdgeInsets.all(Gaps.s), child: child ?? const SizedBox())),
    )));
  }
}
