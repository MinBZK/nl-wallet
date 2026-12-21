import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/pid/pid_repository.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/pid/commit_issued_pid_usecase.dart';
import 'package:wallet/src/domain/usecase/pid/issue_pid_for_review_usecase.dart';
import 'package:wallet/src/feature/common/dialog/stop_digid_login_dialog.dart';
import 'package:wallet/src/feature/renew_pid/bloc/renew_pid_bloc.dart';
import 'package:wallet/src/feature/renew_pid/renew_pid_screen.dart';
import 'package:wallet/src/feature/renew_pid/renew_pid_stop_sheet.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mock_data.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/pin_validation_test_utils.dart';
import '../../test_util/test_utils.dart';

class MockRenewPidBloc extends MockBloc<RenewPidEvent, RenewPidState> implements RenewPidBloc {}

void main() {
  final sampleAttributes = WalletMockData.card.attributes;
  final sampleCards = [WalletMockData.card, WalletMockData.altCard];

  late MockIssuePidForReviewUseCase issuePidUseCase;
  late MockCommitIssuedPidUseCase commitPidUseCase;

  setUp(() {
    issuePidUseCase = MockIssuePidForReviewUseCase();
    commitPidUseCase = MockCommitIssuedPidUseCase();
  });

  group('goldens', () {
    testGoldens('ltc66 RenewPidInitial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(MockRenewPidBloc(), const RenewPidInitial()),
      );
      await screenMatchesGolden('initial.light');
    });

    testGoldens('ltc66 RenewPidInitial - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(MockRenewPidBloc(), const RenewPidInitial()),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('initial.dark');
    });

    testGoldens('ltc66 RenewPidInitial light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(MockRenewPidBloc(), const RenewPidInitial()),
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('initial.light.landscape');
    });

    testGoldens('ltc66 RenewPidInitial - 1.5x light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(MockRenewPidBloc(), const RenewPidInitial()),
        textScaleSize: 1.5,
      );
      await screenMatchesGolden('initial.light.1_5x');
    });

    testGoldens('ltc66 RenewPidLoadingDigidUrl light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidLoadingDigidUrl(),
        ),
      );
      await screenMatchesGolden('loading_digid_url.light');
    });

    testGoldens('ltc66 RenewPidAwaitingDigidAuthentication light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidAwaitingDigidAuthentication('https://auth_url'),
        ),
      );
      await screenMatchesGolden('awaiting_digid_authentication.light');
    });

    testGoldens('ltc66 RenewPidVerifyingDigidAuthentication light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidVerifyingDigidAuthentication(),
        ),
      );
      await screenMatchesGolden('verifying_digid_authentication.light');
    });

    testGoldens('RenewPidConfirmPinToRetrieve light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidConfirmPinToRetrieve(),
        ),
        providers: [
          RepositoryProvider<IssuePidForReviewUseCase>(create: (c) => MockIssuePidForReviewUseCase()),
        ],
      );
      await screenMatchesGolden('confirm_pin_to_retrieve.light');
    });

    testGoldens('RenewPidDigidVerified light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidDigidVerified(),
        ),
      );
      await screenMatchesGolden('digid_verified.light');
    });

    testGoldens('RenewPidDigidVerified dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidDigidVerified(),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('digid_verified.dark.landscape');
    });

    testGoldens('ltc66 RenewPidCheckData light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          RenewPidCheckData(availableAttributes: sampleAttributes),
        ),
      );
      await screenMatchesGolden('check_data.light');
    });

    testGoldens('ltc66 RenewPidConfirmPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          RenewPidConfirmPin(sampleAttributes),
        ),
        providers: [
          RepositoryProvider<CommitIssuedPidUseCase>(create: (c) => MockCommitIssuedPidUseCase()),
        ],
      );
      await screenMatchesGolden('confirm_pin.light');
    });

    testGoldens('ltc66 RenewPidUpdatingCards light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidUpdatingCards(),
        ),
        providers: [
          RepositoryProvider<CommitIssuedPidUseCase>(create: (c) => MockCommitIssuedPidUseCase()),
        ],
      );
      await screenMatchesGolden('updating_cards.light');
    });

    testGoldens('ltc66 RenewPidSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(MockRenewPidBloc(), RenewPidSuccess(sampleCards)),
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc66 RenewPidDigidMismatch light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidDigidMismatch(),
        ),
      );
      await screenMatchesGolden('digid_mismatch.light');
    });

    testGoldens('ltc66 RenewPidDigidLoginCancelled light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidDigidLoginCancelled(),
        ),
      );
      await screenMatchesGolden('digid_login_cancelled.light');
    });

    testGoldens('ltc66 RenewPidStopped light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(MockRenewPidBloc(), const RenewPidStopped()),
      );
      await screenMatchesGolden('stopped.light');
    });

    testGoldens('ltc66 RenewPidNetworkError (No Internet) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidError(error: NetworkError(hasInternet: false, sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('network_error.no_internet.light');
    });

    testGoldens('ltc66 RenewPidNetworkError (With Internet) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidError(error: NetworkError(hasInternet: true, sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('network_error.with_internet.light');
    });

    testGoldens('ltc66 RenewPidGenericError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidError(error: GenericError('generic', sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('generic_error.light');
    });

    testGoldens('ltc66 RenewPidSessionExpired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidError(
            error: SessionError(state: SessionState.expired, sourceError: 'test'),
          ),
        ),
      );
      await screenMatchesGolden('session_expired.light');
    });
  });

  group('dialogs', () {
    testGoldens('ltc66 shows StopDigidLoginDialog when stopping in AwaitingDigidAuthentication light', (tester) async {
      // Set up screen with AwaitingDigidAuthentication state
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidAwaitingDigidAuthentication('https://auth.url'),
        ),
      );
      await tester.pumpAndSettle();

      // Tap the close button in the app bar (should show StopDigidLoginDialog)
      final l10n = await TestUtils.englishLocalizations;
      final buttonFinder = find.text(l10n.generalStop);

      expect(buttonFinder, findsOneWidget);
      await tester.tap(buttonFinder);
      await tester.pumpAndSettle();

      // Verify the StopDigidLoginDialog is present
      expect(find.byType(StopDigidLoginDialog), findsOneWidget);

      await screenMatchesGolden('stop_digid_login_dialog.light');
    });

    testGoldens('ltc66 shows RenewPidStopSheet when stopping in RenewPidInitial light', (tester) async {
      // Set up screen with Initial state
      await tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(
          MockRenewPidBloc(),
          const RenewPidInitial(),
        ),
      );
      await tester.pumpAndSettle();

      // Tap the close button in the app bar (should show RenewPidStopSheet)
      final closeIconFinder = find.byTooltip('Close');

      expect(closeIconFinder, findsOneWidget);
      await tester.tap(closeIconFinder);
      await tester.pumpAndSettle();

      // Verify RenewPidStopSheet is present
      expect(find.byType(RenewPidStopSheet), findsOneWidget);
      await screenMatchesGolden('stop_renew_pid_sheet.light');
    });
  });

  group('pin validation', () {
    Future<void> pumpScreen(WidgetTester tester, MockRenewPidBloc bloc, RenewPidState state) {
      return tester.pumpWidgetWithAppWrapper(
        const RenewPidScreen().withState<RenewPidBloc, RenewPidState>(bloc, state),
        providers: [
          RepositoryProvider<IssuePidForReviewUseCase>.value(value: issuePidUseCase),
          RepositoryProvider<CommitIssuedPidUseCase>.value(value: commitPidUseCase),
        ],
      );
    }

    final incorrectPin = CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 3), sourceError: 'test');

    // Completes the validation with an incorrect PIN and dismisses the resulting error dialog
    Future<void> Function() completeWithError(WidgetTester tester, VoidCallback complete) => () async {
      complete();
      await tester.pumpAndSettle();
      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.pinErrorDialogCloseCta, findRichText: true));
    };

    testWidgets('should prevent navigating back while the pid is being retrieved', (tester) async {
      final completer = Completer<Result<List<Attribute>>>();
      when(issuePidUseCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockRenewPidBloc();
      await pumpScreen(tester, bloc, const RenewPidConfirmPinToRetrieve());

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const RenewPidBackPressed(),
        completeValidation: completeWithError(tester, () => completer.complete(Result.error(incorrectPin))),
      );
    });

    testWidgets('should prevent navigating back while the pid is being added', (tester) async {
      provideDummy<Result<TransferState>>(const Result.success(TransferState.unavailable));
      final completer = Completer<Result<TransferState>>();
      when(commitPidUseCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockRenewPidBloc();
      await pumpScreen(tester, bloc, RenewPidConfirmPin(sampleAttributes));

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const RenewPidBackPressed(),
        completeValidation: completeWithError(tester, () => completer.complete(Result.error(incorrectPin))),
      );
    });
  });
}
