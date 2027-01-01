import 'dart:io';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/frame.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/system/address.dart';
import 'package:cakrawala_app/system/larger.dart';
import 'package:cakrawala_app/system/system.dart';
import 'package:flutter/foundation.dart';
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

  test('only web pages get to the browser', () {
    for (final good in [
      'https://example.com', 'https://example.com/a?b=c&d=%20#e', 'https://example.com:8443/', 'https://a-b.example.com/~me/(x)', 'https://[::1]/', 'http://example.com/a', "https://example.com/it's",
    ]) {
      expect(webAddress(good), good);
    }
    expect(webAddress('HTTPS://Example.com/A'), 'https://example.com/A');
    expect(webAddress('https://example.com/ä'), 'https://example.com/%C3%A4');
    for (final bad in [
      '', 'example.com', 'http://', 'http://a:b@c.de', 'file:///etc/passwd', 'javascript:alert(1)', 'mailto:a@b.c', 'ms-settings:', 'https:', 'https://', 'https:///a', 'https:example.com',
      ' https://example.com', 'https://example.com/ --new-window', 'https://example.com\n', 'https://example.com/\x00', r'https://example.com\@other.com', 'https://bank.com@other.com', 'https://a:b@c.de',
      '--help', 'https://example.com" & calc', r'\\other\share', r'C:\Windows\System32\calc.exe', 'https://${'a' * 2000}.com',
    ]) {
      expect(webAddress(bad), isNull, reason: bad);
    }
  });

  test('what is refused never reaches the system', () async {
    final asked = answer((_) => null);
    await expectLater(native.openAddress('mailto:a@b.c'), refuses('bad_address'));
    for (final other in ['http://127.0.0.1:80@example.com/a', 'http://127.0.0.1.example.com/a', 'https://127.0.0.1:80/a', 'http://127.0.0.1:80/a?b', 'http://127.0.0.1:80/a b']) {
      await expectLater(native.openOurs(other), refuses('bad_address'));
    }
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

  test('a file that breaks off leaves nothing behind, and what was there stays', () async {
    final path = at('sales.csv');
    List<String> names() => [for (final one in folder.listSync()) one.path.split(Platform.pathSeparator).last]..sort();
    File(path).writeAsStringSync('before');
    Stream<List<int>> breaking(Object why) async* {
      yield [1, 2];
      await Future<void>.delayed(const Duration(milliseconds: 5));
      // While it is written, it has another name.
      expect(names(), hasLength(2));
      expect(File(path).readAsStringSync(), 'before');
      throw why;
    }

    for (final (why, no) in [(const HttpException('closed'), 'broke_off'), (const Refusal('stranger', 'It ended'), 'stranger')]) {
      await expectLater(native.writeFile(path, breaking(why)), refuses(no));
      expect(names(), ['sales.csv']);
      expect(File(path).readAsStringSync(), 'before');
    }
    await expectLater(native.writeFile(path, breaking(const Aborted())), throwsA(isA<Aborted>()));
    expect(names(), ['sales.csv']);
    await native.writeFile(path, Stream.fromIterable([[97], [98, 99]]));
    expect(names(), ['sales.csv']);
    expect(File(path).readAsStringSync(), 'abc');
    // A folder has this name.
    Directory(at('folder.csv')).createSync();
    await expectLater(native.writeFile(at('folder.csv'), Stream.value([1])), refuses('not_saved'));
    expect(names(), ['folder.csv', 'sales.csv']);
  });

  // A project of a stranger can bring one that leads to a file of the user, and the dialog names only the link.
  test('a link gives way to the file, and what it led to stays', () async {
    File(at('real.csv')).writeAsStringSync('before');
    Link(at('link.csv')).createSync(at('real.csv'));
    await native.writeFile(at('link.csv'), Stream.value([97]));
    expect(FileSystemEntity.isLinkSync(at('link.csv')), isFalse);
    expect(File(at('link.csv')).readAsStringSync(), 'a');
    expect(File(at('real.csv')).readAsStringSync(), 'before');
  }, skip: Platform.isWindows ? 'only an administrator can make links there' : false);

  test('a picture goes to the clipboard as a PNG', () async {
    final asked = answer((_) => null), png = Uint8List.fromList([1]);
    await native.copyPicture(png);
    expect(asked, [isMethodCall('copy', arguments: [png])]);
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

  test('linux keeps the words that were marked last, and no other system is asked', () async {
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final asked = answer((call) => call.method == 'marked' ? 'one two' : null);
    for (final other in [TargetPlatform.windows, TargetPlatform.macOS]) {
      debugDefaultTargetPlatformOverride = other;
      native.keepMarked('one');
      expect(await native.marked(), isNull);
    }
    expect(asked, isEmpty);
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    native.keepMarked('one');
    expect(await native.marked(), 'one two');
    expect(asked, [isMethodCall('mark', arguments: ['one']), isMethodCall('marked', arguments: [])]);
  });

  test('data is one file of any kind, and nobody reads it here', () async {
    final asked = answer((_) => '/a/big.bam');
    expect(await native.chooseData('Begin with a file'), '/a/big.bam');
    expect(asked.single, isMethodCall('data', arguments: ['Begin with a file']));
  });

  test('several pictures are chosen at once, and only pictures', () async {
    List<Object?>? choice;
    final asked = answer((_) => choice);
    expect(await native.choosePictures('Add pictures'), isNull);
    expect(asked.single, isMethodCall('pictures', arguments: ['Add pictures', ['png', 'jpg', 'jpeg', 'gif', 'webp']]));
    File(at('a.png')).writeAsBytesSync([1]);
    File(at('b b.JPG')).writeAsBytesSync([2, 3]);
    choice = [at('a.png'), at('b b.JPG')];
    expect(await native.choosePictures('Add'), [[1], [2, 3]]);
    File(at('c.svg')).writeAsStringSync('<svg/>');
    Directory(at('d.png')).createSync();
    for (final no in ['c.svg', 'd.png', 'none.png']) {
      choice = [at('a.png'), at(no)];
      await expectLater(native.choosePictures('Add'), throwsA(isA<Refusal>().having((it) => it.message, 'words', startsWith('$no is no picture'))));
    }
  });

  test('a picture that the core does not take is not read, and not too much at once', () async {
    void make(String name, int size) => File(at(name)).openSync(mode: FileMode.write)
      ..truncateSync(size)
      ..closeSync();
    const full = 20 * 1024 * 1024;
    make('full.png', full);
    make('long.png', full + 1);
    expect(await readPictures([at('full.png')]), hasLength(1));
    await expectLater(readPictures([at('long.png')]), refuses('too_large'));
    await expectLater(readPictures([for (var i = 0; i < 11; i++) at('full.png')]), refuses('too_large'));
  });

  test('files that are dragged into the window say where, and are read when somebody wants them', () async {
    File(at('a.png')).writeAsBytesSync([1]);
    final drops = <Drop>[], hearing = native.dropped.listen(drops.add);
    addTearDown(hearing.cancel);
    Future<void> drop(List<String> paths) => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.handlePlatformMessage(
      _channel.name, const StandardMethodCodec().encodeMethodCall(MethodCall('dropped', [12.5, 30.0, paths])), null);
    await drop([at('a.png')]);
    await drop([]);
    await drop([at('none.txt')]);
    expect(drops, hasLength(2));
    expect(drops.first.at, const Offset(12.5, 30));
    expect(await drops.first.pictures(), [[1]]);
    await expectLater(drops.last.pictures(), refuses('no_picture'));
    larger.value = 1.25;
    addTearDown(() => larger.value = 1);
    await drop([at('a.png')]);
    expect(drops.last.at, const Offset(10, 24));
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

  test('where the window can be taken goes to the system in the points of the screen, and its answers come back', () async {
    final asked = answer((_) => null);
    larger.value = 1.5;
    addTearDown(() => larger.value = 1);
    native
      ..setFrame(const [Rect.fromLTRB(0, 0, 10, 8), Rect.fromLTRB(20, 8, 30, 42)], full: const Rect.fromLTRB(40, 0, 60, 34))
      ..setFrame(const [])
      ..toggleFull()
      ..minimize()
      ..close();
    await pumpEventQueue();
    expect([for (final call in asked) (call.method, '${call.arguments}')], [
      ('frame', '[[0.0, 0.0, 15.0, 12.0, 30.0, 12.0, 45.0, 63.0], [60.0, 0.0, 90.0, 51.0]]'), ('frame', '[[], null]'), ('toggle', '[]'), ('minimize', '[]'), ('close', '[]'),
    ]);
    expect(native.isFull.value, isFalse);
    await binding.defaultBinaryMessenger.handlePlatformMessage(_channel.name, const StandardMethodCodec().encodeMethodCall(const MethodCall('full', [true])), null);
    expect(native.isFull.value, isTrue);
  });
}
