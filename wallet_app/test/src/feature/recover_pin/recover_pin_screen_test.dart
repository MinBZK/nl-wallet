import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/wallet/observe_wallet_locked_usecase.dart';
import 'package:wallet/src/feature/common/widget/button/icon/close_icon_button.dart';
import 'package:wallet/src/feature/recover_pin/bloc/recover_pin_bloc.dart';
import 'package:wallet/src/feature/recover_pin/recover_pin_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.mocks.dart';
import '../../test_util/golden_utils.dart';

class MockRecoverPinBloc extends MockBloc<RecoverPinEvent, RecoverPinState> implements RecoverPinBloc {}

class RecordingRecoverPinBloc extends MockRecoverPinBloc {
  final events = <RecoverPinEvent>[];

  @override
  void add(RecoverPinEvent event) => events.add(event);
}

void main() {
  const String mockAuthUrl = 'https://mock.auth.url';
  const GenericError mockError = GenericError('test', sourceError: 'test error');
  const NetworkError mockNetworkErrorNoInternet = NetworkError(hasInternet: false, sourceError: 'test error');
  const NetworkError mockNetworkErrorWithInternet = NetworkError(hasInternet: true, sourceError: 'test error');
  const SessionError mockSessionError = SessionError(state: SessionState.expired, sourceError: 'test error');
  const ValidatePinError mockValidatePinError = ValidatePinError(PinValidationError.other, sourceError: 'test error');

  group('goldens', () {
    testGoldens('ltc41 RecoverPinInitial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinInitial(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('initial.light');
    });

    testGoldens('ltc41 RecoverPinInitial - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinInitial(),
        ),
        brightness: Brightness.dark,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('initial.dark');
    });

    testGoldens('ltc41 RecoverPinLoadingDigidUrl light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinLoadingDigidUrl(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('loading_digid_url.light');
    });

    testGoldens('ltc41 RecoverPinAwaitingDigidAuthentication light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinAwaitingDigidAuthentication(mockAuthUrl),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('awaiting_digid_authentication.light');
    });

    testGoldens('ltc41 RecoverPinVerifyingDigidAuthentication light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinVerifyingDigidAuthentication(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('verifying_digid_authentication.light');
    });

    testGoldens('ltc41 RecoverPinDigidMismatch light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinDigidMismatch(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('digid_mismatch.light');
    });

    testGoldens('ltc41 RecoverPinStopped light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinStopped(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('stopped.light');
    });

    testGoldens('RecoverPinDigidVerified light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinDigidVerified(authUrl: mockAuthUrl),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('digid_verified.light');
    });

    testGoldens('RecoverPinDigidVerified dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinDigidVerified(authUrl: mockAuthUrl),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('digid_verified.dark.landscape');
    });

    testGoldens('ltc41 RecoverPinChooseNewPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinChooseNewPin(authUrl: mockAuthUrl, pin: '1234'),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('choose_new_pin.light');
    });

    testGoldens('ltc41 RecoverPinConfirmNewPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinConfirmNewPin(authUrl: mockAuthUrl, selectedPin: '123456', pin: '12', isRetrying: false),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('confirm_new_pin.light');
    });

    testGoldens('ltc41 RecoverPinConfirmNewPin -> StopSheet dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinConfirmNewPin(authUrl: mockAuthUrl, selectedPin: '123456', pin: '12', isRetrying: false),
        ),
        brightness: Brightness.dark,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );

      // Tap the close button to spawn the stop sheet
      await tester.tap(find.byKey(kCloseIconButtonKey));
      await tester.pumpAndSettle();

      await screenMatchesGolden('confirm_new_pin.stop_sheet.dark');
    });

    testGoldens('ltc41 RecoverPinConfirmNewPin - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinConfirmNewPin(authUrl: mockAuthUrl, selectedPin: '123456', pin: '12345', isRetrying: false),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('confirm_new_pin.dark.landscape');
    });

    testGoldens('ltc41 RecoverPinUpdatingPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinUpdatingPin(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('updating_pin.light');
    });

    testGoldens('ltc41 RecoverPinSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinSuccess(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc41 RecoverPinSelectPinFailed light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinSelectPinFailed(error: mockValidatePinError),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('select_pin_failed.light');
    });

    testGoldens('ltc41 RecoverPinConfirmPinFailed light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinConfirmPinFailed(error: mockError),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('confirm_pin_failed.light');
    });

    testGoldens('ltc41 RecoverPinConfirmPinFailed - Retry dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinConfirmPinFailed(error: mockError, canRetry: false),
        ),
        brightness: Brightness.dark,
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('confirm_pin_failed.retry.dark');
    });

    testGoldens('ltc41 RecoverPinDigidFailure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinDigidFailure(error: mockError),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('digid_failure.light');
    });

    testGoldens('ltc41 RecoverPinDigidLoginCancelled light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinDigidLoginCancelled(),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('digid_login_cancelled.light');
    });

    testGoldens('ltc41 RecoverPinNetworkError (no internet) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinError(error: mockNetworkErrorNoInternet),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('network_error.no_internet.light');
    });

    testGoldens('ltc41 RecoverPinNetworkError (with internet) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinError(error: mockNetworkErrorWithInternet),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('network_error.with_internet.light');
    });

    testGoldens('ltc41 RecoverPinGenericError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinError(error: mockError),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('generic_error.light');
    });

    testGoldens('ltc41 RecoverPinSessionExpired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverPinScreen().withState<RecoverPinBloc, RecoverPinState>(
          MockRecoverPinBloc(),
          const RecoverPinError(error: mockSessionError),
        ),
        providers: [RepositoryProvider<ObserveWalletLockedUseCase>.value(value: MockObserveWalletLockedUseCase())],
      );
      await screenMatchesGolden('session_expired.light');
    });
  });
}
