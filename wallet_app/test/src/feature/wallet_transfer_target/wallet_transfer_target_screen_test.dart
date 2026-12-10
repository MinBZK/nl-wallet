import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/wallet/observe_wallet_locked_usecase.dart';
import 'package:wallet/src/feature/wallet_transfer_target/bloc/wallet_transfer_target_bloc.dart';
import 'package:wallet/src/feature/wallet_transfer_target/wallet_transfer_target_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

class MockWalletTransferTargetBloc extends MockBloc<WalletTransferTargetEvent, WalletTransferTargetState>
    implements WalletTransferTargetBloc {}

const _testQrData =
    'Lorem ipsum dolor sit amet, consectetur adipiscing elit, '
    'sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.';

void main() {
  group('goldens', () {
    testGoldens('ltc61 ltc64 WalletTransferIntroduction light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferIntroduction(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_introduction.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferIntroduction - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferIntroduction(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_introduction.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferIntroduction - opt out dialog light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferIntroduction(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );

      // Tap the opt out button
      await tester.tap(find.textContaining('No, create a new'));
      await tester.pumpAndSettle();

      await screenMatchesGolden('wallet_transfer_introduction.opt_out_dialog.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferLoadingQrData light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferLoadingQrData(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_loading_qr_data.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferLoadingQrData - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferLoadingQrData(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_loading_qr_data.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferAwaitingQrScan light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferAwaitingQrScan(_testQrData),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await TestUtils.preCacheWalletLogoForQrImageView(tester);

      await screenMatchesGolden('wallet_transfer_awaiting_qr_scan.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferAwaitingQrScan - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferAwaitingQrScan(_testQrData),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await TestUtils.preCacheWalletLogoForQrImageView(tester);

      await screenMatchesGolden('wallet_transfer_awaiting_qr_scan.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferAwaitingQrScan - dialog light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferAwaitingQrScan(_testQrData),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await TestUtils.preCacheWalletLogoForQrImageView(tester);

      // Tap the show dialog button
      await tester.tap(find.textContaining('Center QR'));
      await tester.pumpAndSettle();

      await screenMatchesGolden('wallet_transfer_awaiting_qr_scan.dialog.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferAwaitingQrScan - dialog - tablet light', (tester) async {
      // Extra test on tablet form factor to verify size/orientation based QR widget scaling.
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferAwaitingQrScan(_testQrData),
        ),
        surfaceSize: const Size(834, 1194),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await TestUtils.preCacheWalletLogoForQrImageView(tester);

      // Tap the show dialog button
      await tester.tap(find.textContaining('Center QR'));
      await tester.pumpAndSettle();

      await screenMatchesGolden('wallet_transfer_awaiting_qr_scan.dialog.light.tablet');
    });

    testGoldens('ltc61 ltc64 WalletTransferAwaitingQrScan - dialog - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferAwaitingQrScan(_testQrData),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await TestUtils.preCacheWalletLogoForQrImageView(tester);

      // Tap the show dialog button
      await tester.tap(find.textContaining('Center QR'));
      await tester.pumpAndSettle();

      await screenMatchesGolden('wallet_transfer_awaiting_qr_scan.dialog.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferAwaitingConfirmation light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferAwaitingConfirmation(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_awaiting_confirmation.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferAwaitingConfirmation - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferAwaitingConfirmation(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_awaiting_confirmation.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferTransferring light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferTransferring(isReceiving: true),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_transferring.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferTransferring - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferTransferring(isReceiving: false),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_transferring.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferTransferring - stop sheet light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferTransferring(isReceiving: true),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      // Tap the stop button in the AppBar
      await tester.tap(find.byIcon(Icons.block_flipped).first);
      await tester.pumpAndSettle();

      await screenMatchesGolden('wallet_transfer_transferring_stop_sheet.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferTransferring - stop sheet - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferTransferring(isReceiving: false),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      // Tap the stop button in the AppBar
      await tester.tap(find.byIcon(Icons.block_flipped).first);
      await tester.pumpAndSettle();

      await screenMatchesGolden('wallet_transfer_transferring_stop_sheet.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferSuccess(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_success.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferSuccess - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferSuccess(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_success.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferFailed light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferFailed(GenericError('failed', sourceError: 'failedError')),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_failed.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferFailed - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferFailed(GenericError('failed', sourceError: 'failedError')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_failed.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferStopped light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferStopped(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_stopped.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferStopped - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferStopped(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_stopped.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferGenericError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferError(GenericError('generic_error', sourceError: 'mockError')),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_generic_error.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferGenericError - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferError(GenericError('generic_error', sourceError: 'mockError')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_generic_error.dark.landscape');
    });

    testGoldens('ltc61 ltc64 WalletTransferSessionExpired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferError(SessionError(state: SessionState.expired, sourceError: 'sessionError')),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_session_expired.light');
    });

    testGoldens('ltc61 ltc64 WalletTransferSessionExpired - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferTargetScreen().withState<WalletTransferTargetBloc, WalletTransferTargetState>(
          MockWalletTransferTargetBloc(),
          const WalletTransferError(SessionError(state: SessionState.expired, sourceError: 'sessionError')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('wallet_transfer_session_expired.dark.landscape');
    });
  });
}
