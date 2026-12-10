import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/configuration/maintenance_window.dart';
import 'package:wallet/src/feature/common/widget/text/body_text.dart';
import 'package:wallet/src/feature/maintenance/maintenance_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('MaintenanceScreen - Single day light', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 10, 30)), () async {
        final now = clock.now();
        final maintenance = MaintenanceWindow(
          startDateTime: now,
          endDateTime: now.add(const Duration(hours: 2)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
        );
        await screenMatchesGolden('single_day.light');
      });
    });

    testGoldens('MaintenanceScreen - Single day dark', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 10, 30)), () async {
        final now = clock.now();
        final maintenance = MaintenanceWindow(
          startDateTime: now,
          endDateTime: now.add(const Duration(hours: 2)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('single_day.dark');
      });
    });

    testGoldens('MaintenanceScreen - Single day light - landscape', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 10, 30)), () async {
        final now = clock.now();
        final maintenance = MaintenanceWindow(
          startDateTime: now,
          endDateTime: now.add(const Duration(hours: 2)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          surfaceSize: iphoneXSizeLandscape,
        );
        await screenMatchesGolden('single_day.light.landscape');
      });
    });

    testGoldens('MaintenanceScreen - Single day dark - landscape', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 10, 30)), () async {
        final now = clock.now();
        final maintenance = MaintenanceWindow(
          startDateTime: now,
          endDateTime: now.add(const Duration(hours: 2)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          brightness: Brightness.dark,
          surfaceSize: iphoneXSizeLandscape,
        );
        await screenMatchesGolden('single_day.dark.landscape');
      });
    });

    testGoldens('MaintenanceScreen - Single day - 1.3x light', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 10, 30)), () async {
        final now = clock.now();
        final maintenance = MaintenanceWindow(
          startDateTime: now,
          endDateTime: now.add(const Duration(hours: 2)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          textScaleSize: 1.3,
        );
        await screenMatchesGolden('single_day.light.1_3x');
      });
    });

    testGoldens('MaintenanceScreen - Multi day (Overnight) light', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 22, 00)), () async {
        final today = clock.now();
        final tomorrow = today.add(const Duration(days: 1));
        final maintenance = MaintenanceWindow(
          startDateTime: today.add(const Duration(hours: 2)),
          endDateTime: tomorrow.add(const Duration(hours: 4)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
        );
        await screenMatchesGolden('multi_day.light');
      });
    });

    testGoldens('MaintenanceScreen - Multi day (Overnight) dark', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 22, 00)), () async {
        final today = clock.now();
        final tomorrow = today.add(const Duration(days: 1));
        final maintenance = MaintenanceWindow(
          startDateTime: today.add(const Duration(hours: 2)),
          endDateTime: tomorrow.add(const Duration(hours: 4)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('multi_day.dark');
      });
    });

    testGoldens('MaintenanceScreen - Multi day (Overnight) light - landscape', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 22, 00)), () async {
        final today = clock.now();
        final tomorrow = today.add(const Duration(days: 1));
        final maintenance = MaintenanceWindow(
          startDateTime: today.add(const Duration(hours: 2)),
          endDateTime: tomorrow.add(const Duration(hours: 4)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          surfaceSize: iphoneXSizeLandscape,
        );
        await screenMatchesGolden('multi_day.light.landscape');
      });
    });

    testGoldens('MaintenanceScreen - Multi day (Overnight) dark - landscape', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 22, 00)), () async {
        final today = clock.now();
        final tomorrow = today.add(const Duration(days: 1));
        final maintenance = MaintenanceWindow(
          startDateTime: today.add(const Duration(hours: 2)),
          endDateTime: tomorrow.add(const Duration(hours: 4)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          brightness: Brightness.dark,
          surfaceSize: iphoneXSizeLandscape,
        );
        await screenMatchesGolden('multi_day.dark.landscape');
      });
    });

    testGoldens('MaintenanceScreen - Multi day (Overnight) - 1.3x light', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 22, 00)), () async {
        final today = clock.now();
        final tomorrow = today.add(const Duration(days: 1));
        final maintenance = MaintenanceWindow(
          startDateTime: today.add(const Duration(hours: 2)),
          endDateTime: tomorrow.add(const Duration(hours: 4)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
          textScaleSize: 1.3,
        );
        await screenMatchesGolden('multi_day.light.1_3x');
      });
    });
  });

  group('widgets', () {
    testWidgets('should display the title', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 10, 30)), () async {
        final now = clock.now();
        final maintenance = MaintenanceWindow(
          startDateTime: now,
          endDateTime: now.add(const Duration(hours: 2)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
        );

        final l10n = await TestUtils.englishLocalizations;
        expect(find.text(l10n.maintenanceScreenHeadline), findsWidgets);
      });
    });

    testWidgets('should display the description for single day maintenance', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 10, 30)), () async {
        final now = clock.now();
        final maintenance = MaintenanceWindow(
          startDateTime: now,
          endDateTime: now.add(const Duration(hours: 2)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
        );

        expect(find.byType(BodyText), findsWidgets);
      });
    });

    testWidgets('should display the description for multi-day maintenance', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 15, 22, 00)), () async {
        final today = clock.now();
        final tomorrow = today.add(const Duration(days: 1));
        final maintenance = MaintenanceWindow(
          startDateTime: today.add(const Duration(hours: 2)),
          endDateTime: tomorrow.add(const Duration(hours: 4)),
        );

        await tester.pumpWidgetWithAppWrapper(
          MaintenanceScreen(maintenanceWindow: maintenance),
        );

        expect(find.byType(BodyText), findsWidgets);
      });
    });
  });
}
