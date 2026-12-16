import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/banner/widget/tour_banner.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

const tourBannerSize = Size(390, 76);

void main() {
  group('goldens', () {
    testGoldens(
      'TourBanner light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const TourBanner(),
          surfaceSize: tourBannerSize,
        );
        await screenMatchesGolden('default.light');
      },
    );

    testGoldens(
      'focused light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const TourBanner(),
          surfaceSize: tourBannerSize,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('default.light.focused');
      },
    );

    testGoldens(
      'TourBanner 2x light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const TourBanner(),
          surfaceSize: const Size(390, 208),
          textScaleSize: 2,
        );
        await screenMatchesGolden('default.light.2x');
      },
    );

    testGoldens(
      'TourBanner dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const TourBanner(),
          brightness: Brightness.dark,
          surfaceSize: tourBannerSize,
        );
        await screenMatchesGolden('default.dark');
      },
    );

    testGoldens(
      'focused dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const TourBanner(),
          brightness: Brightness.dark,
          surfaceSize: tourBannerSize,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('default.dark.focused');
      },
    );
  });

  group('widgets', () {
    testWidgets('ltc14 should show the title in the banner', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const TourBanner(),
      );
      final l10n = await TestUtils.englishLocalizations;
      final widgetFinder = find.text(l10n.tourBannerTitle);

      expect(widgetFinder, findsOneWidget);
    });
  });
}
