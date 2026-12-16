import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/usecase/update/observe_version_state_usecase.dart';
import 'package:wallet/src/feature/banner/widget/update_banner.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

const updateBannerSize = Size(380, 80);

void main() {
  Future<void> pumpUpdateBanner(
    WidgetTester tester, {
    required VersionState state,
    Brightness brightness = Brightness.light,
    Size surfaceSize = updateBannerSize,
    double textScaleSize = 1.0,
  }) async {
    await tester.pumpWidgetWithAppWrapper(
      UpdateBanner(versionState: state),
      surfaceSize: surfaceSize,
      brightness: brightness,
      textScaleSize: textScaleSize,
    );
    await tester.pumpAndSettle();
  }

  group('goldens', () {
    testGoldens(
      'VersionStateOk light',
      (tester) async {
        // Should be empty, so drawing it on 1x1 should not throw errors.
        await pumpUpdateBanner(tester, state: VersionStateOk(), surfaceSize: const Size(1, 1));
        await screenMatchesGolden('ok.light');
      },
    );
    testGoldens(
      'VersionStateNotify light',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateNotify());
        await screenMatchesGolden('notify.light');
      },
    );
    testGoldens(
      'VersionStateRecommend light',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateRecommend());
        await screenMatchesGolden('recommend.light');
      },
    );

    testGoldens(
      'VersionStateWarn 2 weeks light',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateWarn(timeUntilBlocked: const Duration(days: 14)));
        await screenMatchesGolden('warn.2_weeks.light');
      },
    );

    testGoldens(
      'VersionStateWarn 2 weeks dark',
      (tester) async {
        await pumpUpdateBanner(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(days: 14)),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('warn.2_weeks.dark');
      },
    );

    testGoldens(
      'VersionStateWarn 3 days light',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateWarn(timeUntilBlocked: const Duration(days: 3)));
        await screenMatchesGolden('warn.3_days.light');
      },
    );

    testGoldens(
      'VersionStateWarn 30 mins light',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateWarn(timeUntilBlocked: const Duration(minutes: 30)));
        await screenMatchesGolden('warn.30_mins.light');
      },
    );

    testGoldens(
      'VersionStateBlock light',
      (tester) async {
        // Should be empty, so drawing it on 1x1 should not throw errors.
        await pumpUpdateBanner(tester, state: VersionStateBlock(), surfaceSize: const Size(1, 1));
        await screenMatchesGolden('blocked.light');
      },
    );

    testGoldens(
      'notify focused light',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateNotify());
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('notify.light.focused');
      },
    );

    testGoldens(
      'focused dark',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateNotify(), brightness: Brightness.dark);
        await screenMatchesGolden('notify.dark');
      },
    );

    testGoldens(
      'notify focused dark',
      (tester) async {
        await pumpUpdateBanner(tester, state: VersionStateNotify(), brightness: Brightness.dark);
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('notify.dark.focused');
      },
    );

    testGoldens(
      'VersionStateWarn 2 hours - 2x dark',
      (tester) async {
        await pumpUpdateBanner(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(hours: 2)),
          textScaleSize: 2,
          brightness: Brightness.dark,
          surfaceSize: const Size(380, 220),
        );
        await screenMatchesGolden('warn.2_hours.dark.2x');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the notify title in the VersionStateNotify banner', (tester) async {
      await pumpUpdateBanner(tester, state: VersionStateNotify());
      final l10n = await TestUtils.englishLocalizations;
      final widgetFinder = find.text(l10n.updateBannerNotifyTitle);

      expect(widgetFinder, findsOneWidget);
    });

    testWidgets('should show the recommend title in the VersionStateRecommend banner', (tester) async {
      await pumpUpdateBanner(tester, state: VersionStateRecommend());
      final l10n = await TestUtils.englishLocalizations;
      final widgetFinder = find.text(l10n.updateBannerRecommendTitle);

      expect(widgetFinder, findsOneWidget);
    });

    testWidgets('should show the warn title in the VersionStateWarn banner', (tester) async {
      await pumpUpdateBanner(tester, state: VersionStateWarn(timeUntilBlocked: const Duration(days: 1)));
      final l10n = await TestUtils.englishLocalizations;
      final widgetFinder = find.text(l10n.updateBannerWarnTitle);

      expect(widgetFinder, findsOneWidget);
    });
  });
}
