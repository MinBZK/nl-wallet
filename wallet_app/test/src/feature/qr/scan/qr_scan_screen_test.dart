import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/services.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/service/navigation_service.dart';
import 'package:wallet/src/domain/model/navigation/navigation_request.dart';
import 'package:wallet/src/feature/common/widget/button/bottom_back_button.dart';
import 'package:wallet/src/feature/qr/scan/bloc/qr_scan_bloc.dart';
import 'package:wallet/src/feature/qr/scan/qr_scan_screen.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mocks.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

class MockQrScanBloc extends MockBloc<QrScanEvent, QrScanState> implements QrScanBloc {}

void main() {
  setUp(() {
    final dummyChannels = [
      'dev.steenbakker.mobile_scanner/scanner/method',
      'dev.steenbakker.mobile_scanner/scanner/event',
      'dev.steenbakker.mobile_scanner/scanner/deviceOrientation',
    ];
    for (final channel in dummyChannels) {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
        MethodChannel(channel),
        (MethodCall methodCall) async => null,
      );
    }
  });

  group('goldens', () {
    testGoldens('ltc7 ltc16 ltc19 QrScanInitial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          QrScanInitial(),
        ),
      );
      await screenMatchesGolden('qr_scan_initial.light');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanFailure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          QrScanFailure(),
        ),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('qr_scan_failure.light');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanNoPermission light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanNoPermission(permanentlyDenied: true),
        ),
      );
      await screenMatchesGolden('qr_scan_no_permission.light');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanNoPermission dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanNoPermission(permanentlyDenied: true),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('qr_scan_no_permission.dark');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanNoPermission light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanNoPermission(permanentlyDenied: true),
        ),
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('qr_scan_no_permission.light.landscape');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanScanning light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          QrScanScanning(),
        ),
      );
      await screenMatchesGolden('qr_scan_scanning.light');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanSuccess(GenericNavigationRequest('/')),
        ),
        providers: [RepositoryProvider<NavigationService>(create: (c) => MockNavigationService())],
      );
      await screenMatchesGolden('qr_scan_success.light');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanScanning dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanSuccess(GenericNavigationRequest('/')),
        ),
        brightness: Brightness.dark,
        providers: [RepositoryProvider<NavigationService>(create: (c) => MockNavigationService())],
      );
      await screenMatchesGolden('qr_scan_success.dark');
    });

    testGoldens('ltc7 ltc16 ltc19 QrScanLoading light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanLoading(),
        ),
      );
      await screenMatchesGolden('qr_scan_loading.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc7 ltc16 ltc19 should show the back button', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanLoading(),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.generalBottomBackCta), findsOneWidget);
    });

    testWidgets('ltc7 ltc16 ltc19 should show a single back button in the no permission state', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen().withState<QrScanBloc, QrScanState>(
          MockQrScanBloc(),
          const QrScanNoPermission(permanentlyDenied: false),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.byType(BottomBackButton), findsNothing);
      expect(find.text(l10n.generalBottomBackCta), findsOneWidget);
    });

    testWidgets('ltc7 ltc16 ltc19 should delegate navigation to the navigation service', (tester) async {
      final NavigationService mockNavigationService = MockNavigationService();
      await tester.pumpWidgetWithAppWrapper(
        const QrScanScreen()
            .withState<QrScanBloc, QrScanState>(
              MockQrScanBloc(),
              const QrScanSuccess(GenericNavigationRequest('/issuance')),
            )
            .withDependency((context) => mockNavigationService),
      );
      await tester.pumpAndSettle();

      verify(mockNavigationService.handleNavigationRequest(const GenericNavigationRequest('/issuance'))).called(1);
    });
  });
}
