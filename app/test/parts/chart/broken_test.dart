// A figure that the app cannot show says so in its own card. The cards beside it stay, and so does
// this one once its figure is right again.

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/answering.dart';
import 'package:cakrawala_app/parts/chart/for_cards.dart';
import 'package:cakrawala_app/views/card_parts.dart' show Charted;
import 'package:cakrawala_app/views/view_card.dart' show CardGround;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../see.dart';
import 'cards.dart';

final Json _right = exampleOf('Every point').figure.json;

/// The same with something else in its first mark.
Json _marked(Json other) => {
  ..._right, 'marks': [{...(_right['marks'] as List).first as Json, ...other}, ...(_right['marks'] as List).skip(1)],
};

/// What is broken. Each of them breaks at another place: in the figure, its layout, its shapes or its words.
final _broken = <String, Json>{
  'without anything in it': {'is': 'chart'},
  'with a number that is a word': {..._right, 'series': 'none'},
  'with a series that is not there': _marked({'series': 99}),
  'with a colour that is none': {..._right, 'series': [for (final one in _right['series'] as List) {...one as Json, 'colour': 'nonsense'}]},
  'with points that are far too large': _marked({'points': [[-1.7e308, 1.7e308], [1.7e308, -1.7e308]]}),
  'that is a table without rows': {'is': 'table', 'about': '', 'now': <dynamic>[], 'left_out': <dynamic>[]},
  'that is a text without a series': {'is': 'text', 'about': '', 'now': <dynamic>[], 'left_out': <dynamic>[], 'series': <dynamic>[], 'pieces': [{'text': 'a', 'mark': {'series': 3}}]},
};

const _says = 'It is broken.';

void main() {
  Widget card(String title, Json figureNow, {double wide = 330}) => SizedBox(width: wide, child: CardGround(child: Column(
    crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min,
    children: [
      Text(title),
      Builder(builder: (context) => figure(context, Charted(figure: figureNow, title: title, hasNote: false, look: null, isShared: false, isSmall: false))),
    ],
  )));

  for (final MapEntry(key: what, value: broken) in _broken.entries) {
    testWidgets('a figure $what stays in its card', (tester) async {
      final usual = ErrorWidget.builder;
      ErrorWidget.builder = (_) => const Text(_says, textDirection: TextDirection.ltr);
      Future<void> showing(Json one) async {
        await show(tester, Align(alignment: Alignment.topLeft, child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [card('First', _right), card('Second', one), card('Third', _right)])));
        await tester.pump();
      }

      final errors = <String>[], before = FlutterError.onError;
      FlutterError.onError = (details) => errors.add('${details.exception}');
      await showing(_right);
      expect(errors, isEmpty);
      final charts = find.byType(Answering).evaluate().length, high = tester.getSize(find.byType(CardGround).first).height;
      await showing(broken);
      FlutterError.onError = before;
      ErrorWidget.builder = usual;
      await see(tester, 'broken ${what.replaceAll(' ', '-')}');
      // One error and no others after it, because the rest was built again as usual.
      expect(errors, hasLength(1));
      expect(find.text(_says), findsOneWidget);
      for (final title in ['First', 'Second', 'Third']) {
        expect(find.text(title), findsOneWidget);
      }
      expect(tester.getSize(find.byType(CardGround).last).height, high);
      await showing(_right);
      expect(find.text(_says), findsNothing);
      expect(find.byType(Answering).evaluate().length, charts);
    });
  }
}
