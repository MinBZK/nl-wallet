import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/pid/pid_repository.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/wallet/personalize/bloc/wallet_personalize_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../../mocks/wallet_mock_data.dart';
import '../../../../mocks/wallet_mocks.dart';

void main() {
  late MockGetWalletCardsUseCase mockGetWalletCardsUseCase;
  late MockGetPidIssuanceUrlUseCase mockGetPidIssuanceUrlUseCase;
  late MockCancelSessionUseCase mockCancelSessionUseCase;
  late MockContinuePidIssuanceUseCase mockContinuePidIssuanceUseCase;
  late MockIsWalletInitializedWithPidUseCase mockIsWalletInitializedWithPidUseCase;
  late MockSkipWalletTransferUseCase mockSkipWalletTransferUseCase;
  late MockIsDemoTransferEnabledUseCase mockIsDemoTransferEnabledUseCase;

  setUp(() async {
    mockGetWalletCardsUseCase = MockGetWalletCardsUseCase();
    mockGetPidIssuanceUrlUseCase = MockGetPidIssuanceUrlUseCase();
    mockCancelSessionUseCase = MockCancelSessionUseCase();
    mockContinuePidIssuanceUseCase = MockContinuePidIssuanceUseCase();
    mockIsWalletInitializedWithPidUseCase = MockIsWalletInitializedWithPidUseCase();
    mockSkipWalletTransferUseCase = MockSkipWalletTransferUseCase();
    mockIsDemoTransferEnabledUseCase = MockIsDemoTransferEnabledUseCase();
    when(mockIsDemoTransferEnabledUseCase.invoke()).thenAnswer((_) async => const Result.success(false));
  });

  blocTest(
    'ltc1 should have the initial state',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    verify: (bloc) => expect(bloc.state, const WalletPersonalizeInitial()),
  );

  test('should crash the app when isInitializedWithPid throws a StateError', () {
    // This usecase should never throw, if it does we are in an invalid state and should just crash.
    when(mockIsWalletInitializedWithPidUseCase.invoke()).thenThrow(StateError('error'));

    expect(
      () => WalletPersonalizeBloc(
        mockGetWalletCardsUseCase,
        mockGetPidIssuanceUrlUseCase,
        mockCancelSessionUseCase,
        mockContinuePidIssuanceUseCase,
        mockIsWalletInitializedWithPidUseCase,
        mockSkipWalletTransferUseCase,
        mockIsDemoTransferEnabledUseCase,
      ),
      throwsA(isA<StateError>()),
    );
  });

  blocTest(
    'ltc1 should have the initial state when wallet is initialized with pid',
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockIsWalletInitializedWithPidUseCase.invoke()).thenAnswer((_) => Future.value(true));
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    verify: (bloc) {
      expect(bloc.state, WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: false));
    },
  );

  blocTest(
    'ltc1 should complete the successful path to pid issuance - with wallet transfer option',
    setUp: () {
      when(mockIsDemoTransferEnabledUseCase.invoke()).thenAnswer((_) async => const Result.success(true));
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockGetPidIssuanceUrlUseCase.invoke()).thenAnswer((_) async => const Result.success('pid_issuance_url'));
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(WalletPersonalizeLoginWithDigidClicked());
      await pumpEventQueue();
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(const WalletPersonalizePinConfirmed(TransferState.available));
    },
    expect: () => [
      const WalletPersonalizeLoadingIssuanceUrl(),
      const WalletPersonalizeConnectDigid('pid_issuance_url'),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      const WalletPersonalizeAddingCards(FlowProgress(currentStep: 7, totalSteps: 8)),
      WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: true),
    ],
  );

  blocTest(
    'ltc1 should skip transfer when it is available but disabled in demo settings',
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockSkipWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    seed: () => WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
    act: (bloc) => bloc.add(const WalletPersonalizePinConfirmed(TransferState.available)),
    expect: () => [
      const WalletPersonalizeAddingCards(FlowProgress(currentStep: 7, totalSteps: 8)),
      WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: false),
    ],
    verify: (_) => verify(mockSkipWalletTransferUseCase.invoke()).called(1),
  );

  blocTest(
    'ltc1 should still offer the transfer option when skipping a disabled transfer fails',
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockSkipWalletTransferUseCase.invoke()).thenAnswer(
        (_) async => const Result.error(GenericError('failed to skip transfer', sourceError: 'test')),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    seed: () => WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
    act: (bloc) => bloc.add(const WalletPersonalizePinConfirmed(TransferState.available)),
    expect: () => [
      const WalletPersonalizeAddingCards(FlowProgress(currentStep: 7, totalSteps: 8)),
      WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: true),
    ],
    verify: (_) => verify(mockSkipWalletTransferUseCase.invoke()).called(1),
  );

  blocTest(
    'ltc1 should not invoke skip when transfer is unavailable and disabled',
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    seed: () => WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
    act: (bloc) => bloc.add(const WalletPersonalizePinConfirmed(TransferState.unavailable)),
    expect: () => [
      const WalletPersonalizeAddingCards(FlowProgress(currentStep: 7, totalSteps: 8)),
      WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: false),
    ],
    verify: (_) => verifyNever(mockSkipWalletTransferUseCase.invoke()),
  );

  blocTest(
    'ltc1 should handle the getting issuance url error path',
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockGetPidIssuanceUrlUseCase.invoke()).thenAnswer(
        (_) async => const Result.error(GenericError('failed to get issuance url', sourceError: 'test')),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(WalletPersonalizeLoginWithDigidClicked());
    },
    expect: () => [
      const WalletPersonalizeLoadingIssuanceUrl(),
      isA<WalletPersonalizeDigidFailure>(),
    ],
  );

  blocTest(
    'ltc1 should complete the successful path from continuePidIssuance (i.e. deeplink back into app)',
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await pumpEventQueue();
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await pumpEventQueue();
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(const WalletPersonalizePinConfirmed(TransferState.unavailable));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      const WalletPersonalizeAddingCards(FlowProgress(currentStep: 7, totalSteps: 8)),
      WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: false),
    ],
  );

  blocTest(
    'should return to the review of the issued pid when going back from the commit pin',
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await pumpEventQueue();
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await pumpEventQueue();
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(WalletPersonalizeBackPressed());
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes, didGoBack: true),
    ],
  );

  blocTest(
    'ltc1 should lead to WalletPersonalizeDigidCancelled when that accessDenied error',
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockGetPidIssuanceUrlUseCase.invoke()).thenAnswer((_) async => const Result.success('pid_issuance_url'));
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.error(RedirectUriError(redirectError: RedirectError.accessDenied, sourceError: '')),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      isA<WalletPersonalizeLoadInProgress>(),
      const WalletPersonalizeDigidCancelled(),
    ],
  );

  blocTest(
    'ltc1 should put the user back at the initial state when rejecting the offered pid',
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await pumpEventQueue();
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await pumpEventQueue();
      bloc.add(const WalletPersonalizePidRetrieved([]));
      await pumpEventQueue();
      bloc.add(WalletPersonalizeOfferingRejected());
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      const WalletPersonalizeCheckData(availableAttributes: []),
      isA<WalletPersonalizeLoadInProgress>(),
      const WalletPersonalizeInitial(didGoBack: true),
    ],
  );

  blocTest(
    'ltc1 should transition to WalletPersonalizeGenericError when accepting the pid fails with a generic error',
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await pumpEventQueue();
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await pumpEventQueue();
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await pumpEventQueue();
      bloc.add(const WalletPersonalizeAcceptPidFailed(error: GenericError('error', sourceError: 'test')));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      isA<WalletPersonalizeLoadInProgress>(),
      isA<WalletPersonalizeError>(),
    ],
  );

  blocTest(
    'ltc1 should emit WalletPersonalizeDigidCancelled when an AuthorizationDeniedError is received',
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.error(AuthorizationDeniedError(sourceError: 'test')),
      );
    },
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      isA<WalletPersonalizeLoadInProgress>(),
      isA<WalletPersonalizeDigidCancelled>(),
    ],
  );

  blocTest<WalletPersonalizeBloc, WalletPersonalizeState>(
    'should navigate back from the pin to DigidVerified while keeping the session',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    seed: () => const WalletPersonalizeConfirmPinToRetrieve(),
    act: (bloc) => bloc..add(WalletPersonalizeBackPressed()),
    expect: () => [const WalletPersonalizeDigidVerified(didGoBack: true)],
    verify: (_) => verifyNever(mockCancelSessionUseCase.invoke()),
  );

  blocTest<WalletPersonalizeBloc, WalletPersonalizeState>(
    'should cancel the session when stopping from DigidVerified',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
      mockSkipWalletTransferUseCase,
      mockIsDemoTransferEnabledUseCase,
    ),
    seed: () => const WalletPersonalizeDigidVerified(),
    act: (bloc) => bloc..add(const WalletPersonalizeStopPressed()),
    expect: () => [isA<WalletPersonalizeLoadInProgress>(), const WalletPersonalizeDigidCancelled()],
    verify: (_) => verify(mockCancelSessionUseCase.invoke()).called(1),
  );
}
