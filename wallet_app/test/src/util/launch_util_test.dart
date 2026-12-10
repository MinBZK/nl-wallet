import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/util/launch_util.dart';

const kUrlLauncherMethodChannel = MethodChannel('plugins.flutter.io/url_launcher');

void main() {
  setUp(() async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
      kUrlLauncherMethodChannel,
      (MethodCall methodCall) async {
        final url = (methodCall.arguments as Map<Object?, Object?>)['url'];
        if (url == 'https://example.org/valid') return true;
        throw UnsupportedError('url not supported: $url');
      },
    );
  });

  tearDown(() async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
      kUrlLauncherMethodChannel,
      null,
    );
  });

  test('should not throw when launchUrlStringCatching receives an invalid url', () async {
    final result = await launchUrlStringCatching('::Not valid URI::');
    expect(result, isFalse);
  });

  test('should return true from launchUrlStringCatching for a valid uri', () async {
    final result = await launchUrlStringCatching('https://example.org/valid');
    expect(result, isTrue);
  });

  test('should return true from launchUriCatching for a valid uri', () async {
    final result = await launchUriCatching(Uri.parse('https://example.org/valid'));
    expect(result, isTrue);
  });
}
