import 'dart:async';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/data/store/impl/active_localization_delegate.dart';

void main() {
  late ActiveLocalizationDelegate delegate;

  setUp(() {
    delegate = ActiveLocalizationDelegate();
  });

  test('should not reload on delegate', () async {
    expect(delegate.shouldReload(ActiveLocalizationDelegate()), isFalse);
  });

  test('should default the provided locale to english', () async {
    expect(delegate.activeLocale.languageCode, 'en');
  });

  test('should emit a different language as the new activeLocale when notified about it', () async {
    await delegate.load(const Locale('nl'));
    expect(delegate.activeLocale.languageCode, 'nl');
  });

  test('should provide new locales on the stream when they are loaded', () async {
    unawaited(
      expectLater(
        delegate.observe(),
        emitsInOrder(
          [
            const Locale('en'),
            const Locale('nl'),
            const Locale('de'),
          ],
        ),
      ),
    );
    await delegate.load(const Locale('nl'));
    await delegate.load(const Locale('de'));
  });
}
