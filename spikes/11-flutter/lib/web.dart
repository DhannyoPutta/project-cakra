// The 200 cards in a browser: `flutter build web -t lib/web.dart`. `?speed` measures.

import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'canvas_only.dart';
import 'speed.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final scene = Cards.of(jsonDecode(await rootBundle.loadString('assets/cards200.json')));
  runApp(WidgetsApp(
    color: const Color(0xff282828), debugShowCheckedModeBanner: false,
    pageRouteBuilder: <T>(settings, builder) => PageRouteBuilder<T>(settings: settings, pageBuilder: (context, _, _) => builder(context)),
    home: Cards(scene),
  ));
  if (!Uri.base.hasQuery) return;
  await Future<void>.delayed(const Duration(seconds: 2));
  // ignore: avoid_print
  (await speed(scene)).forEach(print);
  // ignore: avoid_print
  print('done');
}
