import 'package:clock/clock.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/l10n/generated/app_localizations.dart';
import 'package:wallet/src/feature/pin_timeout/argument/pin_timeout_screen_argument.dart';
import 'package:wallet/src/feature/pin_timeout/pin_timeout_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('ltc48 PinTimeoutScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final expiryTime = clock.now().add(const Duration(seconds: 15, milliseconds: 500));
            return PinTimeoutScreen(expiryTime: expiryTime);
          },
        ),
      );
      await screenMatchesGolden('default.light');
    });

    testGoldens('ltc48 PinTimeoutScreen light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final expiryTime = clock.now().add(const Duration(seconds: 15, milliseconds: 500));
            return PinTimeoutScreen(expiryTime: expiryTime);
          },
        ),
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('default.light.landscape');
    });

    testGoldens('ltc48 PinTimeoutScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            final expiryTime = clock.now().add(const Duration(seconds: 15, milliseconds: 500));
            return PinTimeoutScreen(expiryTime: expiryTime);
          },
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('default.dark');
    });
  });

  group('widgets', () {
    testWidgets('ltc48 should render the expected text in PinTimeoutScreen', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinTimeoutScreen(
          expiryTime: clock.now().add(const Duration(seconds: 5)),
        ),
      );

      final AppLocalizations locale = await TestUtils.englishLocalizations;
      final headlineFinder = find.textContaining(locale.pinTimeoutScreenHeadline, findRichText: true);
      final ctaFinder = find.textContaining(locale.pinTimeoutScreenForgotPinCta, findRichText: true);

      expect(headlineFinder, findsOneWidget);
      expect(ctaFinder, findsOneWidget);
    });

    testWidgets('ltc48 should call onExpire', (tester) async {
      bool isCalled = false;

      // Provide an expiryTime in the past, causing the callback to trigger asap
      await tester.pumpWidgetWithAppWrapper(
        PinTimeoutScreen(
          expiryTime: clock.now().subtract(const Duration(seconds: 1)),
          onExpire: () => isCalled = true,
        ),
      );

      // Advance the timer so that expiry will be checked
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpAndSettle();

      // Verify callback is executed
      expect(isCalled, isTrue);
    });
  });

  group('PinTimeoutScreenArgument', () {
    test('should (de)serialize the argument through the getArgument method', () {
      final expiry = DateTime(2020);
      final input = PinTimeoutScreenArgument(expiryTime: expiry);
      final result = PinTimeoutScreen.getArgument(RouteSettings(arguments: input.toMap()));

      expect(result, input);
    });

    test('should throw on getArgument for invalid input', () {
      expect(() => PinTimeoutScreen.getArgument(const RouteSettings(arguments: 1)), throwsA(isA<UnsupportedError>()));
    });
  });
}
