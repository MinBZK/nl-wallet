import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/single_child_widget.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:wallet/src/data/store/demo_settings_store.dart';
import 'package:wallet/src/data/store/impl/demo_settings_store_impl.dart';
import 'package:wallet/src/domain/usecase/demo/impl/is_demo_transfer_enabled_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/demo/impl/set_demo_transfer_enabled_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/demo/is_demo_transfer_enabled_usecase.dart';
import 'package:wallet/src/domain/usecase/demo/set_demo_transfer_enabled_usecase.dart';
import 'package:wallet/src/feature/demo/settings/demo_settings_screen.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  late DemoSettingsStore demoSettings;
  late List<SingleChildWidget> demoSettingsProviders;

  setUp(() {
    SharedPreferences.setMockInitialValues({});
    demoSettings = DemoSettingsStoreImpl(SharedPreferences.getInstance);
    demoSettingsProviders = [
      RepositoryProvider<IsDemoTransferEnabledUseCase>(create: (_) => IsDemoTransferEnabledUseCaseImpl(demoSettings)),
      RepositoryProvider<SetDemoTransferEnabledUseCase>(create: (_) => SetDemoTransferEnabledUseCaseImpl(demoSettings)),
    ];
  });

  group('goldens', () {
    testGoldens('DemoSettingsScreen default light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const DemoSettingsScreen(), providers: demoSettingsProviders);

      await screenMatchesGolden('default.light');
    });

    testGoldens('DemoSettingsScreen default 2x light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DemoSettingsScreen(),
        providers: demoSettingsProviders,
        textScaleSize: 2,
      );

      await screenMatchesGolden('default.light.2x');
    });

    testGoldens('DemoSettingsScreen default dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DemoSettingsScreen(),
        providers: demoSettingsProviders,
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );

      await screenMatchesGolden('default.dark.landscape');
    });

    testGoldens('DemoSettingsScreen transfer_enabled light', (tester) async {
      await demoSettings.setEnableTransfer(enabled: true);
      await tester.pumpWidgetWithAppWrapper(const DemoSettingsScreen(), providers: demoSettingsProviders);
      await tester.pumpAndSettle();

      await screenMatchesGolden('transfer_enabled.light');
    });
  });

  group('widget', () {
    test('should register the route as public', () {
      expect(WalletRoutes.allRoutes, contains(WalletRoutes.demoSettingsRoute));
      expect(WalletRoutes.publicRoutes, contains(WalletRoutes.demoSettingsRoute));
    });

    testWidgets('should show the demo settings content', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const DemoSettingsScreen(), providers: demoSettingsProviders);

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.demoSettingsScreenTitle), findsAtLeastNWidgets(1));
      expect(find.text(l10n.demoSettingsScreenDescription), findsOneWidget);
      expect(find.text(l10n.demoSettingsScreenTransferTitle), findsOneWidget);
      expect(find.text(l10n.demoSettingsScreenTransferToggle), findsOneWidget);
    });

    testWidgets('should reflect and update the persisted setting with the transfer switch', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const DemoSettingsScreen(), providers: demoSettingsProviders);

      final toggle = find.byType(Switch);

      expect(tester.widget<Switch>(toggle).value, isFalse);

      await tester.tap(toggle);
      await tester.pumpAndSettle();
      expect(await demoSettings.getEnableTransfer(), isTrue);
      expect(tester.widget<Switch>(toggle).value, isTrue);

      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.demoSettingsScreenTransferToggle));
      await tester.pumpAndSettle();
      expect(await demoSettings.getEnableTransfer(), isFalse);
      expect(tester.widget<Switch>(toggle).value, isFalse);
    });
  });
}
