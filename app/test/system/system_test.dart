import 'dart:io';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/frame.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/system/address.dart';
import 'package:cakrawala_app/system/system.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fake.dart';

const _channel = MethodChannel('cakrawala/system');

/// Answers as the native code would, and gives what was asked.
List<MethodCall> answer(Object? Function(MethodCall call) how) {
  final asked = <MethodCall>[];
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
    ..setMockMethodCallHandler(_channel, (call) async {
      asked.add(call);
      return how(call);
    });
  addTearDown(() => messenger.setMockMethodCallHandler(_channel, null));
  return asked;
}

Matcher refuses(String error) => throwsA(isA<Refusal>().having((no) => no.error, 'error', error));

void main() {
  final binding = TestWidgetsFlutterBinding.ensureInitialized();
  final native = NativeSystem(environment: const {});
  late Directory folder;
  setUp(() => folder = Directory(Directory.systemTemp.createTempSync('system').resolveSymbolicLinksSync()));
  tearDown(() => folder.deleteSync(recursive: true));
  String at(String name) => '${folder.path}${Platform.pathSeparator}$name';

  test('only web pages with https get to the browser', () {
    for (final good in [
      'https://example.com', 'https://example.com/a?b=c&d=%20#e', 'https://example.com:8443/', 'https://a-b.example.com/~me/(x)', 'https://[::1]/', "https://example.com/it's",
    ]) {
      expect(webAddress(good), good);
    }
    expect(webAddress('HTTPS://Example.com/A'), 'https://example.com/A');
    expect(webAddress('https://example.com/ä'), 'https://example.com/%C3%A4');
    for (final bad in [
      '', 'example.com', 'http://example.com', 'file:///etc/passwd', 'javascript:alert(1)', 'mailto:a@b.c', 'ms-settings:', 'https:', 'https://', 'https:///a', 'https:example.com',
      ' https://example.com', 'https://example.com/ --new-window', 'https://example.com\n', 'https://example.com/\x00', r'https://example.com\@other.com', 'https://bank.com@other.com', 'https://a:b@c.de',
      '--help', 'https://example.com" & calc', r'\\other\share', r'C:\Windows\System32\calc.exe', 'https://${'a' * 2000}.com',
    ]) {
      expect(webAddress(bad), isNull, reason: bad);
    }
  });

  test('a page is a file with this ending on this computer, wherever a link leads', () async {
    File(at('a b.html')).writeAsStringSync('<p>');
    expect(await pageAddress(at('a b.html')), Uri.file(at('a b.html')).toString());
    expect(await pageAddress(at('a b.html')), allOf(startsWith('file:///'), endsWith('a%20b.html')));
    File(at('run.sh')).writeAsStringSync('');
    Directory(at('folder.html')).createSync();
    if (!Platform.isWindows) Link(at('link.html')).createSync(at('run.sh'));
    final bad = ['a.html', '', at('none.html'), at('run.sh'), at('folder.html'), if (!Platform.isWindows) at('link.html'), r'\\other\share\a.html', '//other/share/a.html', 'https://example.com/a.html', '--a.html', at('run.exe:a.html')];
    for (final path in bad) {
      await expectLater(pageAddress(path), refuses('no_page'), reason: path);
    }
  });

  test('what is refused never reaches the system', () async {
    final asked = answer((_) => null);
    await expectLater(native.openAddress('http://example.com'), refuses('bad_address'));
    await expectLater(native.openPage(at('none.html')), refuses('no_page'));
    expect(asked, isEmpty);
    await native.openAddress('https://example.com/');
    expect(asked.single, isMethodCall('browser', arguments: ['https://example.com/']));
  });

  test('a file is saved where the user says, and cancelling is no mistake', () async {
    String? choice = at('chart.png');
    final asked = answer((_) => choice);
    var made = 0;
    Uint8List bytes() => Uint8List.fromList([++made, 2, 3]);
    expect(await native.saveFile('Save the chart', name: 'sales: 2026/27?.png', bytes: bytes), choice);
    expect(File(choice).readAsBytesSync(), [1, 2, 3]);
    expect(asked.single.arguments, ['Save the chart', 'sales- 2026-27-.png']);
    choice = null;
    expect(await native.saveFile('Save', name: 'a.png', bytes: bytes), isNull);
    expect(await native.chooseFolder('Open a project'), isNull);
    expect(made, 1, reason: 'nobody needs the bytes');
    choice = at('none/chart.png');
    await expectLater(native.saveFile('Save', name: 'a.png', bytes: bytes), refuses('not_saved'));
  });

  test('a name fits every system', () {
    for (final (name, clean) in [
      ('chart.png', 'chart.png'), ('../../etc/x.csv', '-..-etc-x.csv'), ('con.txt', '-con.txt'), ('LPT1', '-LPT1'), ('  .png', 'png'), ('', 'file'), ('...', 'file'), ('Übersicht 1.html', 'Übersicht 1.html'),
      ('a\u202egnp.exe', 'a-gnp.exe'), ('${'x' * 300}.csv', '${'x' * 100}.csv'), ('name. ', 'name'),
    ]) {
      expect(fileName(name), clean);
    }
  });

  test('a mistake of the system is a refusal with its words', () async {
    answer((_) => throw PlatformException(code: 'no_browser', message: 'No browser could be started'));
    await expectLater(native.openAddress('https://example.com'), throwsA(isA<Refusal>().having((no) => no.message, 'words', 'No browser could be started')));
  });

  test('a picture comes as it is', () async {
    answer((_) => Uint8List.fromList([1, 2]));
    expect(await native.copiedPicture(), [1, 2]);
  });

  test('away from the screen, no dialog and no browser comes up', () async {
    final asked = answer((_) => fail('it asked'));
    final away = NativeSystem(environment: {'APP_AWAY': '1', 'APP_CHOICE': at('a.txt')});
    expect(await away.chooseFolder('Open'), at('a.txt'));
    expect(await away.saveFile('Save', name: 'a', bytes: () => Uint8List(3)), at('a.txt'));
    expect(File(at('a.txt')).lengthSync(), 3);
    await away.openAddress('https://example.com');
    expect(await NativeSystem(environment: const {'APP_AWAY': '1'}).chooseFolder('Open'), isNull);
    expect(asked, isEmpty);
  });

  testWidgets('the bar above the window has the theme of the app', (tester) async {
    final fake = useFakeSystem();
    await tester.pumpWidget(App(looks: readLooks(const {'theme': 'light'})));
    expect(fake.look, (isDark: false, page: themes['light']!.colours.page));
    await tester.pumpWidget(App(looks: readLooks(const {'theme': 'computer'})));
    binding.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    addTearDown(binding.platformDispatcher.clearPlatformBrightnessTestValue);
    await tester.pump();
    expect(fake.look, (isDark: true, page: themes['dark']!.colours.page));
  });

  test('the look goes to the system as a number', () async {
    final asked = answer((_) => null);
    native
      ..setLook(isDark: true, page: const Color(0xff282828))
      ..setTitle('cafe');
    await pumpEventQueue();
    expect([for (final call in asked) (call.method, '${call.arguments}')], [('look', '[true, 2631720]'), ('title', '[cafe]')]);
  });
}
