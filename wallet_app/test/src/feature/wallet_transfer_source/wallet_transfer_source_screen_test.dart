import 'dart:async';
import 'dart:ui';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/configuration/configuration_repository.dart';
import 'package:wallet/src/domain/model/configuration/flutter_app_configuration.dart';
import 'package:wallet/src/domain/model/pid/pid_attestation.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/pin/check_pin_usecase.dart';
import 'package:wallet/src/domain/usecase/transfer/confirm_wallet_transfer_usecase.dart';
import 'package:wallet/src/domain/usecase/version/get_version_string_usecase.dart';
import 'package:wallet/src/feature/wallet_transfer_source/bloc/wallet_transfer_source_bloc.dart';
import 'package:wallet/src/feature/wallet_transfer_source/wallet_transfer_source_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/pin_validation_test_utils.dart';
import '../../test_util/test_utils.dart';

class MockWalletTransferSourceBloc extends MockBloc<WalletTransferSourceEvent, WalletTransferSourceState>
    implements WalletTransferSourceBloc {}

void main() {
  group('goldens', () {
    testGoldens('ltc62 ltc63 WalletTransferInitial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferInitial(),
        ),
      );
      await screenMatchesGolden('wallet_transfer_initial.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferInitial - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferInitial(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_initial.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferLoading light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferLoading(),
        ),
      );
      await screenMatchesGolden('wallet_transfer_loading.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferCancelling light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferCancelling(),
        ),
      );
      await screenMatchesGolden('wallet_transfer_cancelling.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferIntroduction light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferIntroduction(),
        ),
      );
      await screenMatchesGolden('wallet_transfer_introduction.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferConfirmPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferConfirmPin(),
        ),
        providers: [
          RepositoryProvider<ConfirmWalletTransferUseCase>(create: (c) => MockConfirmWalletTransferUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_transfer_confirm_pin.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferTransferring light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferTransferring(),
        ),
        providers: [
          RepositoryProvider<ConfirmWalletTransferUseCase>(create: (c) => MockConfirmWalletTransferUseCase()),
        ],
      );
      await screenMatchesGolden('wallet_transfer_transferring.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferSuccess(),
        ),
      );
      await screenMatchesGolden('wallet_transfer_success.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferStopped light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferStopped(),
        ),
      );
      await screenMatchesGolden('wallet_transfer_stopped.light');
    });

    testGoldens('ltc62 ltc63 WalletTransferStopped - PinRecovery light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferStopped(reason: .pinRecovery),
        ),
      );
      await screenMatchesGolden('wallet_transfer_stopped_for_pin_recovery.light');
    });

    testGoldens('ltc62 ltc63 WalletTransferGenericError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferError(GenericError('generic_error', sourceError: 'mockError')),
        ),
      );
      await screenMatchesGolden('wallet_transfer_generic_error.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferNetworkError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferError(NetworkError(hasInternet: false, sourceError: 'mockNetworkError')),
        ),
      );
      await screenMatchesGolden('wallet_transfer_network_error.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferSessionExpired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferError(SessionError(state: SessionState.expired, sourceError: 'sessionError')),
        ),
      );
      await screenMatchesGolden('wallet_transfer_session_expired.light');
    });
    testGoldens('ltc62 ltc63 WalletTransferFailed light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferFailed(GenericError('failed', sourceError: 'failedError')),
        ),
      );
      await screenMatchesGolden('wallet_transfer_failed.light');
    });

    testGoldens('ltc62 ltc63 WalletTransferFailed - See Details light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferFailed(GenericError('failed', sourceError: 'failedError')),
        ),
        providers: [
          RepositoryProvider<ConfigurationRepository>(
            create: (c) {
              final mock = MockConfigurationRepository();
              when(mock.observeAppConfiguration).thenAnswer(
                (_) => Stream.value(
                  const FlutterAppConfiguration(
                    backgroundLockTimeout: Duration.zero,
                    idleLockTimeout: Duration.zero,
                    idleWarningTimeout: Duration.zero,
                    staticAssetsBaseUrl: 'https://example.org/',
                    pidAttestations: [PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
                    maintenanceWindow: null,
                    version: '1337',
                    environment: 'test',
                  ),
                ),
              );
              return mock;
            },
          ),
          RepositoryProvider<GetVersionStringUseCase>(
            create: (c) {
              final mock = MockGetVersionStringUseCase();
              when(mock.invoke()).thenAnswer((_) async => const Result.success('0.1.2'));
              return mock;
            },
          ),
        ],
      );
      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.generalShowDetailsCta));
      await tester.pumpAndSettle();

      await screenMatchesGolden('wallet_transfer_failed.detail_sheet.light');
    });

    testGoldens('ltc62 ltc63 WalletTransferLoading - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferLoading(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_loading.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferIntroduction - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferIntroduction(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_introduction.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferConfirmPin - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferConfirmPin(),
        ),
        providers: [
          RepositoryProvider<ConfirmWalletTransferUseCase>(create: (c) => MockConfirmWalletTransferUseCase()),
        ],
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_confirm_pin.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferTransferring - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferTransferring(),
        ),
        providers: [
          RepositoryProvider<ConfirmWalletTransferUseCase>(create: (c) => MockConfirmWalletTransferUseCase()),
        ],
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_transferring.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferSuccess - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferSuccess(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_success.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferStopped - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferStopped(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_stopped.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferGenericError - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferError(GenericError('generic_error', sourceError: 'mockError')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_generic_error.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferNetworkError - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferError(NetworkError(hasInternet: false, sourceError: 'mockNetworkError')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_network_error.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferSessionExpired - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferError(SessionError(state: SessionState.expired, sourceError: 'sessionError')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_session_expired.dark.landscape');
    });
    testGoldens('ltc62 ltc63 WalletTransferFailed - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          MockWalletTransferSourceBloc(),
          const WalletTransferFailed(GenericError('failed', sourceError: 'failedError')),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('wallet_transfer_failed.dark.landscape');
    });
  });

  testGoldens('ltc62 ltc63 WalletTransferTransferring - Stop Sheet light', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
        MockWalletTransferSourceBloc(),
        const WalletTransferTransferring(),
      ),
      providers: [RepositoryProvider<ConfirmWalletTransferUseCase>(create: (c) => MockConfirmWalletTransferUseCase())],
    );

    final l10n = await TestUtils.englishLocalizations;
    await tester.tap(find.text(l10n.generalStop));
    await tester.pumpAndSettle();

    await screenMatchesGolden('wallet_transfer_transferring.stop_sheet.light');
  });

  testGoldens('ltc62 ltc63 WalletTransferTransferring - Pin Recovery Stop Sheet light', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
        MockWalletTransferSourceBloc(),
        const WalletTransferConfirmPin(),
      ),
      providers: [RepositoryProvider<ConfirmWalletTransferUseCase>(create: (c) => MockConfirmWalletTransferUseCase())],
    );

    final l10n = await TestUtils.englishLocalizations;
    await tester.tap(find.text(l10n.pinScreenForgotPinCta));
    await tester.pumpAndSettle();

    await screenMatchesGolden('wallet_transfer_confirm_pin.forgot_pin_stop_sheet.light');
  });

  group('pin validation', () {
    testWidgets('should prevent navigating back while the transfer is being confirmed', (tester) async {
      provideDummy<Result<void>>(const Result.success(null));
      final useCase = MockConfirmWalletTransferUseCase();
      final completer = Completer<Result<void>>();
      when(useCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockWalletTransferSourceBloc();
      await tester.pumpWidgetWithAppWrapper(
        const WalletTransferSourceScreen().withState<WalletTransferSourceBloc, WalletTransferSourceState>(
          bloc,
          const WalletTransferConfirmPin(),
        ),
        providers: [RepositoryProvider<ConfirmWalletTransferUseCase>.value(value: useCase)],
      );

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const WalletTransferBackPressedEvent(),
        completeValidation: () async => completer.complete(const Result.success(null)),
      );
    });
  });
}
