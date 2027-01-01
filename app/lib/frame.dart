// The frame that each window has: the look, the letters, and what lies above the rest.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'system/outside.dart';
import 'system/own_frame.dart';
import 'tabs/window_row.dart';

class App extends StatelessWidget {
  const App({super.key, this.looks, this.child}) : isWindow = false, menu = null, settings = null, above = null;

  /// With what belongs to the window itself, in the row at the top (`WindowRow`). `settings` and `menu` are the buttons for what one can choose,
  /// and `above` lies over all but these.
  const App.window({super.key, this.looks, this.settings, this.menu, this.above, this.child}) : isWindow = true;
  final Looks? looks;
  final Widget? settings, menu, above, child;
  final bool isWindow;

  @override
  Widget build(BuildContext context) {
    final look = Look(looks ?? readLooks(const {}), isDarkOutside: MediaQuery.platformBrightnessOf(context) == Brightness.dark), colours = look.colours;
    return Wear(look: look, child: Outside(isDark: look.side == 'dark', page: colours.page, child: WidgetsApp(
      title: 'Cakrawala', color: colours.page, debugShowCheckedModeBanner: false, textStyle: look.words(),
      // Flutter's own way of Escape would keep it from all others, for a menu that we do not use.
      shortcuts: {for (final MapEntry(:key, :value) in WidgetsApp.defaultShortcuts.entries) if (value is! DismissIntent) key: value},
      pageRouteBuilder: <T>(settings, builder) => PageRouteBuilder<T>(settings: settings, pageBuilder: (context, _, _) => builder(context)),
      home: OwnFrame(child: ColoredBox(color: colours.page, child: Stack(fit: StackFit.expand, children: [
        Padding(padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.s, Gaps.l, Gaps.l), child: child ?? const SizedBox()),
        // The edge above the tabs, up to the buttons.
        if (isWindow) ...[
          Positioned(left: 0, right: WindowButtons.room + Gaps.l, top: 0, height: Gaps.s, child: const Grip()),
          if (above case final above?) Positioned.fill(child: above),
          Positioned(right: 0, top: 0, child: WindowButtons(settings: settings, look: menu)),
        ],
      ]))),
    )));
  }
}
